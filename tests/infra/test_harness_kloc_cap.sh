#!/usr/bin/env bash
# tests/infra/test_harness_kloc_cap.sh
#
# B+H integration-gate — the C1 harness-layout CONTRACT + the C2
# anti-re-accretion kLOC-cap DRIFT GUARD (task #5265, PRD
# docs/prds/merge-gate-compile-cost.md §5 C1/C2, decomposition leaf B1).
#
# Contract enforced here (C1/C2, rules (a), (c), (d), I1-I3): docs/contributor/harness-layout-contract.md
# Rule (b), every tracked tests file is a cargo test target and the
# standalone set never grows, is scripts/harness_layout.py's (`check`, run by
# tests/infra/test_harness_layout.sh, and the planner's `check-registration`).
#
# This guard MUST land before any within-crate test-harness consolidation
# leaf (C-cli / C-syntax / C-occt / EVAL-1..3 / CMP-1..2); every one of those
# leaves is verified against the contract enforced here, and the run-all suite
# runs this guard on every merge_request (classified `pool`).
#
# ===========================================================================
# This is a self-testing guard: hermetic mktemp -d fixtures drive positive
# (must-fire) and negative/allow-list (must-not-fire) self-checks, then a
# final LIVE scan asserts the guard is green on the real 5-crate tree.
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob; classified
# `pool` in run-all-classification.manifest (hermetic: static line counts +
# file reads over tmpdir fixtures, no cargo / CPU-burn / shared state).
# ===========================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

# Shared harness-layout contract data + predicates (task 5300): the
# consolidatable-crate set and the unit walk this guard measures with.
[ -f "$SCRIPT_DIR/harness-layout-lib.sh" ] || {
    echo "ERROR: harness-layout-lib.sh not found at $SCRIPT_DIR/harness-layout-lib.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/harness-layout-lib.sh"

# ---------------------------------------------------------------------------
# Config constants (the C1/C2 contract parameters).
# ---------------------------------------------------------------------------

# The 5 crates whose harness units the live Section 5 scan caps, read from the
# shared harness-layout-lib.sh. reify-solver-elastic / reify-eval-fea-tests are
# deliberately NOT consolidatable: they host only override binaries +
# permanently-standalone tests.
CONSOLIDATABLE_CRATES=()
while IFS= read -r _c; do CONSOLIDATABLE_CRATES+=("$_c"); done < <(harness_layout_consolidatable_crates)

# Raw-line-count cap per harness_<subsystem>.rs compile unit (PRD §11: raw
# line count, simplest/conservative; ~20 kLOC = upper end of the §7 band).
CAP_LINES=20000

# The ADVISORY warn line, as a percentage of the cap. A harness unit above
# WARN_PCT% of the cap but still under it emits a `reason=approaching-cap`
# WARN, so the squeeze surfaces in ROUTINE gate output instead of only on the
# commit that finally breaks the cap.
#
# The tier is ADVISORY BY DESIGN: it never changes the exit code and never
# increments `violations=`. That is not timidity, it is the only shape that
# could land. At introduction (task #6121) TWO live units were already above a
# 90% line — harness_fea_solver_e2e at 19429 (97.1%, split by this same task)
# and crates/reify-syntax/tests/harness_syntax.rs at 18957 (94.8%, outside this
# task's scope). A GATING warn would therefore have turned the merge gate RED on
# main the moment it landed, and would have kept re-firing on every innocent
# downstream rebaser. So WARN prints in the live run (Section 5) and never
# gates; the remedy for a warning unit is rule (a)'s split.
WARN_PCT=90

# Live non-vacuity floors. The live scans (Sections 5b/5c, 7, 10) and the
# BT2 main.rs-only tree (Section 11c) must each reach these, so a glob or walk
# that silently stopped visiting roots fails instead of passing vacuously. The
# live counts are printed on every run (`live non-vacuity counts:`).
FLOOR_ROOTS=13
FLOOR_MEMBERS=300
FLOOR_STEMS=300
# Section 5b's module-dir witness: a unit whose module_lines alone are over
# MODULE_WITNESS_MODULE_ABOVE. Neither a root-only measure nor a walk that
# charges the members as external can report that.
MODULE_WITNESS_MODULE_ABOVE=10000

# ---------------------------------------------------------------------------
# _emit <VERDICT> <field>... — emit one canonical structured verdict line.
#
# Centralizes the `HARNESS_KLOC_CAP <VERDICT> <fields...>` grammar (rule c) so
# every PASS / FAIL / SUMMARY line is produced in exactly ONE place — a
# consumer parses `HARNESS_KLOC_CAP <VERDICT> key=value...` without regexing
# prose.
# ---------------------------------------------------------------------------
_emit() {
    local verdict="$1"
    shift
    printf 'HARNESS_KLOC_CAP %s %s\n' "$verdict" "$*"
}

# ---------------------------------------------------------------------------
# _harness_cap_verdict <crate> <root> <cap_lines> — rule (a) for ONE root of
# either shape: emit the exceeds-cap FAIL (and return 1), or the advisory
# approaching-cap WARN, or nothing. `file=` is <root> as enumerated.
# ---------------------------------------------------------------------------
_harness_cap_verdict() {
    local crate="$1" root="$2" cap_lines="$3"
    local lines root_lines module_lines module_files external_lines external_files

    IFS=' ' read -r lines root_lines module_lines module_files external_lines external_files \
        <<<"$(harness_layout_unit_lines "$root")" || true
    # The warn line is DERIVED from the cap passed in, never hardcoded, so the
    # hermetic fixtures drive synthetic caps exactly as the live driver drives
    # CAP_LINES — and a future CAP_LINES change cannot silently decouple the two.
    local warn_lines=$(( cap_lines * WARN_PCT / 100 ))
    if [ "$lines" -gt "$cap_lines" ]; then
        _emit FAIL "crate=$crate" "file=$root" "reason=exceeds-cap" \
            "lines=$lines" "cap=$cap_lines" \
            "root_lines=$root_lines" "module_lines=$module_lines" "module_files=$module_files" \
            "external_lines=$external_lines" "external_files=$external_files"
        return 1
    elif [ "$lines" -gt "$warn_lines" ]; then
        # elif, not a second if: FAIL wins outright, so an over-cap unit is
        # never double-reported as both. Carries the SAME five breakdown
        # fields in the SAME order as exceeds-cap, so rule (c)'s three-remedy
        # reading applies identically — and it never counts as a violation.
        _emit WARN "crate=$crate" "file=$root" "reason=approaching-cap" \
            "lines=$lines" "cap=$cap_lines" "warn_at=$warn_lines" \
            "pct=$(( lines * 100 / cap_lines ))" \
            "root_lines=$root_lines" "module_lines=$module_lines" "module_files=$module_files" \
            "external_lines=$external_lines" "external_files=$external_files"
    fi
    return 0
}

# ---------------------------------------------------------------------------
# harness_layout_violations <crate> <tests_dir> <cap_lines>
#
# Enumerate the harness roots in <tests_dir>, check each against the kLOC cap,
# and print a structured verdict line per violation to stdout. Returns 1 if
# <crate> has any violation, else 0.
#
# Parameterized on (tests_dir, cap_lines) so the hermetic seeded-fixture
# self-checks drive synthetic dirs and caps exactly as the live driver drives
# the real crate tests dirs.
#
# rule (a) — kLOC cap: for each root `harness_layout_roots` enumerates (both
# shapes), take the raw `wc -l` line count of the WHOLE compile unit (the
# root file, its module directory, and the transitive closure of the includes
# that escape that directory — via harness_layout_unit_lines) and flag it if
# it exceeds <cap_lines>. Rule (b), the standalone check, is
# scripts/harness_layout.py's (`check` and `check-registration`).
# ---------------------------------------------------------------------------
harness_layout_violations() {
    local crate="$1"
    local tests_dir="$2"
    local cap_lines="$3"

    local violations=0
    local f

    # Graceful degradation: a missing crate tests dir is an explicit FAIL, never
    # a silent pass — a non-existent dir would otherwise glob to zero files and
    # masquerade as a clean crate.
    if [ ! -d "$tests_dir" ]; then
        _emit FAIL "crate=$crate" "dir=$tests_dir" "reason=missing-tests-dir"
        return 1
    fi

    # rule (a): the kLOC cap governs exactly the roots harness_layout_roots
    # enumerates, in both shapes; nothing else is ever measured against
    # cap_lines, however large. Process substitution draining to completion
    # (the esc-5172-1 posture).
    while IFS= read -r f; do
        _harness_cap_verdict "$crate" "$f" "$cap_lines" || violations=$((violations + 1))
    done < <(harness_layout_roots "$tests_dir")

    if [ "$violations" -gt 0 ]; then
        return 1
    fi
    _emit PASS "crate=$crate"
    return 0
}

# ---------------------------------------------------------------------------
# run_harness_layout_scan <cap_lines> <crate:dir>...
#
# Aggregating driver: run harness_layout_violations over each `crate:dir` pair,
# pass its structured verdict lines through, tally the TOTAL FAIL verdicts
# across all crates, and emit a single `HARNESS_KLOC_CAP SUMMARY crates=<N>
# violations=<V>` line. Returns non-zero iff V > 0.
#
# The total is counted from the detector's own FAIL verdict lines (the
# structured output is the contract), so V is the true number of violating
# files, not merely the number of violating crates.
# ---------------------------------------------------------------------------
run_harness_layout_scan() {
    local cap="$1"
    shift

    local crate_count=0 total_violations=0 total_warnings=0
    local pair crate dir crate_out n w

    for pair in "$@"; do
        crate="${pair%%:*}"
        dir="${pair#*:}"
        crate_count=$((crate_count + 1))
        # Capture the crate's verdict lines (|| true: the detector returns 1 on
        # a violation, which must not abort the driver under `set -e`), count
        # its FAIL verdicts, then pass the lines through unchanged.
        crate_out="$(harness_layout_violations "$crate" "$dir" "$cap")" || true
        n="$(printf '%s\n' "$crate_out" | grep -cE '^HARNESS_KLOC_CAP FAIL ' || true)"
        total_violations=$((total_violations + n))
        # Same idiom, WARN substituted: the warn count is derived from the
        # detector's own structured output (the contract), exactly as the
        # violation count is — not from a side channel that could drift.
        w="$(printf '%s\n' "$crate_out" | grep -cE '^HARNESS_KLOC_CAP WARN ' || true)"
        total_warnings=$((total_warnings + w))
        printf '%s\n' "$crate_out"
    done

    # `warnings=` is APPENDED after `violations=`, never inserted before
    # `lines=`/`violations=` — the append-don't-insert discipline rule (c)
    # already states for the external breakdown fields, so existing unanchored
    # consumers of this grammar keep matching.
    _emit SUMMARY "crates=$crate_count" "violations=$total_violations" "warnings=$total_warnings"
    # Return code stays keyed to violations ALONE: a WARN is advisory.
    [ "$total_violations" -eq 0 ]
}

# ---------------------------------------------------------------------------
# harness_advisory_warn_lines <scan_output>
#
# Print every `HARNESS_KLOC_CAP WARN ` line of a scan transcript verbatim, and
# nothing else. WARN is advisory: this function only surfaces the lines and
# never decides a verdict, so it always returns 0. Section 5 prints the live
# WARN tier with it on every run; Section 4b pins it hermetically.
# ---------------------------------------------------------------------------
harness_advisory_warn_lines() {
    printf '%s\n' "$1" | grep -E '^HARNESS_KLOC_CAP WARN ' || true
}

# ---------------------------------------------------------------------------
# harness_undeclared_member_violations <crate> <tests_dir>
#
# Rule (d) — NO UNDECLARED MEMBER. This walks file -> declaration: does
# every file physically present under a harness root's own module dir have a
# reachable `mod` declaration anywhere in the root's mod-graph at all. A `.rs`
# file under `crates/<c>/tests/harness_<subsystem>/` with no reachable
# declaration is never compiled by rustc, so its `#[test]` fns vanish
# silently — no compile error, no link error, no test-count signal.
#
# For every root `harness_layout_roots` enumerates that has a module dir
# (`_harness_layout_root_moddir`; a single-file harness with no module dir has
# nothing to scan), compares every *.rs file found under that module dir at
# any depth, a main.rs root itself excepted, against harness-layout-lib.sh's
# harness_layout_declared_members, and flags
# any file absent from that set. Both sides of the comparison are run through
# `_harness_layout_norm_path` — the declared set already comes normalized
# (harness_layout_declared_members' contract), and the `find` result and the
# <tests_dir> prefix used to derive `member=` are normalized here — so a
# `#[path]` value written as `./harness_sub/a.rs` or a `..`-round-trip cannot
# compare unequal to its canonical form and false-fire (the same moddir-prefix
# hazard harness-layout-lib.sh's header calls out). `member=` is always the
# canonical, <tests_dir>-relative form (`harness_sub/a.rs`) a developer can
# paste straight into `#[path = "…"]`, never a `./`- or `..`-bearing echo of
# whatever form the caller's <tests_dir> or the file's declaration happened to
# use.
#
# Prints one structured FAIL line per violation and returns 1 if <crate> has
# any. On a clean crate emits ONE aggregate `PASS crate=<c>
# scan=undeclared-members roots=<n> members=<n>` line and returns 0. The
# `crate=<c>` field tells the archived merge-verify log's per-crate lines
# apart (task #7042 amendment: an earlier cut of this rule dropped it). The
# member count is this rule's own non-vacuity witness: a
# detector that visited every root but silently compared zero member files
# (a broken find glob, a moddir guard that always `continue`s, an over-broad
# declared set) would otherwise return 0 just as vacuously as the
# silent-coverage-loss failure mode this whole rule exists to close, one
# level up — so the count is emitted into the structured grammar (and hence
# the archived merge-verify log) rather than left as an internal bash
# variable a future reader would have to re-derive. `roots=` counts every root
# of either shape in <tests_dir> (including a single-file harness with no
# module dir, which contributes 0 to `members=`); `members=` counts every *.rs
# file compared under a module dir at any depth, declared or not, never a
# main.rs root.
# Parameterized on <tests_dir> so hermetic fixtures drive it exactly as live.
#
# KNOWN LIMITATION (documented in harness-layout-lib.sh's
# _harness_layout_walk_unit header, not fixed here): the shared walk this
# rule's declared-member set is built from resolves a decl by the declaring
# FILE's directory only, with no awareness of inline `mod outer { ... }`
# block nesting — a decl textually inside such a block reads as declared
# even where rustc would resolve it under a subdirectory this walk never
# looks in. No live harness root uses that shape today, so this is a
# documented latent gap, not a current miscount.
# ---------------------------------------------------------------------------
harness_undeclared_member_violations() {
    local crate="$1"
    local tests_dir="$2"

    local violations=0 roots=0 members=0
    local root root_norm moddir f member decl tests_dir_norm

    if [ ! -d "$tests_dir" ]; then
        _emit FAIL "crate=$crate" "dir=$tests_dir" "reason=missing-tests-dir"
        return 1
    fi

    _harness_layout_norm_path "$tests_dir"; tests_dir_norm="$_HL_NORM_OUT"

    while IFS= read -r root; do
        roots=$((roots + 1))
        _harness_layout_root_moddir "$root"; moddir="$_HL_MODDIR_OUT"
        [ -d "$moddir" ] || continue        # single-file harness: nothing to scan
        _harness_layout_norm_path "$root"; root_norm="$_HL_NORM_OUT"

        # Rebuilt fresh per root: membership is root-scoped, not crate-scoped.
        # Keys are already normalized (harness_layout_declared_members' own
        # contract), so only the `find` side below needs normalizing to match.
        local -A _declared=()
        while IFS= read -r decl; do
            [ -n "$decl" ] || continue
            _declared["$decl"]=1
        done < <(harness_layout_declared_members "$root")

        # Process substitution (not a pipe) draining to completion — the same
        # esc-5172-1 SIGPIPE-141 posture harness_layout_unit_lines documents.
        while IFS= read -r -d '' f; do
            _harness_layout_norm_path "$f"
            f="$_HL_NORM_OUT"
            [ "$f" = "$root_norm" ] && continue   # a main.rs root is not a member
            members=$((members + 1))
            [ -n "${_declared["$f"]:-}" ] && continue
            member="${f#"$tests_dir_norm"/}"
            _emit FAIL "crate=$crate" "file=$root" "reason=undeclared-member" "member=$member"
            violations=$((violations + 1))
        done < <(find "$moddir" -type f -name '*.rs' -print0)
    done < <(harness_layout_roots "$tests_dir")

    if [ "$violations" -gt 0 ]; then
        return 1
    fi
    _emit PASS "crate=$crate" "scan=undeclared-members" "roots=$roots" "members=$members"
    return 0
}

# ---------------------------------------------------------------------------
# harness_stale_selector_violations <root_dir> <scan_path>...
#
# PRD §6 BT-2 detector: no repo-resident selector names a PRE-consolidation
# compile-unit id. Derives the set of consolidated stems from disk (every
# `*.rs` under any `crates/*/tests/harness_<subsystem>/` module directory —
# precisely the ids that used to be standalone binaries), then flags any
# `binary(<stem>)` filterset atom or `--test <stem>` cargo/nextest target
# selector in <scan_path>... that names one. Such a selector silently selects
# NOTHING (`binary()`) or hard-errors with `no test target named <stem>`
# (`--test`) — the exact staleness this task fixed by hand in the
# auto-type-param PRD. A `main.rs` is a unit's root, never a former standalone
# id, so `main` is dropped from the stem set.
#
# DELIBERATE LIMIT (stated, not silently capped): the third breakage form — a
# `test(=<bare_name>)` selector naming a pre-consolidation TEST name, which now
# needs a `<file>::` prefix — is not statically detectable, since test names
# only exist in a compiled `cargo nextest list`. BT-1's #[test]-fn count check
# is what covers that axis. This detector covers the two forms that ARE
# decidable from the tree: compile-unit / target names.
#
# Prints one structured FAIL line per violation; returns 1 on any. <root_dir>
# is parameterized so hermetic fixtures drive it exactly as the live tree does.
# ---------------------------------------------------------------------------
harness_stale_selector_violations() {
    local root_dir="$1"
    shift

    local violations=0
    local stems_file d p atom file stem

    stems_file="$(mktemp)"; _TMPDIRS+=("$stems_file")
    for d in "$root_dir"/crates/*/tests/harness_*/; do
        [ -d "$d" ] || continue
        find "$d" -type f -name '*.rs' 2>/dev/null
    done | sed 's|.*/||; s|\.rs$||; /^main$/d' | sort -u > "$stems_file"

    # No consolidated stems yet (pre-W1 tree, or a fixture with none) => nothing
    # can be stale. Not a vacuous pass: the live tree has 300+ stems, and
    # Section 7's non-vacuity assert pins that.
    if [ ! -s "$stems_file" ]; then
        _emit PASS "scan=selectors" "stems=0"
        return 0
    fi

    for p in "$@"; do
        [ -e "$p" ] || continue
        while IFS= read -r atom; do
            [ -n "$atom" ] || continue
            file="${atom%%:*}"
            stem="${atom#*:}"
            # Normalize both accepted atom shapes down to the bare stem.
            stem="${stem#binary(}"
            stem="${stem%)}"
            stem="${stem##--test*[[:space:]]}"
            grep -qxF "$stem" "$stems_file" || continue
            _emit FAIL "crate=-" "file=$file" "reason=stale-selector" "stem=$stem"
            violations=$((violations + 1))
        done < <(grep -rHoE 'binary\([A-Za-z_][A-Za-z0-9_]*\)|--test[[:space:]]+[A-Za-z_][A-Za-z0-9_]*' \
                    "$p" 2>/dev/null || true)
    done

    if [ "$violations" -gt 0 ]; then
        return 1
    fi
    _emit PASS "scan=selectors" "stems=$(wc -l < "$stems_file" | tr -d ' ')"
    return 0
}

# ---------------------------------------------------------------------------
# The live non-vacuity scans. Each takes a <root_dir>, so Section 11c proves
# the BT2 main.rs-only tree with the same code (and the same FLOOR_* /
# MODULE_WITNESS_* constants) the live sections run on the real tree.
# ---------------------------------------------------------------------------

# _s5bc_scan <root_dir> <crate>... — Sections 5b/5c's witnesses over every root
# in <root_dir>/crates/<crate>/tests. Sets _S5BC_MODULE_WITNESS to the first
# root whose unit has module_lines over MODULE_WITNESS_MODULE_ABOVE (the
# module dir is read and its members are charged to it), and
# _S5BC_EXTERNAL_WITNESS to the first with external_files > 0 (the external
# walk is wired); each is empty when no root shows it. Stops once both are in
# hand. Paths, not flags: a fixture tree's witness cannot be satisfied by a
# scan of the live tree, and the live witness reaches the archived log.
_s5bc_scan() {
    local root_dir="$1"
    shift
    local c f tuple total root mod files ext extfiles

    _S5BC_MODULE_WITNESS=""
    _S5BC_EXTERNAL_WITNESS=""
    for c in "$@"; do
        while IFS= read -r f; do
            [ -n "$_S5BC_MODULE_WITNESS" ] && [ -n "$_S5BC_EXTERNAL_WITNESS" ] && return 0
            tuple="$(harness_layout_unit_lines "$f" 2>/dev/null)" || continue
            read -r total root mod files ext extfiles <<<"$tuple"
            # Each fact gates on its OWN fields being numeric, so a garbled
            # field cannot suppress the other witness.
            if [ -z "$_S5BC_MODULE_WITNESS" ] \
               && [[ "$mod" =~ ^[0-9]+$ ]] \
               && [ "$mod" -gt "$MODULE_WITNESS_MODULE_ABOVE" ]; then
                _S5BC_MODULE_WITNESS="$f"
            fi
            if [ -z "$_S5BC_EXTERNAL_WITNESS" ] \
               && [[ "$ext" =~ ^[0-9]+$ ]] && [[ "$extfiles" =~ ^[0-9]+$ ]] \
               && [ "$extfiles" -gt 0 ] && [ "$ext" -gt 0 ]; then
                _S5BC_EXTERNAL_WITNESS="$f"
            fi
        done < <(harness_layout_roots "$root_dir/crates/$c/tests")
    done
    return 0
}

# _s10_scan <root_dir> <s10_out> — ONE pass over every <root_dir>/crates/*/tests
# dir holding a harness root (any crate, not only the consolidatable ones),
# running Section 10's harness_undeclared_member_violations into <s10_out>.
# Sets _S10_ROOTS (roots counted from harness_layout_roots, the count the
# section's floor reads) and _S10_RC (1 if any crate failed, else 0).
_s10_scan() {
    local root_dir="$1" s10_out="$2"
    local d c
    local -a roots

    _S10_ROOTS=0
    _S10_RC=0
    : > "$s10_out"
    for d in "$root_dir"/crates/*/tests; do
        [ -d "$d" ] || continue
        mapfile -t roots < <(harness_layout_roots "$d")
        [ "${#roots[@]}" -gt 0 ] || continue
        _S10_ROOTS=$((_S10_ROOTS + ${#roots[@]}))
        c="${d%/tests}"; c="${c##*/}"
        harness_undeclared_member_violations "$c" "$d" >> "$s10_out" 2>/dev/null || _S10_RC=1
    done
    return 0
}

# _s10_members_sum <s10_out> — print the sum of the `members=` fields of the
# Section 10 PASS lines in <s10_out> (0 when there are none). `|| true`: under
# pipefail a legitimate zero-match grep exits 1, which awk's END never masks.
_s10_members_sum() {
    grep -E '^HARNESS_KLOC_CAP PASS crate=[A-Za-z0-9_-]+ scan=undeclared-members roots=[0-9]+ members=[0-9]+$' "$1" \
        | awk -F'members=' '{sum += $2} END {print sum + 0}' || true
}

# _s7_stem_count <root_dir> — print the number of former-standalone stems in
# <root_dir>: every *.rs under a crates/*/tests/harness_*/ unit dir except a
# main.rs root. Counted off the tree, independently of
# harness_stale_selector_violations, so a detector regression fails once.
_s7_stem_count() {
    local d n=0
    for d in "$1"/crates/*/tests/harness_*/; do
        [ -d "$d" ] || continue
        n=$((n + $(find "$d" -type f -name '*.rs' ! -name main.rs | wc -l)))
    done
    printf '%s\n' "$n"
}

echo "=== Harness-layout contract + anti-re-accretion kLOC-cap drift guard ==="

# Collect every mktemp -d / mktemp path for a SINGLE EXIT cleanup (the
# test_no_new_wallclock_upper_bounds.sh idiom): individual `trap ... EXIT`
# calls replace one another, so one handler over an array removes every
# fixture regardless of which section runs last. `rm -rf` covers both the
# tmpdirs and the tmpfiles collected below.
_TMPDIRS=()
trap '[ "${#_TMPDIRS[@]}" -gt 0 ] && rm -rf "${_TMPDIRS[@]}"' EXIT

# ===========================================================================
# Section 1: rule (a) — the kLOC cap fires on an over-cap harness_*.rs.
# ===========================================================================
echo ""
echo "--- Section 1: kLOC cap fires on a 21k-line harness ---"

_s1_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1_dir")

# Generate EXACTLY 21000 lines (21000 > CAP 20000 by construction). awk (not
# `yes | head`): under `set -o pipefail` a `head` that closes the pipe SIGPIPEs
# the still-writing `yes` (141), aborting the script under `set -e` — the
# esc-5172-1 hazard. awk runs to completion, no pipe, no SIGPIPE.
awk 'BEGIN { for (i = 0; i < 21000; i++) print "// x" }' > "$_s1_dir/harness_big.rs"

_s1_out="$(mktemp)"; _TMPDIRS+=("$_s1_out")
_s1_rc=0
harness_layout_violations synthcrate "$_s1_dir" 20000 \
    > "$_s1_out" 2>/dev/null || _s1_rc=$?

assert "1: over-cap harness_big.rs fires the kLOC cap (returns 1)" \
    test "$_s1_rc" -eq 1
assert "1: cap violation emitted as a structured FAIL line (exceeds-cap, lines=21000 cap=20000)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_big\.rs reason=exceeds-cap lines=21000 cap=20000' "$_s1_out"

# ===========================================================================
# Section 1b: rule (a) — the kLOC cap AGGREGATES the harness root + its own
# harness_<subsystem>/ module directory, not the root file alone.
# ===========================================================================
echo ""
echo "--- Section 1b: kLOC cap aggregates the harness module dir ---"

# Fixture A: a SMALL root (100 lines, innocuous under a root-only measure)
# with a module dir that pushes the aggregate to 20100 > cap 20000.
_s1b_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1b_dir")
mkdir -p "$_s1b_dir/harness_split"
awk 'BEGIN { for (i = 0; i < 100; i++) print "// x" }'  > "$_s1b_dir/harness_split.rs"
awk 'BEGIN { for (i = 0; i < 6667; i++) print "// x" }' > "$_s1b_dir/harness_split/a.rs"
awk 'BEGIN { for (i = 0; i < 6667; i++) print "// x" }' > "$_s1b_dir/harness_split/b.rs"
awk 'BEGIN { for (i = 0; i < 6666; i++) print "// x" }' > "$_s1b_dir/harness_split/c.rs"

_s1b_out="$(mktemp)"; _TMPDIRS+=("$_s1b_out")
_s1b_rc=0
harness_layout_violations synthcrate "$_s1b_dir" 20000 \
    > "$_s1b_out" 2>/dev/null || _s1b_rc=$?

assert "1b: a 100-line root with a 20000-line module dir fires the kLOC cap (returns 1, aggregate 20100 > 20000)" \
    test "$_s1b_rc" -eq 1
assert "1b: cap violation reports the AGGREGATE (lines=20100), not the 100-line root" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_split\.rs reason=exceeds-cap lines=20100 cap=20000' "$_s1b_out"

# BOUNDARY PRECISION companion: aggregate EXACTLY AT the cap (1-line root +
# 19999-line module dir = 20000) must NOT fire — pins `-gt` (strictly
# greater), not `-ge`, now that the aggregate (not the root) is the compared
# quantity.
_s1b2_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1b2_dir")
mkdir -p "$_s1b2_dir/harness_boundary"
awk 'BEGIN { for (i = 0; i < 1; i++) print "// x" }'     > "$_s1b2_dir/harness_boundary.rs"
awk 'BEGIN { for (i = 0; i < 19999; i++) print "// x" }' > "$_s1b2_dir/harness_boundary/only.rs"

_s1b2_out="$(mktemp)"; _TMPDIRS+=("$_s1b2_out")
_s1b2_rc=0
harness_layout_violations synthcrate "$_s1b2_dir" 20000 \
    > "$_s1b2_out" 2>/dev/null || _s1b2_rc=$?

assert "1b: aggregate EXACTLY at the cap (20000) does not fire (returns 0, boundary is -gt not -ge)" \
    test "$_s1b2_rc" -eq 0
assert "1b: at-boundary crate emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate' "$_s1b2_out"
assert "1b: at-boundary crate emits no FAIL line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s1b2_out"

# ===========================================================================
# Section 1c: rule (a) — the module-dir walk RECURSES into nested subdirs and
# counts ONLY *.rs files.
# ===========================================================================
echo ""
echo "--- Section 1c: module-dir walk is recursive and .rs-only ---"

_s1c_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1c_dir")
mkdir -p "$_s1c_dir/harness_nested/deep"
awk 'BEGIN { for (i = 0; i < 10; i++) print "// x" }'    > "$_s1c_dir/harness_nested.rs"
awk 'BEGIN { for (i = 0; i < 5; i++) print "// x" }'     > "$_s1c_dir/harness_nested/a.rs"
awk 'BEGIN { for (i = 0; i < 7; i++) print "// x" }'     > "$_s1c_dir/harness_nested/deep/b.rs"
awk 'BEGIN { for (i = 0; i < 50000; i++) print "// x" }' > "$_s1c_dir/harness_nested/notes.txt"

_s1c_tuple="$(harness_layout_unit_lines "$_s1c_dir/harness_nested.rs")"
assert "1c: harness_layout_unit_lines recurses into nested subdirs and counts only *.rs (total=22 root=10 module=12 files=2, no external includes: 0 0)" \
    test "$_s1c_tuple" = "22 10 12 2 0 0"

_s1c_out="$(mktemp)"; _TMPDIRS+=("$_s1c_out")
_s1c_rc=0
harness_layout_violations synthcrate "$_s1c_dir" 20000 \
    > "$_s1c_out" 2>/dev/null || _s1c_rc=$?

assert "1c: a 50000-line colocated non-.rs fixture file never REDs the merge gate (returns 0)" \
    test "$_s1c_rc" -eq 0
assert "1c: clean scan emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate' "$_s1c_out"
assert "1c: clean scan emits no FAIL line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s1c_out"

# Companion precision: an ORPHAN module dir — one with neither a sibling
# harness_orphan.rs nor its own main.rs — is not a compile unit and must be
# silently ignored, pinned against a future rewrite that starts walking
# directories directly.
#
# Rule (d) (Section 10 below) preserves this pin rather than conflicting
# with it: both harness_layout_violations here and
# harness_undeclared_member_violations enumerate roots via
# `harness_layout_roots`, so an orphan dir has no root and is never visited
# by EITHER rule — there is nothing for rule (d) to compare an orphan dir's
# files against, and reporting them undeclared would just be this same
# silent-ignore behavior restated as a false positive.
_s1c_orphan_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1c_orphan_dir")
mkdir -p "$_s1c_orphan_dir/harness_orphan"
awk 'BEGIN { for (i = 0; i < 3; i++) print "// x" }' > "$_s1c_orphan_dir/harness_orphan/x.rs"

_s1c_orphan_out="$(mktemp)"; _TMPDIRS+=("$_s1c_orphan_out")
_s1c_orphan_rc=0
harness_layout_violations synthcrate "$_s1c_orphan_dir" 20000 \
    > "$_s1c_orphan_out" 2>/dev/null || _s1c_orphan_rc=$?

assert "1c: an orphan module dir with no sibling root is silently ignored (returns 0)" \
    test "$_s1c_orphan_rc" -eq 0
assert "1c: orphan-dir scan emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate' "$_s1c_orphan_out"
assert "1c: orphan-dir scan emits no FAIL line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s1c_orphan_out"

# ===========================================================================
# Section 1d: rule (c) — the exceeds-cap verdict carries the root/module
# breakdown, not just the aggregate total (diagnosability: a developer
# reading `lines=20100` on a 100-line root file must be told where the lines
# actually are).
# ===========================================================================
echo ""
echo "--- Section 1d: exceeds-cap verdict carries the root/module breakdown ---"

# Reuses Section 1b's already-captured $_s1b_out (100-line root + 20000-line
# module dir, aggregate 20100 > cap 20000) and Section 1's already-captured
# $_s1_out (21000-line single-file harness, no module dir) instead of
# regenerating either ~20k-line fixture and re-scanning: both sections drive
# the same harness_layout_violations code path / _emit call this section
# pins, so their captured output already carries whatever breakdown fields
# rule (a) emits. Section 1/1b's own asserts are NOT `$`-anchored, so they
# pass regardless of whether the breakdown fields are present; the anchored
# asserts below are what actually pin the fields' presence, values, AND that
# they are appended AFTER `cap=` (not inserted before `lines=`, which would
# break Section 1's existing regex).
assert "1d: exceeds-cap verdict appends root_lines/module_lines/module_files AFTER cap= (module-dir case)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_split\.rs reason=exceeds-cap lines=20100 cap=20000 root_lines=100 module_lines=20000 module_files=3 external_lines=0 external_files=0$' "$_s1b_out"

# Coherence for a single-file harness (no module dir): root_lines equals the
# whole total and module_lines/module_files are both 0.
assert "1d: exceeds-cap verdict reports a coherent breakdown for a single-file harness (no module dir: root_lines=21000 module_lines=0 module_files=0)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_big\.rs reason=exceeds-cap lines=21000 cap=20000 root_lines=21000 module_lines=0 module_files=0 external_lines=0 external_files=0$' "$_s1_out"

# ===========================================================================
# Section 1e: rule (a) — EXTERNAL (out-of-module-dir) includes are attributed
# to the compile unit.
#
# A harness root may `#[path]`- or bare-`mod`-include a file that lives OUTSIDE
# its own `harness_<subsystem>/` module directory — in this tree, the shared
# `tests/common/` helpers. rustc compiles a separate copy of every such file
# into EVERY including binary, so those lines are real per-unit compile cost and
# rule (a)'s cap governs them. Leaving them unattributed is not a neutral
# simplification: it is a directionally exploitable bypass of the C2 ratchet
# (move code to `tests/common/`, `#[path]`-include it, cap evaded).
#
# `harness_layout_unit_lines` therefore reports a SIX-field tuple
#     "<total> <root_lines> <module_lines> <module_files> <external_lines> <external_files>"
# with total = root_lines + module_lines + external_lines. The fixtures below
# pin ALL THREE of rustc's resolution rules (`#[path]`-relative; bare `mod` in
# the crate root / a `mod.rs`, against the containing dir; bare `mod` elsewhere,
# against the file's STEM dir) in BOTH attribute spellings (attribute on its own
# line, and the one-line `#[path = "…"] mod x;`), plus transitivity, visited-set
# dedup, the unresolvable-target case, and the no-double-counting boundary
# against the existing module-dir `find` walk.
#
# Each assert is an arithmetic equality over the whole tuple, so a resolution
# regression cannot hide: it either drops lines or (with the Fixture E decoys)
# binds the wrong file, and both move the total.
# ===========================================================================
echo ""
echo "--- Section 1e: external (out-of-module-dir) includes are attributed ---"

# --- Fixture A: an escaping `#[path]` IS external; an in-module-dir `#[path]`
#     is NOT double-counted (it is already counted by the find walk). ---
_s1e_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e_dir")
mkdir -p "$_s1e_dir/harness_ext" "$_s1e_dir/shared"
{
    printf '#[path = "shared/helper.rs"]\n'
    printf 'mod helper;\n'
    printf '#[path = "harness_ext/inner.rs"]\n'
    printf 'mod inner;\n'
} > "$_s1e_dir/harness_ext.rs"                                    # root: 4 lines
awk 'BEGIN { for (i = 0; i < 30; i++) print "// x" }' > "$_s1e_dir/harness_ext/inner.rs"
awk 'BEGIN { for (i = 0; i < 40; i++) print "// x" }' > "$_s1e_dir/shared/helper.rs"

_s1e_tuple="$(harness_layout_unit_lines "$_s1e_dir/harness_ext.rs")"
assert "1e: an escaping #[path] include is attributed as external, and an in-module-dir #[path] is NOT double-counted (total=74 root=4 module=30 files=1 external=40 extfiles=1)" \
    test "$_s1e_tuple" = "74 4 30 1 40 1"

# --- Fixture B: a bare `mod common;` resolving to the retained `tests/` sibling
#     is external; the walk is TRANSITIVE through it; a file reachable twice is
#     counted ONCE; an unresolvable target contributes 0 without aborting. ---
_s1e2_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e2_dir")
mkdir -p "$_s1e2_dir/common"
{
    # (ii) crate-root-relative bare `mod` onto the retained sibling directory
    #      module `tests/common/mod.rs` — the ONE principled C1 exception.
    printf 'mod common;\n'
    # (iv) a SECOND declaration resolving to the very same file: visited-set
    #      dedup must count common/mod.rs exactly once.
    printf '#[path = "common/mod.rs"]\n'
    printf 'mod common_again;\n'
    # (v) a target that does not exist on disk: contributes 0, and must not
    #     abort this `set -euo pipefail` script.
    printf 'mod does_not_exist;\n'
} > "$_s1e2_dir/harness_sib.rs"                                   # root: 4 lines
# (iii) transitivity: common/mod.rs itself declares a submodule (this is the
#       live reify-eval shape — common/mod.rs declares as_printed).
#       `mod.rs` resolves a bare `mod sub;` against its OWN directory.
{
    printf 'pub mod sub;\n'
    printf 'pub fn helper() {}\n'
} > "$_s1e2_dir/common/mod.rs"                                    # 2 lines
awk 'BEGIN { for (i = 0; i < 13; i++) print "// x" }' > "$_s1e2_dir/common/sub.rs"

_s1e2_rc=0
_s1e2_tuple="$(harness_layout_unit_lines "$_s1e2_dir/harness_sib.rs")" || _s1e2_rc=$?
assert "1e: an unresolvable \`mod\` target neither aborts nor errors the measure (rc 0)" \
    test "$_s1e2_rc" -eq 0
assert "1e: bare-\`mod\` sibling + transitive submodule are external, double-reached file counted once (total=19 root=4 module=0 files=0 external=15 extfiles=2)" \
    test "$_s1e2_tuple" = "19 4 0 0 15 2"

# --- Fixture C: a file INSIDE the module dir is TRAVERSED (its own escaping
#     include is attributed) even though the file itself is not re-counted —
#     the two halves of the in-module-dir rule, pinned together. Also pins that
#     a `../`-relative `#[path]` is resolved, not string-matched: the naive
#     prefix test would misread `harness_deep/../shared/deep.rs` as "inside the
#     module dir" and silently drop it. ---
_s1e3_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e3_dir")
mkdir -p "$_s1e3_dir/harness_deep" "$_s1e3_dir/shared"
{
    printf '#[path = "harness_deep/inner.rs"]\n'
    printf 'mod inner;\n'
} > "$_s1e3_dir/harness_deep.rs"                                  # root: 2 lines
{
    printf '#[path = "../shared/deep.rs"]\n'
    printf 'mod deep;\n'
    awk 'BEGIN { for (i = 0; i < 8; i++) print "// x" }'
} > "$_s1e3_dir/harness_deep/inner.rs"                            # 10 lines
awk 'BEGIN { for (i = 0; i < 17; i++) print "// x" }' > "$_s1e3_dir/shared/deep.rs"

_s1e3_tuple="$(harness_layout_unit_lines "$_s1e3_dir/harness_deep.rs")"
assert "1e: a module-dir file is traversed so ITS escaping ../ include is attributed, without re-counting the module-dir file (total=29 root=2 module=10 files=1 external=17 extfiles=1)" \
    test "$_s1e3_tuple" = "29 2 10 1 17 1"

# --- Fixture D: the SINGLE-LINE `#[path = "…"] mod x;` form is attributed, and
#     it CONSUMES its own attribute — a bare `mod` on the next line must still
#     resolve as bare. If the pending attribute leaked, `mod sibling;` would be
#     re-resolved to the already-visited one_line.rs, dedup would drop it, and
#     sibling.rs's 5 lines would vanish from the measure. ---
_s1e4_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e4_dir")
mkdir -p "$_s1e4_dir/shared"
{
    printf '#[path = "shared/one_line.rs"] mod one_line;\n'
    printf 'mod sibling;\n'
} > "$_s1e4_dir/harness_oneline.rs"                                # root: 2 lines
awk 'BEGIN { for (i = 0; i < 11; i++) print "// x" }' > "$_s1e4_dir/shared/one_line.rs"
awk 'BEGIN { for (i = 0; i <  5; i++) print "// x" }' > "$_s1e4_dir/sibling.rs"

_s1e4_tuple="$(harness_layout_unit_lines "$_s1e4_dir/harness_oneline.rs")"
assert "1e: a single-line \`#[path = \"…\"] mod x;\` is attributed AND consumes its own attribute, so the next bare \`mod\` still resolves as bare (total=18 root=2 module=0 files=0 external=16 extfiles=2)" \
    test "$_s1e4_tuple" = "18 2 0 0 16 2"

# --- Fixture E: rustc's THIRD resolution rule — a bare `mod X;` in a module
#     file that is neither the crate root nor a `mod.rs` resolves against that
#     file's STEM directory (`${F%.rs}/X.rs`, else `${F%.rs}/X/mod.rs`), not
#     against its containing directory. Both candidate forms are exercised.
#
#     The two DECOYS are what make this discriminating rather than merely
#     present: they sit exactly where a regression that collapsed the stem-dir
#     branch to the containing dir would look. Without them such a regression
#     would only DROP the includes; with them it silently binds the WRONG files
#     (101+103 instead of 23+29) — the same silent-mis-bind failure mode the C1
#     `#[path]` mandate exists to prevent, now caught by an arithmetic assert. ---
_s1e5_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e5_dir")
mkdir -p "$_s1e5_dir/shared/outer/other" "$_s1e5_dir/shared/other"
{
    printf '#[path = "shared/outer.rs"]\n'
    printf 'mod outer;\n'
} > "$_s1e5_dir/harness_stem.rs"                                   # root: 2 lines
{
    printf 'mod helper;\n'                     # -> shared/outer/helper.rs
    printf 'mod other;\n'                      # -> shared/outer/other/mod.rs
} > "$_s1e5_dir/shared/outer.rs"                                   # 2 lines
awk 'BEGIN { for (i = 0; i < 23; i++) print "// x" }' > "$_s1e5_dir/shared/outer/helper.rs"
awk 'BEGIN { for (i = 0; i < 29; i++) print "// x" }' > "$_s1e5_dir/shared/outer/other/mod.rs"
# Decoys: reachable ONLY by a containing-dir (wrong) resolution. Never counted.
awk 'BEGIN { for (i = 0; i < 101; i++) print "// x" }' > "$_s1e5_dir/shared/helper.rs"
awk 'BEGIN { for (i = 0; i < 103; i++) print "// x" }' > "$_s1e5_dir/shared/other/mod.rs"

_s1e5_tuple="$(harness_layout_unit_lines "$_s1e5_dir/harness_stem.rs")"
assert "1e: a bare \`mod\` in a non-root non-mod.rs file resolves against the file's STEM dir, in both the .rs and the dir/mod.rs form, and does not bind the containing-dir decoys (total=56 root=2 module=0 files=0 external=54 extfiles=3)" \
    test "$_s1e5_tuple" = "56 2 0 0 54 3"

# --- Regression (task #7042 amendment): `_HL_WALK_VISITED` (declared -gA
# inside `_harness_layout_walk_unit`) is RESET at the top of every call — "a
# second call must not inherit the first's visited set" per that function's
# own header. Nothing exercised that reset until now: dropping the `=()`
# would make a second same-shell call on a root that shares an external
# include skip the already-visited file and undercount it, and every fixture
# above either lives in its own tmpdir (no shared path to leak across) or is
# invoked via `$(…)` (which forks a SUBSHELL, so any leaked-or-reset state
# never escapes back to this shell to be observed).
#
# Two roots in ONE dir both `#[path]`-include the SAME external file, called
# via plain output REDIRECTION (`>`), not `$(…)`: a redirected shell-function
# call runs in THIS shell (no fork), so `_HL_WALK_VISITED`'s global state
# genuinely persists — or, if the reset regressed, leaks — between the two
# calls exactly as it would across two `harness_layout_unit_lines` calls in a
# real caller's loop (e.g. run_harness_layout_scan's per-crate loop, or
# Section 5b's _s5bc_scan). ---
_s1e6_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1e6_dir")
mkdir -p "$_s1e6_dir/common"
{
    printf '#[path = "common/shared.rs"]\n'
    printf 'mod shared;\n'
} > "$_s1e6_dir/harness_alpha.rs"                                 # root: 2 lines
{
    printf '#[path = "common/shared.rs"]\n'
    printf 'mod shared;\n'
} > "$_s1e6_dir/harness_beta.rs"                                  # root: 2 lines
awk 'BEGIN { for (i = 0; i < 9; i++) print "// x" }' > "$_s1e6_dir/common/shared.rs"

_s1e6_out1="$(mktemp)"; _TMPDIRS+=("$_s1e6_out1")
_s1e6_out2="$(mktemp)"; _TMPDIRS+=("$_s1e6_out2")
harness_layout_unit_lines "$_s1e6_dir/harness_alpha.rs" > "$_s1e6_out1"
harness_layout_unit_lines "$_s1e6_dir/harness_beta.rs" > "$_s1e6_out2"
_s1e6_tuple1="$(cat "$_s1e6_out1")"
_s1e6_tuple2="$(cat "$_s1e6_out2")"

assert "1e: first same-shell call reports the shared external include (total=11 root=2 module=0 files=0 external=9 extfiles=1)" \
    test "$_s1e6_tuple1" = "11 2 0 0 9 1"
assert "1e: a SECOND same-shell call on a different root sharing the same external include still reports it — _HL_WALK_VISITED did not leak across calls (total=11 root=2 module=0 files=0 external=9 extfiles=1)" \
    test "$_s1e6_tuple2" = "11 2 0 0 9 1"

# --- Coherence: the total is exactly root + module + external in every case. ---
_s1e_total_coherent() {
    local tuple total root mod files ext extfiles
    for tuple in "$_s1e_tuple" "$_s1e2_tuple" "$_s1e3_tuple" "$_s1e4_tuple" "$_s1e5_tuple" "$_s1e6_tuple1" "$_s1e6_tuple2"; do
        read -r total root mod files ext extfiles <<<"$tuple"
        [ "$total" -eq $((root + mod + ext)) ] || return 1
    done
    return 0
}
assert "1e: total == root_lines + module_lines + external_lines across every fixture" \
    _s1e_total_coherent

# ===========================================================================
# Section 1f: rules (a)+(c) — the exceeds-cap VERDICT carries the external
# breakdown, and a unit goes over the cap on the strength of its external
# includes alone.
#
# This is the behavioural core of task #5620: before attribution, a harness
# whose root + module dir sit comfortably under the cap could carry unbounded
# extra compile cost through a `#[path]` include that escapes the module dir,
# and the gate would never fire. The fixture below is exactly that shape.
#
# The two new fields are APPENDED after `module_files=` — never inserted before
# `lines=` — so Section 1/1b's unanchored regexes keep passing (the same
# append-don't-insert discipline Section 1d states). They let an operator
# reading an archived merge-verify log tell "split the module dir" from "trim
# the root" from "this unit is over ONLY because of a shared tests/common/
# include" without re-deriving anything by hand.
# ===========================================================================
echo ""
echo "--- Section 1f: exceeds-cap verdict carries the external breakdown ---"

_s1f_dir="$(mktemp -d)"; _TMPDIRS+=("$_s1f_dir")
mkdir -p "$_s1f_dir/harness_extcap" "$_s1f_dir/shared"
# Root + module dir = 15004 lines, comfortably UNDER the cap. The escaping
# `#[path = "shared/big.rs"]` include adds 6000 -> 21004, OVER the cap.
{
    printf '#[path = "shared/big.rs"]\n'
    printf 'mod big;\n'
    printf '#[path = "harness_extcap/local.rs"]\n'
    printf 'mod local;\n'
} > "$_s1f_dir/harness_extcap.rs"                                 # root: 4 lines
awk 'BEGIN { for (i = 0; i < 15000; i++) print "// x" }' > "$_s1f_dir/harness_extcap/local.rs"
awk 'BEGIN { for (i = 0; i < 6000; i++) print "// x" }'  > "$_s1f_dir/shared/big.rs"
# Second unit in the SAME scan, over cap on its own lines with NO external
# include: pins that the external fields are emitted UNCONDITIONALLY and are
# re-derived per file (a stale carry-over from the unit above would show up
# here as a non-zero external_lines).
awk 'BEGIN { for (i = 0; i < 20001; i++) print "// x" }' > "$_s1f_dir/harness_plain.rs"

_s1f_out="$(mktemp)"; _TMPDIRS+=("$_s1f_out")
_s1f_rc=0
harness_layout_violations synthcrate "$_s1f_dir" 20000 \
    > "$_s1f_out" 2>/dev/null || _s1f_rc=$?

assert "1f: a harness UNDER cap on root+module (15004) fires once its escaping #[path] include is attributed (returns 1)" \
    test "$_s1f_rc" -eq 1
assert "1f: exceeds-cap verdict appends external_lines/external_files AFTER module_files= (lines=21004, external_lines=6000 external_files=1)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_extcap\.rs reason=exceeds-cap lines=21004 cap=20000 root_lines=4 module_lines=15000 module_files=1 external_lines=6000 external_files=1$' "$_s1f_out"
assert "1f: a unit with no external includes reports external_lines=0 external_files=0 in the same scan (fields unconditional, no carry-over)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_plain\.rs reason=exceeds-cap lines=20001 cap=20000 root_lines=20001 module_lines=0 module_files=0 external_lines=0 external_files=0$' "$_s1f_out"

# ===========================================================================
# Section 3: precision / non-vacuity — an under-cap harness is correctly NOT
# flagged, and a clean crate emits a PASS line. Proves the guard is
# green-on-truth, not vacuously red.
# ===========================================================================
echo ""
echo "--- Section 3: precision (an under-cap harness is not flagged) ---"

_s3_dir="$(mktemp -d)"; _TMPDIRS+=("$_s3_dir")
awk 'BEGIN { for (i = 0; i < 100; i++) print "// ok" }' > "$_s3_dir/harness_ok.rs"  # under cap

_s3_out="$(mktemp)"; _TMPDIRS+=("$_s3_out")
_s3_rc=0
harness_layout_violations synthcrate "$_s3_dir" 20000 \
    > "$_s3_out" 2>/dev/null || _s3_rc=$?

assert "3: an under-cap harness is NOT flagged (returns 0)" \
    test "$_s3_rc" -eq 0
assert "3: a clean crate emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate' "$_s3_out"
assert "3: no FAIL line is emitted for a clean crate (precision)" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s3_out"

# ===========================================================================
# Section 4: rule (c) — the aggregate SUMMARY line is machine-parseable, and
# EVERY emitted line obeys the canonical grammar (not a log-scrape). Drive TWO
# synthetic crates (one clean, one with a violation) through the aggregating
# driver run_harness_layout_scan <cap> <crate:dir>...
# ===========================================================================
echo ""
echo "--- Section 4: aggregate SUMMARY grammar (rule c) ---"

_s4_clean_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4_clean_dir")
awk 'BEGIN { for (i = 0; i < 100; i++) print "// ok" }' > "$_s4_clean_dir/harness_ok.rs"  # under cap

_s4_dirty_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4_dirty_dir")
# Over the 20000 cap -> exactly 1 violation.
awk 'BEGIN { for (i = 0; i < 21000; i++) print "// x" }' > "$_s4_dirty_dir/harness_big.rs"

_s4_out="$(mktemp)"; _TMPDIRS+=("$_s4_out")
_s4_rc=0
run_harness_layout_scan 20000 \
    "cleancrate:$_s4_clean_dir" "dirtycrate:$_s4_dirty_dir" \
    > "$_s4_out" 2>/dev/null || _s4_rc=$?

_s4_summary_count="$(grep -cE '^HARNESS_KLOC_CAP SUMMARY crates=2 violations=1 warnings=0$' "$_s4_out" || true)"
assert "4: exactly one structured SUMMARY crates=2 violations=1 warnings=0 line" \
    test "$_s4_summary_count" -eq 1
assert "4: aggregate scan returns non-zero when any crate has a violation (rc 1)" \
    test "$_s4_rc" -eq 1

# Non-blank lines that do NOT match the canonical grammar (`|| true`: the
# clean case is the grep-no-match exit 1).
_s4_bad="$(grep -vE '^[[:space:]]*$' "$_s4_out" | grep -vE '^HARNESS_KLOC_CAP (PASS|FAIL|WARN|SUMMARY) ' || true)"
assert "4: every emitted non-empty line matches the canonical HARNESS_KLOC_CAP grammar" \
    test -z "$_s4_bad"

# ===========================================================================
# Section 4b: rules (a)+(c) — the ADVISORY WARN tier (approaching-cap).
#
# A harness unit that is over WARN_PCT% of the cap but still UNDER it emits a
# `reason=approaching-cap` WARN line, so the squeeze surfaces in ROUTINE gate
# output rather than only on the commit that finally breaks the cap. The tier
# is deliberately ADVISORY: it never changes the exit code and never
# increments `violations=` (a gating WARN would have turned the merge gate RED
# on main for a unit no single task is scoped to fix — see the WARN_PCT
# comment beside CAP_LINES).
#
# Hermetic mktemp -d fixtures in the Section 1/1b idiom, driven through the
# aggregating driver so the SUMMARY field is exercised too.
# ===========================================================================
echo ""
echo "--- Section 4b: advisory WARN tier (approaching-cap) ---"

# --- (a)+(f): a unit at 95% of the passed cap WARNs, and SUMMARY counts it ---
_s4b_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4b_dir")
awk 'BEGIN { for (i = 0; i < 19000; i++) print "// x" }' > "$_s4b_dir/harness_warn.rs"

_s4b_out="$(mktemp)"; _TMPDIRS+=("$_s4b_out")
_s4b_rc=0
run_harness_layout_scan 20000 "synthcrate:$_s4b_dir" \
    > "$_s4b_out" 2>/dev/null || _s4b_rc=$?

# Fully `^...$`-anchored: WARN must carry the SAME five breakdown fields, in the
# same order, as `reason=exceeds-cap`, so rule (c)'s three-remedy reading
# (module_lines dominates -> split; root_lines -> trim; external_lines ->
# re-home the includer) applies to a WARN identically. Case (g) reuses it.
_s4b_warn_re='^HARNESS_KLOC_CAP WARN crate=synthcrate file=.*harness_warn\.rs reason=approaching-cap lines=19000 cap=20000 warn_at=18000 pct=95 root_lines=19000 module_lines=0 module_files=0 external_lines=0 external_files=0$'
_s4b_warn_count="$(grep -cE "$_s4b_warn_re" "$_s4b_out" || true)"
assert "4b: exactly one fully-anchored WARN line with the same breakdown fields as exceeds-cap" \
    test "$_s4b_warn_count" -eq 1

# --- (b): a WARN is NOT a violation ---
assert "4b: a WARNing scan still returns 0 (WARN is advisory, never gating)" \
    test "$_s4b_rc" -eq 0
assert "4b: the WARNing crate still emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate$' "$_s4b_out"
assert "4b: a WARN emits no FAIL line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s4b_out"

# --- (f): SUMMARY gains an APPENDED warnings=<n> field ---
_s4b_summary_count="$(grep -cE '^HARNESS_KLOC_CAP SUMMARY crates=1 violations=0 warnings=1$' "$_s4b_out" || true)"
assert "4b: SUMMARY appends warnings= after violations= (crates=1 violations=0 warnings=1)" \
    test "$_s4b_summary_count" -eq 1

# --- (c): the WARN boundary is STRICTLY GREATER, not >= ---
_s4b_at_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4b_at_dir")
awk 'BEGIN { for (i = 0; i < 18000; i++) print "// x" }' > "$_s4b_at_dir/harness_at.rs"
_s4b_at_out="$(mktemp)"; _TMPDIRS+=("$_s4b_at_out")
_s4b_at_rc=0
harness_layout_violations synthcrate "$_s4b_at_dir" 20000 \
    > "$_s4b_at_out" 2>/dev/null || _s4b_at_rc=$?
assert "4b: a unit EXACTLY at the warn line (18000 = 90% of 20000) emits no WARN (-gt, not -ge)" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP WARN" "$1"' _ "$_s4b_at_out"
assert "4b: the at-boundary unit still passes cleanly (rc 0)" \
    test "$_s4b_at_rc" -eq 0

_s4b_over_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4b_over_dir")
awk 'BEGIN { for (i = 0; i < 18001; i++) print "// x" }' > "$_s4b_over_dir/harness_over.rs"
_s4b_over_out="$(mktemp)"; _TMPDIRS+=("$_s4b_over_out")
harness_layout_violations synthcrate "$_s4b_over_dir" 20000 \
    > "$_s4b_over_out" 2>/dev/null || true
assert "4b: one line ABOVE the warn line (18001) does WARN (the boundary is exercised from both sides)" \
    grep -Eq '^HARNESS_KLOC_CAP WARN crate=synthcrate file=.*harness_over\.rs reason=approaching-cap lines=18001 cap=20000 warn_at=18000 ' "$_s4b_over_out"

# --- (d): FAIL takes precedence — no double-report for the same file ---
_s4b_fail_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4b_fail_dir")
awk 'BEGIN { for (i = 0; i < 20001; i++) print "// x" }' > "$_s4b_fail_dir/harness_overcap.rs"
_s4b_fail_out="$(mktemp)"; _TMPDIRS+=("$_s4b_fail_out")
_s4b_fail_rc=0
harness_layout_violations synthcrate "$_s4b_fail_dir" 20000 \
    > "$_s4b_fail_out" 2>/dev/null || _s4b_fail_rc=$?
assert "4b: an over-cap unit still FAILs with reason=exceeds-cap" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_overcap\.rs reason=exceeds-cap lines=20001 cap=20000' "$_s4b_fail_out"
assert "4b: an over-cap unit emits NO WARN line (FAIL wins outright, no double-report)" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP WARN" "$1"' _ "$_s4b_fail_out"
assert "4b: an over-cap unit still returns 1" \
    test "$_s4b_fail_rc" -eq 1

# --- (e): the warn line is DERIVED FROM THE CAP PASSED IN, not hardcoded ---
# Re-drive the SAME 19000-line fixture at cap=10000: it must now FAIL (19000 >
# 10000), while a 9500-line unit WARNs at warn_at=9000. A hardcoded 18000 would
# leave the 9500-line unit silent and the WARN tier untestable at any other cap.
_s4b_cap10_dir="$(mktemp -d)"; _TMPDIRS+=("$_s4b_cap10_dir")
cp "$_s4b_dir/harness_warn.rs" "$_s4b_cap10_dir/harness_warn.rs"
awk 'BEGIN { for (i = 0; i < 9500; i++) print "// x" }' > "$_s4b_cap10_dir/harness_small.rs"
_s4b_cap10_out="$(mktemp)"; _TMPDIRS+=("$_s4b_cap10_out")
harness_layout_violations synthcrate "$_s4b_cap10_dir" 10000 \
    > "$_s4b_cap10_out" 2>/dev/null || true
assert "4b: at cap=10000 the 19000-line unit FAILs (exceeds-cap), not WARNs" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_warn\.rs reason=exceeds-cap lines=19000 cap=10000' "$_s4b_cap10_out"
assert "4b: at cap=10000 the 9500-line unit WARNs with warn_at=9000 (threshold derived from the PASSED cap)" \
    grep -Eq '^HARNESS_KLOC_CAP WARN crate=synthcrate file=.*harness_small\.rs reason=approaching-cap lines=9500 cap=10000 warn_at=9000 pct=95 ' "$_s4b_cap10_out"
assert "4b: at cap=10000 the 19000-line unit emits no WARN line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP WARN .*harness_warn\.rs" "$1"' _ "$_s4b_cap10_out"

# --- (g): the advisory printer surfaces WARN lines and only WARN lines ---
# harness_advisory_warn_lines is what Section 5 prints the live WARN tier with
# on every run. It is driven over the transcripts cases (a), (c) and (d)
# already captured, and matched with case (a)'s own anchored regex, so the
# printer's pin cannot drift from the emitter's grammar. Every call captures
# its status with `|| rc=$?`: the printer must return 0 even when the
# transcript holds no WARN line, and `set -e` must not hide a non-zero one.
_s4b_g_rc=0
_s4b_g_warns="$(harness_advisory_warn_lines "$(cat "$_s4b_out")")" || _s4b_g_rc=$?
_s4b_g_total="$(printf '%s' "$_s4b_g_warns" | grep -c '' || true)"
_s4b_g_match="$(printf '%s' "$_s4b_g_warns" | grep -cE "$_s4b_warn_re" || true)"
assert "4b: the advisory printer prints exactly one line for the WARNing transcript" \
    test "$_s4b_g_total" -eq 1
assert "4b: the advisory printer's one line is case (a)'s fully-anchored WARN line, verbatim" \
    test "$_s4b_g_match" -eq 1
assert "4b: the advisory printer passes no PASS, SUMMARY or FAIL line through" \
    bash -c '! printf "%s\n" "$1" | grep -qE "^HARNESS_KLOC_CAP (PASS|SUMMARY|FAIL) "' _ "$_s4b_g_warns"
assert "4b: the advisory printer returns 0 on the WARNing transcript" \
    test "$_s4b_g_rc" -eq 0

_s4b_g_at_rc=0
_s4b_g_at_warns="$(harness_advisory_warn_lines "$(cat "$_s4b_at_out")")" || _s4b_g_at_rc=$?
assert "4b: the advisory printer prints nothing for the at-boundary (no-WARN) transcript" \
    test -z "$_s4b_g_at_warns"
assert "4b: the advisory printer returns 0 on a transcript with no WARN line (never a gate)" \
    test "$_s4b_g_at_rc" -eq 0

_s4b_g_fail_rc=0
_s4b_g_fail_warns="$(harness_advisory_warn_lines "$(cat "$_s4b_fail_out")")" || _s4b_g_fail_rc=$?
assert "4b: the advisory printer prints nothing for a FAIL-only transcript" \
    test -z "$_s4b_g_fail_warns"
assert "4b: the advisory printer returns 0 on a FAIL-only transcript" \
    test "$_s4b_g_fail_rc" -eq 0

# ===========================================================================
# Section 5: LIVE scan — the guard is GREEN on the real tree (the headline
# user-observable signal).
# ===========================================================================
echo ""
echo "--- Section 5: live scan of the real 5 consolidatable crates ---"

# Wire the live scan over the 5 consolidatable crates' real tests dirs. A
# missing crate dir surfaces as an explicit missing-tests-dir FAIL from the
# detector (graceful degradation, never a silent pass).
_live_args=()
for _c in "${CONSOLIDATABLE_CRATES[@]}"; do
    _live_args+=("$_c:$REPO_ROOT/crates/$_c/tests")
done
_live_rc=0
_live_out="$(run_harness_layout_scan "$CAP_LINES" "${_live_args[@]}")" || _live_rc=$?

_live_summary="$(printf '%s\n' "$_live_out" | grep -E '^HARNESS_KLOC_CAP SUMMARY ' || true)"
_live_warns="$(harness_advisory_warn_lines "$_live_out")"

# On a non-clean live scan, print the captured structured HARNESS_KLOC_CAP
# lines verbatim to stdout BEFORE the asserts below, so the archived
# merge-verify log carries the exact offending crate=/file=/reason= lines —
# not just the assert PASS/FAIL verdicts. Without this, `assert` only dumps
# the stdout/stderr of the `test ...` checker it invokes (which is always
# empty), so a failing live scan's own offender lines never reached the
# archived log (the 2026-07-20 incident: 4 live violations, zero offender
# lines captured, four investigations blocked). Gated on failure so a clean
# run prints only the advisory WARN lines (the `elif` arm), not the transcript.
if [ "$_live_rc" -ne 0 ] || ! printf '%s\n' "$_live_summary" \
        | grep -qE '^HARNESS_KLOC_CAP SUMMARY crates=5 violations=0 warnings=[0-9]+$'; then
    echo "  ---- Section 5: live scan output (captured, printed on failure) ----"
    printf '%s\n' "$_live_out"
    echo "  ---- Section 5: end live scan output ----"
elif [ -n "$_live_warns" ]; then
    # A green run still prints the advisory WARN tier, so the squeeze shows in
    # routine gate output. The failure dump above already carries these lines.
    echo "  ---- Section 5: ADVISORY approaching-cap units (never gating; rule (a)'s remedy is a split) ----"
    printf '%s\n' "$_live_warns"
    echo "  ---- Section 5: end advisory approaching-cap units ----"
fi

assert "5: live scan is green on the current tree (rc 0, zero violations)" \
    test "$_live_rc" -eq 0
# The violations count is pinned to EXACTLY 0; the warnings count is
# deliberately NOT pinned to a number here. WARN is advisory (it never changes
# the exit code or `violations=`), and an equality on the count would turn this
# gate RED the moment an unrelated live unit innocently SHRANK below the WARN
# line — punishing progress. WHICH units warn is advisory and printed above,
# never gated.
assert "5: live SUMMARY line reads crates=5 violations=0 (warn count advisory)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "^HARNESS_KLOC_CAP SUMMARY crates=5 violations=0 warnings=[0-9]+$"' _ "$_live_summary"

# ===========================================================================
# Section 5b: live non-vacuity — the live measure actually reads module dirs,
# not just the harness_<subsystem>.rs root file.
# ===========================================================================
echo ""
echo "--- Section 5b: live non-vacuity (measure actually reads module dirs) ---"

# A non-vacuity witness that the shared measure `harness_layout_unit_lines`
# reads the module dir and charges its members to it: some live unit must
# report module_lines over MODULE_WITNESS_MODULE_ABOVE. The gate is on
# module_lines, not the whole-unit total: a root-only measure reports 0 there,
# and so does a walk with a wrong module dir, which re-charges every member as
# external and leaves the total unchanged. The live module_lines, largest last:
#   bash -c 'source tests/infra/harness-layout-lib.sh
#            for d in crates/*/tests; do harness_layout_roots "$d"; done \
#              | while read -r f; do harness_layout_unit_lines "$f"; done' \
#     | awk '{print $3}' | sort -n | tail -2
#
# ONE scan (`_s5bc_scan`, in the function block) feeds both this section and
# Section 5c, stopping as soon as both witnesses are in hand. The ASSERTS stay
# separate: a module-dir-walk regression and an external-walk regression are
# different causes, and each must report as its own failure — the same
# one-cause-one-failure rule the NOTE below states.
_s5bc_scan "$REPO_ROOT" "${CONSOLIDATABLE_CRATES[@]}"
echo "  5b module witness: ${_S5BC_MODULE_WITNESS#"$REPO_ROOT"/}"
assert "5b: at least one live harness has module_lines>10000 (module dir is actually read and charged as module)" \
    test -n "$_S5BC_MODULE_WITNESS"

# NOTE: deliberately no second assert re-checking $_live_summary here — it
# would be byte-identical to Section 5's "live SUMMARY line reads exactly
# crates=5 violations=0" assert (same variable, same expected string, no
# re-scan in between), so a real regression would report two failures for
# one cause. The non-vacuity check above is what this section actually
# contributes.
#
# HEADROOM (measured, task #5620). Attributing the escaping tests/common/
# includes (Section 1e) put harness_topology_selector at 21470 = 97 root +
# 19245 module + 2128 external (`#[path = "common/differential.rs"]`), 7.4%
# OVER CAP_LINES=20000. Per rule (a)'s own remedy that was resolved by
# SPLITTING `selective_demand` out into harness_selective_demand — NOT by
# raising the cap, which would have contradicted the ratified 10-20 kLOC band
# of PRD §3 W1/§7 and loosened the C2 ratchet to fit its first offender.
#
# RE-MEASURED, task #6121 (32 live harness units across the 5 consolidatable
# crates). harness_fea_solver_e2e had climbed back to 19429 = 107 root + 18931
# module (43 files) + 391 external, 97.1% of the cap — under it, so the
# pass/fail cap said nothing, which is precisely the blind spot the advisory
# WARN tier now covers. Same remedy applied, again a split rather than a cap
# raise: the `stress_*` group left for harness_stress_scenarios (task #6121),
# leaving 16118 = 104 root + 15623 module (36 files) + 391 external (80.6%) and
# a new 3378-line unit (70 root + 3308 module + 0 external, 16.9%).
#
# Every figure in this paragraph is a LIVE `harness_layout_unit_lines` reading:
# the pre-split one taken at this branch's base (bf5b91d9de), the rest at the
# amendment commit. They run ~160 lines above the projections task #6121's plan
# quoted (19265 / 15951) because that plan measured an earlier base and main
# has since added a 43rd module file to the dir — the split's ~3.3 kLOC delta is
# unaffected, only the absolute totals moved.
#
# The tightest live unit is whatever `harness_layout_unit_lines` reports the
# largest `total` for: re-measure rather than reading one off this comment,
# whose figures above are dated readings, not current state. A unit above
# WARN_PCT prints an advisory WARN (Section 5); the remedy for a unit
# approaching the cap is always rule (a)'s SPLIT.

# ===========================================================================
# Section 5c: live non-vacuity of the EXTERNAL attribution — the out-of-module-
# dir walk is provably wired on the real tree, not silently degraded to a no-op.
#
# Section 1e pins the walk against hermetic fixtures, and Section 5 asserts the
# live scan is green. But a regression that made the walk return 0/0 on real
# paths would leave BOTH of those green while quietly reopening the bypass this
# task closed (move code into tests/common/, `#[path]`-include it, cap evaded).
# The live tree genuinely has such includes — every consolidated harness that
# reaches the shared `tests/common/` helpers — so at least one live unit must
# report external_files > 0.
#
# The witness comes from `_s5bc_scan` under Section 5b — one live scan collects
# both non-vacuity facts. This assert reads its own witness, so an external-walk
# regression still fails HERE and alone.
# ===========================================================================
echo ""
echo "--- Section 5c: live non-vacuity of the external attribution ---"

echo "  5c external witness: ${_S5BC_EXTERNAL_WITNESS#"$REPO_ROOT"/}"
assert "5c: at least one live harness attributes an out-of-module-dir include (external_files>0 — the walk is wired on the real tree)" \
    test -n "$_S5BC_EXTERNAL_WITNESS"

# ===========================================================================
# Section 7: PRD §6 BT-2 — no repo-resident selector names a PRE-consolidation
# compile-unit id. Replaces BT-2's former hand-verified prose claim with a
# mechanical check over the real selector surfaces.
# ===========================================================================
echo ""
echo "--- Section 7: BT-2 no repo-resident selector names a consolidated stem ---"

# --- must-fire: a synthetic root whose scanned file selects a stem that now
#     lives under a harness_<subsystem>/ module dir. ---
_s7_bad_root="$(mktemp -d)"; _TMPDIRS+=("$_s7_bad_root")
mkdir -p "$_s7_bad_root/crates/synthcrate/tests/harness_synth" "$_s7_bad_root/cfg"
printf '#[test]\nfn t() {}\n' > "$_s7_bad_root/crates/synthcrate/tests/harness_synth/synthstem.rs"
printf "filter = 'package(synthcrate) & binary(synthstem)'\n" > "$_s7_bad_root/cfg/nextest.toml"
printf 'cargo test -p synthcrate --test synthstem\n'          > "$_s7_bad_root/cfg/run.sh"

_s7_bad_out="$(mktemp)"; _TMPDIRS+=("$_s7_bad_out")
_s7_bad_rc=0
harness_stale_selector_violations "$_s7_bad_root" "$_s7_bad_root/cfg" \
    > "$_s7_bad_out" 2>/dev/null || _s7_bad_rc=$?

assert "7: a binary()/--test selector naming a consolidated stem fires (returns 1)" \
    test "$_s7_bad_rc" -eq 1
assert "7: stale binary() selector emitted as a structured FAIL line (stale-selector)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=- file=.*nextest\.toml reason=stale-selector stem=synthstem$' "$_s7_bad_out"
assert "7: stale --test target selector is caught too (both decidable atom shapes)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=- file=.*run\.sh reason=stale-selector stem=synthstem$' "$_s7_bad_out"

# --- must-not-fire: a selector naming a stem that is still a genuine top-level
#     standalone binary (an override, I1) must NEVER be flagged. ---
_s7_ok_root="$(mktemp -d)"; _TMPDIRS+=("$_s7_ok_root")
mkdir -p "$_s7_ok_root/crates/synthcrate/tests/harness_synth" "$_s7_ok_root/cfg"
printf '#[test]\nfn t() {}\n' > "$_s7_ok_root/crates/synthcrate/tests/harness_synth/synthstem.rs"
printf '#[test]\nfn t() {}\n' > "$_s7_ok_root/crates/synthcrate/tests/synthoverride.rs"
printf "filter = 'package(synthcrate) & binary(synthoverride)'\n" > "$_s7_ok_root/cfg/nextest.toml"

_s7_ok_out="$(mktemp)"; _TMPDIRS+=("$_s7_ok_out")
_s7_ok_rc=0
harness_stale_selector_violations "$_s7_ok_root" "$_s7_ok_root/cfg" \
    > "$_s7_ok_out" 2>/dev/null || _s7_ok_rc=$?

assert "7: a selector naming a still-standalone override binary does NOT fire (returns 0, I1 precision)" \
    test "$_s7_ok_rc" -eq 0
assert "7: clean selector scan emits a structured PASS line carrying the stem count" \
    grep -Eq '^HARNESS_KLOC_CAP PASS scan=selectors stems=1$' "$_s7_ok_out"

# --- must-not-fire: a main.rs root is the unit's root, never a former
#     standalone id, so `main` is not a stem and `--test main` is not stale. ---
_s7_main_root="$(mktemp -d)"; _TMPDIRS+=("$_s7_main_root")
mkdir -p "$_s7_main_root/crates/synthcrate/tests/harness_synth" "$_s7_main_root/cfg"
printf 'mod synthstem;\n' > "$_s7_main_root/crates/synthcrate/tests/harness_synth/main.rs"
printf '#[test]\nfn t() {}\n' > "$_s7_main_root/crates/synthcrate/tests/harness_synth/synthstem.rs"
printf 'cargo test -p synthcrate --test main\n' > "$_s7_main_root/cfg/run.sh"

_s7_main_out="$(mktemp)"; _TMPDIRS+=("$_s7_main_out")
_s7_main_rc=0
harness_stale_selector_violations "$_s7_main_root" "$_s7_main_root/cfg" \
    > "$_s7_main_out" 2>/dev/null || _s7_main_rc=$?

assert "7: a selector naming \`main\` does NOT fire on a main.rs root (returns 0)" \
    test "$_s7_main_rc" -eq 0
assert "7: a main.rs root contributes no stem (stems=1: synthstem only)" \
    grep -Eq '^HARNESS_KLOC_CAP PASS scan=selectors stems=1$' "$_s7_main_out"

# --- LIVE scan over the real selector surfaces. ---
_s7_live_out="$(mktemp)"; _TMPDIRS+=("$_s7_live_out")
_s7_live_rc=0
harness_stale_selector_violations "$REPO_ROOT" \
    "$REPO_ROOT/.config/nextest.toml" "$REPO_ROOT/scripts" "$REPO_ROOT/tests/infra" \
    > "$_s7_live_out" 2>/dev/null || _s7_live_rc=$?

if [ "$_s7_live_rc" -ne 0 ]; then
    echo "  ---- Section 7: live selector scan output (printed on failure) ----"
    cat "$_s7_live_out"
    echo "  ---- Section 7: end live scan output ----"
fi

assert "7: no live repo-resident selector names a pre-consolidation id (BT-2, rc 0)" \
    test "$_s7_live_rc" -eq 0

# Non-vacuity: the stem set must be genuinely populated, or the scan above
# would pass by having nothing to compare against. Counted INDEPENDENTLY off
# the tree rather than parsed out of the detector's own PASS line — a detector
# regression must surface as ONE failure here, not two (the Section 5b rule).
# Derivation: find crates/*/tests/harness_*/ -name '*.rs' ! -name main.rs | wc -l
_s7_live_stems="$(_s7_stem_count "$REPO_ROOT")"
assert "7: live consolidated-stem set is non-empty (>= 300 stems, non-vacuity)" \
    test "$_s7_live_stems" -ge "$FLOOR_STEMS"

# ===========================================================================
# Section 10: rule (d) — undeclared member (a file physically present under a
# harness root's own module dir with NO reachable `mod` declaration anywhere
# in the root's transitive mod-graph). rustc never compiles such a file, so
# its `#[test]` fns vanish with no compile error, no link error, and no
# test-count signal. This walks file -> declaration.
# ===========================================================================
echo ""
echo "--- Section 10: rule (d) — undeclared member (file present, never declared) ---"

# --- must-fire: a module-dir file with no reachable `mod` declaration ---
_s10_bad_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_bad_dir")
mkdir -p "$_s10_bad_dir/harness_synth"
{
    printf '#[path = "harness_synth/declared.rs"]\n'
    printf 'mod declared;\n'
} > "$_s10_bad_dir/harness_synth.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bad_dir/harness_synth/declared.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bad_dir/harness_synth/orphan.rs"

_s10_bad_out="$(mktemp)"; _TMPDIRS+=("$_s10_bad_out")
_s10_bad_rc=0
harness_undeclared_member_violations synthcrate "$_s10_bad_dir" \
    > "$_s10_bad_out" 2>/dev/null || _s10_bad_rc=$?

assert "10: a module-dir file with no reachable \`mod\` declaration fires (returns 1)" \
    test "$_s10_bad_rc" -eq 1
assert "10: violation emitted as a structured FAIL line (undeclared-member, member named)" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_synth\.rs reason=undeclared-member member=harness_synth/orphan\.rs$' "$_s10_bad_out"
assert "10: the DECLARED member is not named in any FAIL line (precision)" \
    bash -c '! grep -q "member=harness_synth/declared.rs" "$1"' _ "$_s10_bad_out"

# --- must-not-fire: a member declared TRANSITIVELY, from a nested mod.rs
# inside the module dir rather than from the root itself. This is the case
# that rules out a root-only, single-hop declared-members walk: it must not
# contradict harness_layout_unit_lines, which explicitly counts members "at
# ANY depth" (its own Section 1c fixture already builds
# harness_nested/deep/b.rs). rustc resolves a bare `mod` declared in a
# `mod.rs` against THAT FILE'S OWN directory, so `sub/mod.rs`'s `mod deep;`
# reaches `sub/deep.rs` without the root ever naming it directly. ---
_s10_nested_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_nested_dir")
mkdir -p "$_s10_nested_dir/harness_synth/sub"
{
    printf '#[path = "harness_synth/sub/mod.rs"]\n'
    printf 'mod sub;\n'
} > "$_s10_nested_dir/harness_synth.rs"
printf 'mod deep;\n' > "$_s10_nested_dir/harness_synth/sub/mod.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_nested_dir/harness_synth/sub/deep.rs"

_s10_nested_out="$(mktemp)"; _TMPDIRS+=("$_s10_nested_out")
_s10_nested_rc=0
harness_undeclared_member_violations synthcrate "$_s10_nested_dir" \
    > "$_s10_nested_out" 2>/dev/null || _s10_nested_rc=$?

assert "10: a member declared transitively via a nested mod.rs is NOT flagged (rc 0)" \
    test "$_s10_nested_rc" -eq 0
# roots=1 members=2 pins the count exactly:
# 1 root (harness_synth.rs) and 2 module-dir files compared (sub/mod.rs,
# sub/deep.rs) — proving the walk actually descended into sub/ rather than
# vacuously reporting members=0.
assert "10: transitive-member scan emits a structured PASS line (crate=synthcrate roots=1 members=2)" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate scan=undeclared-members roots=1 members=2$' "$_s10_nested_out"
assert "10: transitive-member scan emits NO FAIL line at all" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s10_nested_out"

# --- must-not-fire: NORMALIZATION — non-canonical but valid #[path] values (a
# leading "./" and a "../"-round-trip) must resolve to the same member as
# their canonical form, or a raw-vs-normalized comparison would false-fire. ---
_s10_norm_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_norm_dir")
mkdir -p "$_s10_norm_dir/harness_synth"
{
    printf '#[path = "./harness_synth/a.rs"]\n'
    printf 'mod a;\n'
    printf '#[path = "harness_synth/../harness_synth/b.rs"]\n'
    printf 'mod b;\n'
} > "$_s10_norm_dir/harness_synth.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_norm_dir/harness_synth/a.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_norm_dir/harness_synth/b.rs"

_s10_norm_out="$(mktemp)"; _TMPDIRS+=("$_s10_norm_out")
_s10_norm_rc=0
harness_undeclared_member_violations synthcrate "$_s10_norm_dir" \
    > "$_s10_norm_out" 2>/dev/null || _s10_norm_rc=$?

assert "10: non-canonical #[path] forms (./ and ../-round-trip) are NOT flagged (rc 0)" \
    test "$_s10_norm_rc" -eq 0
assert "10: normalization scan emits NO FAIL line at all" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s10_norm_out"

# --- must-not-fire: MODDIR BOUNDARY + the old-shape #[cfg] ordering. A
# #[cfg]-gated member (#[cfg] -> #[path] -> mod in an old-shape root) is
# DECLARED regardless of cfg state, and a bare `mod common;`
# resolving to a retained tests/ sibling is not a member at all — it resolves
# OUTSIDE the module dir. ---
_s10_bound_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_bound_dir")
mkdir -p "$_s10_bound_dir/harness_synth" "$_s10_bound_dir/common"
{
    printf '#[cfg(target_os = "linux")]\n'
    printf '#[path = "harness_synth/gated.rs"]\n'
    printf 'mod gated;\n'
    printf 'mod common;\n'
} > "$_s10_bound_dir/harness_synth.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bound_dir/harness_synth/gated.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bound_dir/common/mod.rs"

_s10_bound_out="$(mktemp)"; _TMPDIRS+=("$_s10_bound_out")
_s10_bound_rc=0
harness_undeclared_member_violations synthcrate "$_s10_bound_dir" \
    > "$_s10_bound_out" 2>/dev/null || _s10_bound_rc=$?

assert "10: a #[cfg]-gated member (#[cfg] then #[path] then mod) is NOT flagged (rc 0)" \
    test "$_s10_bound_rc" -eq 0
assert "10: moddir-boundary scan emits NO FAIL line at all" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s10_bound_out"

# --- must-not-fire: SHAPE GUARDS. A single-file harness (no module dir) has
# nothing to scan; and the Section 1c ORPHAN case (a module dir with no
# sibling root) is re-driven through rule (d) to confirm it preserves that
# pin rather than newly firing on it. ---
_s10_single_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_single_dir")
printf '#[test]\nfn t() {}\n' > "$_s10_single_dir/harness_synth.rs"

_s10_single_out="$(mktemp)"; _TMPDIRS+=("$_s10_single_out")
_s10_single_rc=0
harness_undeclared_member_violations synthcrate "$_s10_single_dir" \
    > "$_s10_single_out" 2>/dev/null || _s10_single_rc=$?

assert "10: a single-file harness (no module dir) is NOT flagged (rc 0)" \
    test "$_s10_single_rc" -eq 0
# roots=1 members=0 pins that the single root is still counted even though
# it contributes nothing to members= (no module dir to compare at all).
assert "10: single-file-harness scan emits a structured PASS line (crate=synthcrate roots=1 members=0)" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate scan=undeclared-members roots=1 members=0$' "$_s10_single_out"

_s10_orphan_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_orphan_dir")
mkdir -p "$_s10_orphan_dir/harness_orphan"
awk 'BEGIN { for (i = 0; i < 3; i++) print "// x" }' > "$_s10_orphan_dir/harness_orphan/x.rs"

_s10_orphan_out="$(mktemp)"; _TMPDIRS+=("$_s10_orphan_out")
_s10_orphan_rc=0
harness_undeclared_member_violations synthcrate "$_s10_orphan_dir" \
    > "$_s10_orphan_out" 2>/dev/null || _s10_orphan_rc=$?

assert "10: an orphan module dir with no sibling root is NOT flagged, same pin as 1c (rc 0)" \
    test "$_s10_orphan_rc" -eq 0
assert "10: orphan-dir scan emits NO FAIL line at all" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s10_orphan_out"

# --- must-FIRE: SILENT-BIND RESIDUE. An old-shape root writes bare `mod x;`,
# and BOTH a retained tests/ sibling ($dir/x.rs) AND a module-dir file of the
# same stem ($dir/harness_synth/x.rs) exist. rustc's crate-root-relative
# resolution binds the SIBLING, which leaves the module-dir file silently
# dead — the concrete witness for why rule (d) exists at all. ---
_s10_bind_dir="$(mktemp -d)"; _TMPDIRS+=("$_s10_bind_dir")
mkdir -p "$_s10_bind_dir/harness_synth"
printf 'mod x;\n' > "$_s10_bind_dir/harness_synth.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bind_dir/x.rs"
printf '#[test]\nfn t() {}\n' > "$_s10_bind_dir/harness_synth/x.rs"

_s10_bind_out="$(mktemp)"; _TMPDIRS+=("$_s10_bind_out")
_s10_bind_rc=0
harness_undeclared_member_violations synthcrate "$_s10_bind_dir" \
    > "$_s10_bind_out" 2>/dev/null || _s10_bind_rc=$?

assert "10: the silent-bind residue module-dir file DOES fire (returns 1)" \
    test "$_s10_bind_rc" -eq 1
assert "10: silent-bind residue reported as undeclared-member member=harness_synth/x.rs" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_synth\.rs reason=undeclared-member member=harness_synth/x\.rs$' "$_s10_bind_out"

# --- LIVE scan: one _s10_scan traversal of `crates/*/tests`, owning its
# $_s10_live_* state. The live roots and members are printed below as
# `live non-vacuity counts:`. A rule (d) that visited every root but
# silently compared zero member files (a broken find glob, a moddir guard that
# always `continue`s, a declared-set that accidentally contains everything)
# would pass an rc-0 +
# roots-floor assert VACUOUSLY — the exact silent-failure mode this whole
# task exists to close, one level up. The member-count floor below guards
# the guard. ---

_s10_live_out="$(mktemp)"; _TMPDIRS+=("$_s10_live_out")
_s10_scan "$REPO_ROOT" "$_s10_live_out"
_s10_live_rc="$_S10_RC"
_s10_live_roots="$_S10_ROOTS"

# Offender lines to the archived log on failure (the Section 5 idiom).
if [ "$_s10_live_rc" -ne 0 ]; then
    echo "  ---- Section 10: live undeclared-member scan output (printed on failure) ----"
    cat "$_s10_live_out"
    echo "  ---- Section 10: end live scan output ----"
fi

assert "10: live tree — every harness root declares every module-dir member (rc 0)" \
    test "$_s10_live_rc" -eq 0
# Non-vacuity (roots).
assert "10: live scan actually visited harness roots (>= 13 found, non-vacuity)" \
    test "$_s10_live_roots" -ge "$FLOOR_ROOTS"

# Non-vacuity (members): roots alone are not enough — see the block comment
# above. harness_undeclared_member_violations emits one aggregate `PASS
# crate=<c> scan=undeclared-members roots=<n> members=<n>` line PER CALL
# (i.e. per crate, carrying crate= — task #7042 amendment, so an operator
# reading the archived merge-verify log can tell which crate contributed
# which counts), so the live scan above accumulates
# one such line per clean crate into $_s10_live_out. Summing their
# `members=` fields across every crate (`_s10_members_sum`) is the whole-tree
# member count this rule actually ratchets — a floor, not a pin. Derivation:
# find crates/*/tests/harness_*/ -name '*.rs' ! -name main.rs | wc -l
assert "10: live scan emits the new aggregate PASS grammar (crate=C scan=undeclared-members roots=N members=N)" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=[A-Za-z0-9_-]+ scan=undeclared-members roots=[0-9]+ members=[0-9]+$' "$_s10_live_out"

_s10_live_members="$(_s10_members_sum "$_s10_live_out")"
assert "10: live scan actually compared >= 300 module-dir member files across all crates (non-vacuity floor)" \
    test "$_s10_live_members" -ge "$FLOOR_MEMBERS"

# One informational line (not an assert) with every live floor's count, so the
# archived log carries the figures the floors above are measured against.
echo "  live non-vacuity counts: roots=$_s10_live_roots members=$_s10_live_members" \
    "stems=$_s7_live_stems module_witness=${_S5BC_MODULE_WITNESS#"$REPO_ROOT"/}" \
    "external_witness=${_S5BC_EXTERNAL_WITNESS#"$REPO_ROOT"/}"

# ===========================================================================
# Section 11: BT2 — both root shapes. Until β₁–β₅ (#9397–#9401) move every
# unit to tests/harness_<x>/main.rs, the guard accepts the old
# tests/harness_<x>.rs root and the new main.rs root side by side. Tree A
# holds one of each; tree B (11c) holds only main.rs roots, the state after β₅.
# ===========================================================================
echo ""
echo "--- Section 11a: BT2 tree A — the lib measures both root shapes ---"

# _s11_lines <n> — print <n> filler lines (the awk idiom above, never `yes | head`).
_s11_lines() {
    awk -v n="$1" 'BEGIN { for (i = 0; i < n; i++) print "// x" }'
}

_s11a_dir="$(mktemp -d)"; _TMPDIRS+=("$_s11a_dir")
mkdir -p "$_s11a_dir/harness_a" "$_s11a_dir/harness_b/nested" "$_s11a_dir/common"
printf '#[path = "harness_a/x.rs"]\nmod x;\n' > "$_s11a_dir/harness_a.rs"
_s11_lines 5 > "$_s11a_dir/harness_a/x.rs"
printf 'mod y;\nmod nested;\n#[path = "../common/mod.rs"]\nmod common;\n' > "$_s11a_dir/harness_b/main.rs"
_s11_lines 7 > "$_s11a_dir/harness_b/y.rs"
printf 'mod deep;\n' > "$_s11a_dir/harness_b/nested/mod.rs"
_s11_lines 11 > "$_s11a_dir/harness_b/nested/deep.rs"
_s11_lines 13 > "$_s11a_dir/common/mod.rs"

_s11a_tuple_a="$(harness_layout_unit_lines "$_s11a_dir/harness_a.rs" || true)"
_s11a_tuple_b="$(harness_layout_unit_lines "$_s11a_dir/harness_b/main.rs" || true)"
assert "11a: an old-shape root measures root + module dir (total=7 root=2 module=5 files=1, no external)" \
    test "$_s11a_tuple_a" = "7 2 5 1 0 0"
assert "11a: a main.rs root measures its own dir as the module dir, main.rs as the root only, ../common as external (36 4 19 3 13 1)" \
    test "$_s11a_tuple_b" = "36 4 19 3 13 1"

_s11a_members="$(harness_layout_declared_members "$_s11a_dir/harness_b/main.rs" | sort || true)"
_s11a_expected_members="$(
    for _p in harness_b/y.rs harness_b/nested/mod.rs harness_b/nested/deep.rs; do
        _harness_layout_norm_path "$_s11a_dir/$_p"
        printf '%s\n' "$_HL_NORM_OUT"
    done | sort
)"
assert "11a: a main.rs root declares exactly its three in-dir members (main.rs and ../common excluded)" \
    test "$_s11a_members" = "$_s11a_expected_members"

# MOVE INVARIANCE: the same unit in both shapes measures the same tuple, since
# a one-line `#[path = "…"] mod p;` and a bare `mod p;` are both one root line.
_s11a_old_dir="$(mktemp -d)"; _TMPDIRS+=("$_s11a_old_dir")
_s11a_new_dir="$(mktemp -d)"; _TMPDIRS+=("$_s11a_new_dir")
mkdir -p "$_s11a_old_dir/harness_m" "$_s11a_new_dir/harness_m"
printf '#[path = "harness_m/p.rs"] mod p;\n' > "$_s11a_old_dir/harness_m.rs"
_s11_lines 9 > "$_s11a_old_dir/harness_m/p.rs"
printf 'mod p;\n' > "$_s11a_new_dir/harness_m/main.rs"
_s11_lines 9 > "$_s11a_new_dir/harness_m/p.rs"

_s11a_tuple_mold="$(harness_layout_unit_lines "$_s11a_old_dir/harness_m.rs" || true)"
_s11a_tuple_mnew="$(harness_layout_unit_lines "$_s11a_new_dir/harness_m/main.rs" || true)"
assert "11a: move invariance — the old-shape unit measures 10 1 9 1 0 0" \
    test "$_s11a_tuple_mold" = "10 1 9 1 0 0"
assert "11a: move invariance — the same unit moved to main.rs measures the identical tuple" \
    test "$_s11a_tuple_mnew" = "10 1 9 1 0 0"

_s11a_total_coherent() {
    local tuple total root mod files ext extfiles
    for tuple in "$_s11a_tuple_a" "$_s11a_tuple_b" "$_s11a_tuple_mold" "$_s11a_tuple_mnew"; do
        read -r total root mod files ext extfiles <<<"$tuple"
        [ "$total" -eq $((root + mod + ext)) ] || return 1
    done
    return 0
}
assert "11a: total == root_lines + module_lines + external_lines for every tree-A tuple" \
    _s11a_total_coherent

echo ""
echo "--- Section 11b: BT2 tree A — every detector visits both root shapes ---"

# _s11b_copy_tree_a — print a fresh mktemp dir holding a copy of tree A, so a
# must-fire mutation never touches the shared fixture.
_s11b_copy_tree_a() {
    local d
    d="$(mktemp -d)"
    cp -R "$_s11a_dir/." "$d/"
    printf '%s\n' "$d"
}

# --- rules (a)/(b): a main.rs root is neither over the cap nor a standalone ---
_s11b_ab_out="$(mktemp)"; _TMPDIRS+=("$_s11b_ab_out")
_s11b_ab_rc=0
harness_layout_violations synthcrate "$_s11a_dir" 20000 \
    > "$_s11b_ab_out" 2>/dev/null || _s11b_ab_rc=$?
assert "11b: tree A passes rules (a)/(b) (rc 0)" \
    test "$_s11b_ab_rc" -eq 0
assert "11b: tree A emits a structured PASS line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate$' "$_s11b_ab_out"
assert "11b: tree A emits no FAIL line" \
    bash -c '! grep -qE "^HARNESS_KLOC_CAP FAIL" "$1"' _ "$_s11b_ab_out"

# --- rule (a) must-fire: the cap measures a main.rs unit ---
_s11b_big_dir="$(mktemp -d)"; _TMPDIRS+=("$_s11b_big_dir")
mkdir -p "$_s11b_big_dir/harness_big"
printf 'mod m;\n' > "$_s11b_big_dir/harness_big/main.rs"
_s11_lines 20001 > "$_s11b_big_dir/harness_big/m.rs"
_s11b_big_out="$(mktemp)"; _TMPDIRS+=("$_s11b_big_out")
_s11b_big_rc=0
harness_layout_violations synthcrate "$_s11b_big_dir" 20000 \
    > "$_s11b_big_out" 2>/dev/null || _s11b_big_rc=$?
assert "11b: an over-cap main.rs unit fires the kLOC cap (returns 1)" \
    test "$_s11b_big_rc" -eq 1
assert "11b: the main.rs cap verdict names main.rs, with main.rs as the root and its dir as the module dir" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_big/main\.rs reason=exceeds-cap lines=20002 cap=20000 root_lines=1 module_lines=20001 module_files=1 external_lines=0 external_files=0$' "$_s11b_big_out"

# --- Section 10: main.rs is a root, never a member ---
_s11b_s10_ok_out="$(mktemp)"; _TMPDIRS+=("$_s11b_s10_ok_out")
_s11b_s10_ok_rc=0
harness_undeclared_member_violations synthcrate "$_s11a_dir" \
    > "$_s11b_s10_ok_out" 2>/dev/null || _s11b_s10_ok_rc=$?
assert "11b: Section 10 passes tree A (rc 0)" \
    test "$_s11b_s10_ok_rc" -eq 0
assert "11b: Section 10 counts both roots and the four in-dir members, never main.rs (roots=2 members=4)" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate scan=undeclared-members roots=2 members=4$' "$_s11b_s10_ok_out"

# --- Section 10 must-fire: an undeclared file in a main.rs unit's dir ---
_s11b_s10_bad_dir="$(_s11b_copy_tree_a)"; _TMPDIRS+=("$_s11b_s10_bad_dir")
printf '#[test]\nfn t() {}\n' > "$_s11b_s10_bad_dir/harness_b/orphan.rs"
_s11b_s10_bad_out="$(mktemp)"; _TMPDIRS+=("$_s11b_s10_bad_out")
_s11b_s10_bad_rc=0
harness_undeclared_member_violations synthcrate "$_s11b_s10_bad_dir" \
    > "$_s11b_s10_bad_out" 2>/dev/null || _s11b_s10_bad_rc=$?
assert "11b: an undeclared file in a main.rs unit's dir fires Section 10 (returns 1)" \
    test "$_s11b_s10_bad_rc" -eq 1
assert "11b: the violation names the main.rs root and member=harness_b/orphan.rs" \
    grep -Eq '^HARNESS_KLOC_CAP FAIL crate=synthcrate file=.*harness_b/main\.rs reason=undeclared-member member=harness_b/orphan\.rs$' "$_s11b_s10_bad_out"
assert "11b: main.rs itself is never reported as an undeclared member" \
    bash -c '! grep -q "member=harness_b/main.rs" "$1"' _ "$_s11b_s10_bad_out"

# --- Move invariance at detector level: Section 10 prints the same PASS line
# for the old-shape and the moved harness_m. ---
_s11b_move_s10_old="$(mktemp)"; _TMPDIRS+=("$_s11b_move_s10_old")
_s11b_move_s10_new="$(mktemp)"; _TMPDIRS+=("$_s11b_move_s10_new")
harness_undeclared_member_violations synthcrate "$_s11a_old_dir" > "$_s11b_move_s10_old" 2>/dev/null || true
harness_undeclared_member_violations synthcrate "$_s11a_new_dir" > "$_s11b_move_s10_new" 2>/dev/null || true
assert "11b: move invariance — Section 10 on the old-shape harness_m reads roots=1 members=1" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate scan=undeclared-members roots=1 members=1$' "$_s11b_move_s10_old"
assert "11b: move invariance — Section 10 on the moved harness_m prints the identical line" \
    grep -Eq '^HARNESS_KLOC_CAP PASS crate=synthcrate scan=undeclared-members roots=1 members=1$' "$_s11b_move_s10_new"

echo ""
echo "--- Section 11c: BT2 tree B — every live floor holds on a main.rs-only tree ---"

# Tree B is the state after β₅: two synthetic crates, each with 7 main.rs
# roots of 22 bare-mod members, plus a module witness (harness_a0's
# 10001-line a0_big) and an external witness (harness_b0's ../common
# include) — 14 roots, 309 members, 309 stems. It is proved by the SAME
# floor constants and scan functions as the live tree.
_s11c_root="$(mktemp -d)"; _TMPDIRS+=("$_s11c_root")
for _tag in a b; do
    for _i in 0 1 2 3 4 5 6; do
        _s11c_unit="$_s11c_root/crates/syn_$_tag/tests/harness_$_tag$_i"
        mkdir -p "$_s11c_unit"
        : > "$_s11c_unit/main.rs"
        for ((_m = 0; _m < 22; _m++)); do
            printf -v _s11c_stem '%s%d_m%02d' "$_tag" "$_i" "$_m"
            printf 'mod %s;\n' "$_s11c_stem" >> "$_s11c_unit/main.rs"
            printf '#[test]\nfn t() {}\n' > "$_s11c_unit/$_s11c_stem.rs"
        done
    done
done
printf 'mod a0_big;\n' >> "$_s11c_root/crates/syn_a/tests/harness_a0/main.rs"
_s11_lines 10001 > "$_s11c_root/crates/syn_a/tests/harness_a0/a0_big.rs"
mkdir -p "$_s11c_root/crates/syn_b/tests/common"
printf '#[path = "../common/mod.rs"]\nmod common;\n' >> "$_s11c_root/crates/syn_b/tests/harness_b0/main.rs"
printf 'pub fn helper() {}\n' > "$_s11c_root/crates/syn_b/tests/common/mod.rs"
mkdir -p "$_s11c_root/cfg"
printf "filter = 'package(syn_a) & binary(harness_a0)'\n" > "$_s11c_root/cfg/nextest.toml"

_s11c_old_shape="$(compgen -G "$_s11c_root/crates/*/tests/harness_*.rs" || true)"
assert "11c: fixture self-check — tree B holds no old-shape harness_*.rs root" \
    test -z "$_s11c_old_shape"

# _s11c_in_tree_b <path> — exit 0 iff <path> is non-empty and lies in tree B,
# so a witness found by scanning the live tree can never satisfy the assert.
_s11c_in_tree_b() {
    case "$1" in
        "$_s11c_root"/*) return 0 ;;
    esac
    return 1
}

# --- Section 5: rules (a)/(b) over tree B's two crates. A synthetic cap puts
# harness_a0 (10068 lines) past its warn line (9900) and every other unit under
# it, so warnings=1 proves the scan measured a main.rs unit: a scan that visited
# no root would print the same green SUMMARY with warnings=0. ---
_s11c_cap=11000
_s11c_scan_rc=0
_s11c_scan_out="$(run_harness_layout_scan "$_s11c_cap" \
    "syn_a:$_s11c_root/crates/syn_a/tests" "syn_b:$_s11c_root/crates/syn_b/tests")" || _s11c_scan_rc=$?
assert "11c: Section 5 scan of tree B is green (rc 0)" \
    test "$_s11c_scan_rc" -eq 0
assert "11c: Section 5 SUMMARY reads crates=2 violations=0 warnings=1" \
    bash -c 'printf "%s\n" "$1" | grep -qE "^HARNESS_KLOC_CAP SUMMARY crates=2 violations=0 warnings=1$"' _ "$_s11c_scan_out"
assert "11c: the one WARN names harness_a0/main.rs, its dir charged as module (root_lines=23 module_lines=10045)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "^HARNESS_KLOC_CAP WARN crate=syn_a file=.*harness_a0/main\.rs reason=approaching-cap lines=10068 cap=11000 warn_at=9900 pct=91 root_lines=23 module_lines=10045 module_files=23 external_lines=0 external_files=0$"' _ "$_s11c_scan_out"

# --- Sections 5b/5c: both witnesses are found in tree B ---
_s5bc_scan "$_s11c_root" syn_a syn_b
assert "11c: Section 5b's module witness is a tree-B unit (its module_lines over the threshold)" \
    _s11c_in_tree_b "$_S5BC_MODULE_WITNESS"
assert "11c: Section 5c's external witness is a tree-B unit (an out-of-dir include attributed)" \
    _s11c_in_tree_b "$_S5BC_EXTERNAL_WITNESS"

# --- Section 10: its scan over tree B. Sentinels first, so a scan that never
# set its results reads as a failure. ---
_s11c_s10_out="$(mktemp)"; _TMPDIRS+=("$_s11c_s10_out")
_S10_ROOTS=-1; _S10_RC=-1
_s10_scan "$_s11c_root" "$_s11c_s10_out" || true
assert "11c: Section 10 passes tree B (rc 0)" \
    test "$_S10_RC" -eq 0
assert "11c: the Section 10 scan visits at least FLOOR_ROOTS main.rs roots" \
    test "$_S10_ROOTS" -ge "$FLOOR_ROOTS"
_s11c_members="$(_s10_members_sum "$_s11c_s10_out" 2>/dev/null || true)"
assert "11c: Section 10 compares at least FLOOR_MEMBERS members" \
    test "$_s11c_members" -ge "$FLOOR_MEMBERS"

# --- Section 7: the stem floor, and no stale selector (`binary(harness_a0)`
# names a live unit, not a stem) ---
_s11c_stems="$(_s7_stem_count "$_s11c_root" 2>/dev/null || true)"
assert "11c: the stem count reaches FLOOR_STEMS" \
    test "$_s11c_stems" -ge "$FLOOR_STEMS"
_s11c_s7_rc=0
harness_stale_selector_violations "$_s11c_root" "$_s11c_root/cfg" > /dev/null 2>&1 || _s11c_s7_rc=$?
assert "11c: a selector naming a main.rs unit is not stale (rc 0)" \
    test "$_s11c_s7_rc" -eq 0

test_summary
