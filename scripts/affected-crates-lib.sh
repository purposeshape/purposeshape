#!/usr/bin/env bash
# scripts/affected-crates-lib.sh — maps a changed-file list to the affected
# workspace-crate set (direct crates ∪ their reverse-dependency closure).
#
# Contract references:
#   docs/prds/verify-scope-contract.md
#     §3  C3 — Reverse-closure completeness
#         C4 — Global changes force ALL
#         C5 — Fail safe, fail wide
#         File→crate mapping precedence (affected_crates' order over the facts)
#         Reverse-closure definition (the algorithm)
#
# The per-path facts (global, seed crates and classes, unioned crates, inert,
# tree), the compile closure and the crate scope classes have ONE home,
# scripts/reify_path_attribution.py. This lib owns only affected_crates'
# precedence over those facts and its closure call.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/affected-crates-lib.sh"
#
# Provides:
#   affected_crates <file>...  prints the affected workspace crate names
#                              (sorted, one per line), the literal ALL, or
#                              NOTHING — three outcomes, all load-bearing.
#                              An empty print means "this file list provably
#                              touches zero crates" and is a POSITIVE answer,
#                              not a failure to answer; see the function's own
#                              header. A per-crate manifest touch additionally
#                              contributes the crate-DAG gate's host crate, and a
#                              doc compiled tests read its readers.
#                              Always returns 0.
#   affected_crates_closure [--class <class>]... <crate>...
#                              prints the affected workspace crates for seed
#                              crate NAMES and for the crates that declare each
#                              scope <class>: the seeds plus every member whose
#                              test-compile closure reaches one, sorted, one
#                              per line; or the literal ALL (C5) when cargo
#                              fails, a class cannot be resolved or the seeds
#                              name no workspace package.
#                              No seeds: prints nothing. Always returns 0.
#
# Unprefixed names are the declared interface. A leading underscore means
# private to this file — do not add a consumer outside it without promoting
# the helper here first.
#
# Sourced by:
#   scripts/verify.py's BashCalls (scripts/reify_verify/narrowing.py's
#                               AFFECTED_CRATES; build.py's load-time libs)
#   tests/infra/test_affected_crates_lib.sh  (drift catcher)
#
# Requires scripts/reify_path_attribution.py and scripts/occt-scope-lib.sh next
# to this file; sourcing fails without either, naming it.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_AFFECTED_CRATES_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_AFFECTED_CRATES_LIB_SOURCED=1

_AFFECTED_CRATES_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_AFFECTED_CRATES_ATTRIBUTION="$_AFFECTED_CRATES_LIB_DIR/reify_path_attribution.py"
[ -f "$_AFFECTED_CRATES_ATTRIBUTION" ] || { echo "affected-crates-lib.sh: ERROR — scripts/reify_path_attribution.py not found next to affected-crates-lib.sh" >&2; return 1; }

# The compile closure's entry point (_reify_compile_closure), which
# affected_crates_closure below calls. occt-scope-lib.sh's own source guard
# makes this a no-op if a caller already sourced it first.
[ -f "$_AFFECTED_CRATES_LIB_DIR/occt-scope-lib.sh" ] || { echo "affected-crates-lib.sh: ERROR — scripts/occt-scope-lib.sh not found next to affected-crates-lib.sh" >&2; return 1; }
# shellcheck source=scripts/occt-scope-lib.sh
source "$_AFFECTED_CRATES_LIB_DIR/occt-scope-lib.sh" || return 1

# _load_attribution_records <array-name> <path>... — fill <array-name> with
# the module's `attribute` TSV record for each path, in argv order, from ONE
# process. Returns non-zero if the CLI fails or the record count is not one
# per path. stdin is always the piped path list, never the caller's, so a
# caller reading its own stdin keeps it.
_load_attribution_records() {
    local -n _lar_records="$1"
    shift
    local out
    _lar_records=()
    out="$(printf '%s\n' "$@" | python3 -S "$_AFFECTED_CRATES_ATTRIBUTION" attribute --format tsv)" || return 1
    if [ -n "$out" ]; then
        mapfile -t _lar_records <<<"$out"
    fi
    [ "${#_lar_records[@]}" -eq "$#" ]
}

# _routed_record <record> <route-var> <facts-var> — the one reader of an
# `attribute` TSV record. Fills the associative array <facts-var> with the
# record's fields: global, inert, tree, seeds (crate names), classes (scope
# classes), unioned and path. The three sets are sorted, comma-joined, and `-`
# when empty. It also sets <route-var> to affected_crates' route for the
# record: ALL, SEEDS or NONE. The first matching rule wins (contract §3,
# "File→crate mapping precedence"):
#   global                                  -> ALL   (C4)
#   any seed crate or class                 -> SEEDS (attribution outranks inert)
#   inert, or tree gui_src / tests_infra    -> NONE  (a known non-crate path)
#   anything else                           -> ALL   (C5: unmappable)
# Fork-free, so callers run it once per record.
_routed_record() {
    local -n _rr_route="$2" _rr_facts="$3"
    local global inert tree seeds classes unioned path
    IFS=$'\t' read -r global inert tree seeds classes unioned path <<<"$1"
    _rr_facts=([global]="$global" [inert]="$inert" [tree]="$tree" [seeds]="$seeds"
               [classes]="$classes" [unioned]="$unioned" [path]="$path")
    if [ "$global" = 1 ]; then
        _rr_route=ALL
    elif [ "$seeds" != - ] || [ "$classes" != - ]; then
        _rr_route=SEEDS
    elif [ "$inert" = 1 ] || [ "$tree" = gui_src ] || [ "$tree" = tests_infra ]; then
        _rr_route=NONE
    else
        _rr_route=ALL
    fi
}

# affected_crates_closure [--class <class>]... <crate>... — emit the
# cargo-accurate affected workspace-crate set for the seeds on argv: the crates
# declaring each scope <class>, and the crate NAMES. The set is the seeds plus
# every workspace crate whose test-compile-closure pulls in a seed,
# sorted-unique, one per line. No seeds: prints nothing and never runs cargo.
#
# Delegates to _reify_compile_closure (scripts/occt-scope-lib.sh, sourced
# above) — the entry point to compile_closure in
# scripts/reify_path_attribution.py, the one implementation of the
# normal/build vs dev-edge compile-closure model, also used by
# occt_touching_set. This is the reverse ("which crates pull in a seed")
# framing of that same model, reached here by passing this function's argv to
# the helper instead of occt_touching_set's hardcoded seed. The classes are
# resolved there too, over the same `cargo metadata` answer.
#
# tests/infra/test_affected_crates_lib.sh asserts
# affected_crates_closure(reify-kernel-occt) == occt_touching_set as a
# regression guard: since both delegate to the same helper, this fails loudly
# if either caller's seed handling regresses.
#
# On any cargo failure, and on any error from the shared helper (malformed
# metadata, a class that cannot be resolved), prints ALL (C5); the helper's own
# stderr says why. Always returns 0.
affected_crates_closure() {
    [ "$#" -gt 0 ] || return 0

    # Collect metadata once; guard failure -> ALL.
    #
    # --locked stops cargo from REWRITING Cargo.lock: it refuses to resolve a
    # stale/missing lock instead of silently updating it, closing the
    # tracked-file mid-commit-mutation risk. --offline adds the guarantee
    # --locked does NOT imply — no network I/O at all: even against a valid,
    # unchanged lock, a cold registry/index cache would otherwise let cargo
    # fetch dependency manifests. Together they make this call hermetic,
    # which matters because it now runs on the pre-commit-hook tier and under
    # verify.sh --print-plan, where an unbounded index fetch is a hook-stall
    # hazard. (--frozen is exactly this pair spelled as one flag; the two-flag
    # form is kept so each guarantee stays legible at the call site.)
    #
    # Accepted tradeoff: a genuinely cold registry cache no longer stalls, it
    # fails fast (measured 0.15-0.35s) into the C5 fail-wide ALL path just
    # below. docs/prds/verify-scope-contract.md §3 C5 already specifies ALL as
    # the answer to "cannot compute the affected set", so the failure only
    # ever WIDENS the verify scope and can never produce a false PASS. That is
    # the whole containment argument, and it holds unconditionally.
    #
    # Two weaker claims are deliberately NOT made (both were asserted here and
    # corrected in review). C4 does NOT make the cold case unreachable: it
    # returns ALL only when Cargo.lock is in THIS run's changed-file set, so a
    # dev who pulls a Cargo.lock bump and then commits only a source file
    # reaches here with a cache that is cold relative to the lock, C4 never
    # having fired. And the widening does not self-heal by elapsed time: what
    # repopulates the registry is the `cargo check` / `cargo clippy` passes a
    # RUN_RUST=1 verify goes on to run, neither of which passes --offline. A
    # --print-plan probe or a RUN_RUST=0 docs-tier commit never shells out to
    # a networked cargo, so it keeps reporting ALL — harmlessly, per C5 —
    # until a real build runs.
    local meta
    meta="$(cargo metadata --format-version 1 --locked --offline 2>/dev/null)" || {
        echo "affected-crates-lib.sh: cargo metadata --locked --offline failed (stale/missing Cargo.lock, or a cold registry cache) — falling back to ALL" >&2
        echo ALL
        return 0
    }
    [ -n "$meta" ] || { echo ALL; return 0; }

    # SEEDS IN, NOTHING OUT is a FAILURE to attribute, not an answer — so it is
    # C5, not an empty print. _reify_compile_closure resolves seed NAMES through
    # the metadata's name->id map and silently skips a name that maps to no
    # package (`name_to_ids.get(sn, [])`), exiting 0 with no output. A RESOLVABLE
    # workspace seed is always a member of its own compile closure, so an empty
    # result from a non-empty seed list can only mean a seed did not resolve.
    # Reachable shapes: a file added under a typo'd or not-yet-declared crate
    # directory, a crate directory whose package name differs from the directory
    # name (nothing pins dir == package name), a path under a crate whose
    # `members` entry was already removed so C4 never fires.
    #
    # This is what keeps affected_crates()' empty print SINGLE-SOURCED at the
    # nothing-seeded early return — the property its header claims and
    # the planner's computed-empty arm (scripts/reify_verify/narrowing.py::
    # parse_closure) relies on. Without it a crate-attributed
    # path whose crate did not resolve would arrive at that consumer wearing the
    # from-diff licence and be read as "provably zero crates".
    local closure
    closure="$(printf '%s\n' "$meta" | _reify_compile_closure "$@")" || {
        echo "affected-crates-lib.sh: the compile closure failed — falling back to ALL" >&2
        echo ALL
        return 0
    }
    if [ -z "$closure" ]; then
        echo "affected-crates-lib.sh: seed crate(s) resolved to no workspace package — falling back to ALL" >&2
        echo ALL
        return 0
    fi
    printf '%s\n' "$closure"
}

# _emit_affected <value>... — affected_crates' single stdout writer, ALL
# sentinel included; prints sorted-unique. Must stay a pipeline ending in an
# external command, so a closed caller pipe (`grep -q` under pipefail) kills
# `sort`, not this shell; `|| true` keeps affected_crates' always-return-0.
_emit_affected() {
    printf '%s\n' "$@" | sort -u || true
}

# affected_crates <file>... — print the affected workspace crate set, one name
# per line, sorted; or print the literal ALL if any C4/C5 condition fires; or
# print NOTHING if every path is crate-unmappable-but-known (the non-crate
# classes: inert, as scripts/reify_path_attribution.py::_INERT_GLOBS defines it,
# gui/src/**, tests/infra/**) and none contributes a crate by union.
# Always returns 0 so callers are safe under set -e and inside $() capture.
#
# THE EMPTY PRINT IS AN ANSWER, NOT A SHRUG (task 6268). Its meaning is exact:
# every path was classified, none seeded or unioned a crate, and an unmappable
# path would have gone wide via C5 instead. It has exactly ONE producer — the
# nothing-seeded early return below, which short-circuits BEFORE
# affected_crates_closure, so it never shells out to `cargo metadata` and is
# reproducible in a workspace-less fixture. affected_crates_closure holds up
# the other half of that single-sourcing: a non-empty seed list that yields no
# closure is C5, never an empty print (see its own header).
#
# ONE module call classifies the whole list (PRD D10: never one per path); a
# failed call, or one that does not return a record per path, cannot vouch for
# any narrowing, so it is C5 too.
#
# A caller that must distinguish this from "affected_crates was never called"
# carries that bit itself: see from_diff in scripts/reify_verify/narrowing.py.
affected_crates() {
    [ "$#" -gt 0 ] || return 0

    local -a records
    if ! _load_attribution_records records "$@"; then
        echo "affected-crates-lib.sh: reify_path_attribution.py attribute failed or returned a record count other than $# — falling back to ALL" >&2
        _emit_affected ALL
        return 0
    fi

    # Accumulate the direct crate set, the seeded scope classes and the unioned
    # crates. Any ALL route (C4 global, C5 unmappable) settles the answer.
    local -a direct=() unioned_crates=() crates classes class_args=()
    local -A seed_classes=() facts=()
    local rec route class
    for rec in "${records[@]}"; do
        _routed_record "$rec" route facts
        case "$route" in
            ALL)
                _emit_affected ALL
                return 0
                ;;
            SEEDS)
                if [ "${facts[seeds]}" != - ]; then
                    IFS=, read -r -a crates <<<"${facts[seeds]}"
                    direct+=("${crates[@]}")
                fi
                if [ "${facts[classes]}" != - ]; then
                    IFS=, read -r -a classes <<<"${facts[classes]}"
                    for class in "${classes[@]}"; do
                        seed_classes[$class]=1
                    done
                fi
                ;;
        esac
        # Independent of the route: a manifest is also attributed to its own
        # crate, like any other file that crate owns.
        if [ "${facts[unioned]}" != - ]; then
            IFS=, read -r -a crates <<<"${facts[unioned]}"
            unioned_crates+=("${crates[@]}")
        fi
    done

    # Nothing seeded, so there is no closure to compute: the answer is the
    # unioned crates alone (a doc compiled tests read names them). None of those
    # either prints nothing. Load-bearing — "provably zero crates", not "could
    # not tell". See this function's header.
    if [ "${#direct[@]}" -eq 0 ] && [ "${#seed_classes[@]}" -eq 0 ]; then
        [ "${#unioned_crates[@]}" -eq 0 ] || _emit_affected "${unioned_crates[@]}"
        return 0
    fi

    # Expand the seeds through the reverse-dependency closure, then emit
    # sorted-unique (one crate per line).
    local closure
    for class in "${!seed_classes[@]}"; do
        class_args+=(--class "$class")
    done
    closure="$(affected_crates_closure "${class_args[@]}" "${direct[@]}")"

    # ALL is a sentinel, not a crate name, so a fail-wide closure is emitted
    # unchanged and never reaches the union below. The empty test is a
    # DELIBERATE second enforcement of the header's one-empty-print-producer
    # invariant, unreachable while affected_crates_closure keeps its own C5
    # rule (see its header). Not dead code: it stops a regression there from
    # reaching the planner as "provably zero crates".
    if [ -z "$closure" ] || [ "$closure" = "ALL" ]; then
        _emit_affected ALL
        return 0
    fi

    # Unioned crates join the RESULT of the closure and are never seeded into
    # it. Rules and rationale: docs/prds/verify-scope-contract.md §3, "Per-crate
    # manifest touches also contribute the crate-DAG gate" and "Docs compiled
    # tests read".
    _emit_affected "$closure" "${unioned_crates[@]}"
    return 0
}
