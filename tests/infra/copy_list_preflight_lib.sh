#!/usr/bin/env bash
# tests/infra/copy_list_preflight_lib.sh — the verify.sh sandbox builder for
# the `--print-plan` meta-tests, and the transitive source-closure walk that
# decides which libs it copies (tasks #5154, #9108).
#
# A sandbox is a throwaway tree holding a copy of scripts/verify.sh, every lib
# it sources transitively, and the data files it reads, so a copied verify.sh
# plans exactly as the checkout's does. A hand-maintained copy list silently
# drifts the moment verify.sh's sourced-lib closure changes (copy-list-drift
# class: tasks 4525/4626/4625): a copied verify.sh that sources a not-copied
# lib fails as an opaque exit-1 (self-heal libs) or exit-127 (downstream
# libs), not a clear message. copy_verify_sandbox copies the DERIVED closure
# instead, so a newly sourced lib arrives with no list edit. The closure is
# transitive: a lib sourced only by an already-copied lib (lib_slot_acquire.sh
# via lib_test_semaphore.sh) is invisible to a direct-only grep of verify.sh.
#
# FUNCTIONS (defined when sourced):
#   verify_sandbox_inventory
#       Prints (sorted, unique, one per line) the repo-relative paths a
#       sandbox holds: scripts/verify.sh, scripts/<lib> for every lib
#       derive_source_closure finds from it, and each declared data file.
#       Paths are read from the checkout this lib lives in. Never exits.
#
#   copy_verify_sandbox <dest>
#       Copies every inventory path from this lib's checkout to <dest> and
#       makes <dest>/scripts/verify.sh executable. Every path is checked
#       first: if any is missing from the checkout, prints one
#       "copy_verify_sandbox: missing inventory file <path> ..." line per
#       path to stderr and returns 1 before copying anything. An empty or
#       absent <dest> prints a usage line and returns 2. Does no git work:
#       callers own `git init` and any commit, since staged, unborn-HEAD and
#       branch fixtures differ. Does NOT call `exit` — callers wrap
#       `|| exit 1` / `|| return 1`.
#
#   derive_source_closure <scripts_dir> <entry_basename>
#       Prints (sorted, one per line) the basenames of every .sh lib reached
#       by walking `source`/`.` statements transitively, starting from
#       <scripts_dir>/<entry_basename>. <entry_basename> itself is excluded.
#       Recursion always reads <scripts_dir> (the caller must pass the
#       AUTHORITATIVE, always-complete tree — e.g. $REPO_ROOT/scripts — not
#       a possibly-incomplete fixture copy, or a lib missing from the fixture
#       would wrongly appear to have no children). Cycle-safe (visited-set).
#
# PARSER GRAMMAR: a line is a source statement only if it starts (after
# optional leading whitespace) with `source` or `.` followed by whitespace —
# this excludes `#`-comment lines (incl. `# shellcheck source=` directives)
# and lines that merely mention the token in a string (task 4525 false-match
# class). Of those, the LAST `/<name>.sh"` substring is captured — this
# covers every real dir-idiom in scripts/ ($SCRIPT_DIR/, the nested-quote
# $(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/ idiom, and a bare $VAR_DIR/
# idiom). The capture requires a literal `"` immediately after `.sh`, so
# ONLY double-quoted source paths are recognized, by design: every real
# source statement in scripts/ today double-quotes its path, so this is
# latent, not live. An unquoted (`source $DIR/foo.sh`) or single-quoted
# (`source '$DIR/foo.sh'`) source line has no capturable `/name.sh"`
# substring and would be silently dropped from the derived closure — if
# scripts/ ever grows one, its target needs adding to the sandbox's declared
# data files by hand, because the walk will never reach it. A line whose
# sourced path is a bare variable (e.g. `source "$v"`, used by
# lib_slot_acquire.sh and cpu-admit.sh to reach lib_clock_stop.sh)
# has no capturable `/name.sh"` substring and is silently skipped — static
# variable-assignment tracing is fragile, and both real call sites already
# carry their own guarded existence check with a directed error message, so
# lib_clock_stop.sh is a DECLARED data file of the sandbox inventory instead.
#
# TEST-ONLY FAULT-INJECTION SEAM: when REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM
# is set (whitespace-separated basenames absent from scripts/),
# copy_verify_sandbox checks each as one more inventory path scripts/<name>,
# so it prints its own "copy_verify_sandbox: missing inventory file
# scripts/<name>" line and returns 1. No other code prints that line, so a
# meta-test that reds with it builds its sandbox through copy_verify_sandbox,
# not through a hand copy list that merely sits beside a mention of it.
# Unset by default: inert, so pool/merge (`--scope all`) runs are byte-for-
# byte unaffected. Mirrors run_all.sh's existing fault-injection-seam
# convention; this is a test-support lib so a test seam carries no
# production-code smell.
#
# Usage:
#   [ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found"; exit 1; }
#   source "$SCRIPT_DIR/copy_list_preflight_lib.sh"
#   copy_verify_sandbox "$dir" || exit 1

# Source guard — prevent double-sourcing.
if [ "${_REIFY_COPY_LIST_PREFLIGHT_LIB_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_COPY_LIST_PREFLIGHT_LIB_SH_SOURCED=1

_REIFY_VERIFY_SANDBOX_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# The sandbox files verify.sh's source closure does not reach:
#   - lib_clock_stop.sh is sourced only through a variable (parser exclusion);
#   - reify_path_attribution.py is run by occt-scope-lib and affected-crates-lib;
#   - verify-pipeline-infra-tests.txt is read by select_infra_tests;
#   - the GUI-pins JSON is read by reify_verify.scope.
# The crate lists, the nextest generator and its config are read by verify.sh.
_REIFY_VERIFY_SANDBOX_DATA_FILES=(
    scripts/occt-touching-crates.txt
    scripts/release-sensitive-crates.txt
    scripts/verify-pipeline-infra-tests.txt
    scripts/gen-nextest-config.sh
    scripts/lib_clock_stop.sh
    scripts/reify_path_attribution.py
    .config/nextest.toml
    gui/src/__tests__/reifyGrammarCorpus.expected-clean.json
)

derive_source_closure() {
    local scripts_dir="$1" entry="$2"
    local -A visited=()
    local -a queue=("$entry")
    local -a closure=()
    local i=0 cur f child

    visited["$entry"]=1

    while [ "$i" -lt "${#queue[@]}" ]; do
        cur="${queue[$i]}"
        i=$((i + 1))
        f="$scripts_dir/$cur"
        [ -f "$f" ] || continue

        while IFS= read -r child; do
            [ -n "$child" ] || continue
            if [ -z "${visited[$child]:-}" ]; then
                visited["$child"]=1
                closure+=("$child")
                queue+=("$child")
            fi
        done < <(grep -E '^[[:space:]]*(source|\.)[[:space:]]' "$f" \
                     | sed -n 's|.*/\([^"/]*\.sh\)".*|\1|p' || true)
    done

    if [ "${#closure[@]}" -gt 0 ]; then
        printf '%s\n' "${closure[@]}" | sort
    fi
}

verify_sandbox_inventory() {
    local lib
    {
        printf '%s\n' scripts/verify.sh
        while IFS= read -r lib; do
            [ -n "$lib" ] && printf 'scripts/%s\n' "$lib"
        done < <(derive_source_closure "$_REIFY_VERIFY_SANDBOX_ROOT/scripts" verify.sh)
        printf '%s\n' "${_REIFY_VERIFY_SANDBOX_DATA_FILES[@]}"
    } | sort -u
}

copy_verify_sandbox() {
    local dest="${1:-}" root="$_REIFY_VERIFY_SANDBOX_ROOT"
    [ -n "$dest" ] || { echo "copy_verify_sandbox: usage: copy_verify_sandbox <dest>" >&2; return 2; }
    local -a inventory=() phantoms=()
    local -A parent_dirs=()
    local path target missing=0

    while IFS= read -r path; do
        inventory+=("$path")
    done < <(verify_sandbox_inventory)
    read -r -a phantoms <<< "${REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM:-}"

    for path in "${inventory[@]}" "${phantoms[@]/#/scripts/}"; do
        [ -f "$root/$path" ] && continue
        echo "copy_verify_sandbox: missing inventory file $path (expected under $root)" >&2
        missing=1
    done
    [ "$missing" -eq 0 ] || return 1

    for path in "${inventory[@]}"; do
        target="$dest/$path"
        parent_dirs["${target%/*}"]=1
    done
    mkdir -p -- "${!parent_dirs[@]}" || return 1
    for path in "${inventory[@]}"; do
        cp "$root/$path" "$dest/$path" || return 1
    done
    chmod +x "$dest/scripts/verify.sh"
}
