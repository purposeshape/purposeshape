#!/usr/bin/env bash
# tests/infra/test_harness_kloc_cap.sh
#
# The harness-layout contract's last bash rule: no repo-resident selector names
# a pre-consolidation compile-unit id (Section 7; PRD
# docs/prds/merge-gate-compile-cost.md §6 BT-2, contract invariant I3). ε₂
# (#9405) ports it into scripts/harness_layout.py.
#
# Contract: docs/contributor/harness-layout-contract.md
# Its other rules are scripts/harness_layout.py's:
#   - (a) the code-line cap and (d) no undeclared member: `check-dep-info`,
#     the merge gate's step right after its debug nextest pass (task #9404),
#     and `measure` for the per-unit read-out after a build;
#   - (b) registration: `check` (tests/infra/test_harness_layout.sh) and the
#     planner's `check-registration`.
#
# ===========================================================================
# Self-testing: hermetic mktemp -d fixtures drive must-fire and must-not-fire
# cases, then a LIVE scan over the real selector surfaces, held non-vacuous by
# a stem-count floor. Section 11c proves that floor on a tree of main.rs roots
# only. Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob;
# classified `pool` in run-all-classification.manifest (hermetic file reads
# over tmpdir fixtures, no cargo / CPU-burn / shared state).
# ===========================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

# Live non-vacuity floor. Section 7's live scan and the main.rs-only tree of
# Section 11c must each reach it, so a glob that silently stopped visiting unit
# dirs fails instead of passing vacuously.
FLOOR_STEMS=300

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

echo "=== Harness-layout contract: no stale selector names a consolidated stem ==="

# Collect every mktemp -d / mktemp path for a SINGLE EXIT cleanup (the
# test_no_new_wallclock_upper_bounds.sh idiom): individual `trap ... EXIT`
# calls replace one another, so one handler over an array removes every
# fixture regardless of which section runs last. `rm -rf` covers both the
# tmpdirs and the tmpfiles collected below.
_TMPDIRS=()
trap '[ "${#_TMPDIRS[@]}" -gt 0 ] && rm -rf "${_TMPDIRS[@]}"' EXIT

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
# regression must surface as ONE failure here, not two.
# Derivation: find crates/*/tests/harness_*/ -name '*.rs' ! -name main.rs | wc -l
_s7_live_stems="$(_s7_stem_count "$REPO_ROOT")"
assert "7: live consolidated-stem set is non-empty (>= 300 stems, non-vacuity)" \
    test "$_s7_live_stems" -ge "$FLOOR_STEMS"

# ===========================================================================
# Section 11c: BT2 tree B — Section 7's floor holds on a tree of main.rs roots
# only, the layout every consolidatable crate has since β₅ (#9401).
# ===========================================================================
echo ""
echo "--- Section 11c: BT2 tree B — Section 7's floor holds on a main.rs-only tree ---"

# Tree B: two synthetic crates, each with 7 main.rs roots of 22 bare-mod
# members — 14 roots, 308 stems — proved by the same floor constant and stem
# count as the live tree.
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
mkdir -p "$_s11c_root/cfg"
printf "filter = 'package(syn_a) & binary(harness_a0)'\n" > "$_s11c_root/cfg/nextest.toml"

_s11c_old_shape="$(compgen -G "$_s11c_root/crates/*/tests/harness_*.rs" || true)"
assert "11c: fixture self-check — tree B holds no old-shape harness_*.rs root" \
    test -z "$_s11c_old_shape"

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
