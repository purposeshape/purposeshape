#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 4627, broadened by task 6485.
#
# PURPOSE: this is the completeness-and-safety guard over EVERY slow-timeout
# override in .config/nextest.toml — not only the five LPT priority blocks it
# originally covered.
#
# Originally (4627/5141) it validated that .config/nextest.toml declares priority
# overrides for the heavy-compute test binaries (LPT scheduling to compress the
# slow tail), that the occt test-group block coexists, and that
# scripts/gen-nextest-config.sh preserves all overrides verbatim in the generated
# temp config consumed by nextest. Task 6485 added the tiering guards J/K/L.
#
# THREE TIERS of ceiling now live in that file: default 1200s, gate-resident
# 1800s, heavy 2160s (task 7552; 43200s before it). What each tier is for, which
# wall binds which role, and why no role is an accepted residual any more:
# docs/prds/offline-deep-test-lane.md
# DA6 — the normative copy. This file MECHANISES that decision; it does not
# restate it, and a claim about the tiers that is only written down here is
# either a duplicate or a drift.
#
# Assertions:
# STRUCTURE / PRESERVATION (step-1):
#   A. .config/nextest.toml contains at least one [[profile.default.overrides]]
#      block with a `priority` key for each of the 5 slow binaries:
#        package(reify-eval) & binary(tensegrity_t0a)
#        package(reify-eval) & binary(fea_diagnostics_e2e)
#        package(reify-eval) & binary(representation_within_assertion)
#        package(reify-solver-elastic) & binary(analytical_validation)
#        package(reify-solver-elastic) & binary(determinism)
#   B. The existing occt test-group block is still present (coexistence).
#   C. scripts/gen-nextest-config.sh produces a temp config that still contains
#      every priority override AND the occt group (end-to-end preservation;
#      compile-free — gen-nextest-config.sh does not invoke cargo).
#
# DRIFT-GUARD / LPT-ORDERING (step-3):
#   D. For every priority override, the crates/<pkg>/tests/<binary>.rs source file
#      exists on disk (rejects typo'd / dangling filters silently ignored by nextest).
#   E. The straggler binary tensegrity_t0a carries a priority STRICTLY GREATER than
#      each of the other four (enforces longest-first LPT scheduling tier).
#
# TIERING / COMPLETENESS (task 6485):
#   J. Every atom of REIFY_HEAVY_NEXTEST_FILTER has its own override block at the
#      heavy ceiling. Heavy membership is DERIVED from
#      scripts/heavy-test-filter-lib.sh, never restated here, so a 9th atom added
#      to the lib fails immediately with no edit to this file. J-gen pins the same
#      ceilings through gen-nextest-config.sh; J-neg is its non-vacuity self-check.
#   K. TOTAL CLASSIFICATION — every slow-timeout override in the file classifies
#      as exactly one of heavy (=> HEAVY_CEILING_SECONDS) or gate-resident (=> 1800s,
#      an in-range positive LPT priority, and any test() clause resolving to real
#      code), and the two classes PARTITION the file. A block matching neither
#      RED-lights until a human classifies it; a deleted allowlisted block fails
#      too. The gate-resident allowlist lives in THIS FILE, deliberately not
#      in the config, so an override cannot be self-classified in the same edit
#      that adds it.
#      K-walks (task 12055): every gate* module of a top-level eval_core module
#      that carries a #[test], read from the source tree, is covered by a
#      gate-resident filter, so a file split cannot drop a gate walk silently.
#   L (heavy reachability) and K's gate-resident reachability:
#      tests/infra/test_verify_role_policy.py (task 9103), which reads every
#      role's default profile, walls and heavy partition from
#      `python3 -I -B scripts/verify.py --print-role-policy`.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

NEXTEST_TOML="$REPO_ROOT/.config/nextest.toml"
GEN_CFG="$REPO_ROOT/scripts/gen-nextest-config.sh"

echo "=== Nextest slow-priority LPT ordering tests (task 4627) ==="

# ---------------------------------------------------------------------------
# Helper: extract `priority = N` integer from a [[profile.default.overrides]]
# block whose filter contains both package(<pkg>) and binary(<bin>).
# Reads from FILE argument; prints the integer or empty string.
# Usage: _priority_for_file <file> <pkg> <binary>
# ---------------------------------------------------------------------------
_priority_for_file() {
    local file="$1" pkg="package(${2})" bin="binary(${3})"
    awk -v pkg="$pkg" -v bin="$bin" '
        /^\[\[/ { in_block = 0 }
        /filter/ && index($0, pkg) && index($0, bin) { in_block = 1 }
        in_block && /^priority[[:space:]]*=/ {
            match($0, /-?[0-9]+/)
            print substr($0, RSTART, RLENGTH)
            in_block = 0
        }
    ' "$file"
}

# Convenience wrapper for the canonical nextest.toml.
_priority_for() {
    _priority_for_file "$NEXTEST_TOML" "$1" "$2"
}

# ---------------------------------------------------------------------------
# Helper (task 5141): extract the `terminate-after` integer from a
# `slow-timeout = { period = "...", terminate-after = N }` line inside a
# [[profile.default.overrides]] block whose filter contains both
# package(<pkg>) and binary(<bin>). Mirrors _priority_for_file's block-walk,
# but stays in_block through the intervening `priority = ...` line (slow-timeout
# is authored one line below priority — task 5141 step-4) instead of resetting
# on it. Reads from FILE argument; prints the integer or empty string.
# Usage: _slow_terminate_for_file <file> <pkg> <binary>
# ---------------------------------------------------------------------------
_slow_terminate_for_file() {
    local file="$1" pkg="package(${2})" bin="binary(${3})"
    awk -v pkg="$pkg" -v bin="$bin" '
        /^\[\[/ { in_block = 0 }
        /filter/ && index($0, pkg) && index($0, bin) { in_block = 1 }
        in_block && /^[[:space:]]*slow-timeout[[:space:]]*=/ {
            match($0, /terminate-after[[:space:]]*=[[:space:]]*[0-9]+/)
            seg = substr($0, RSTART, RLENGTH)
            match(seg, /[0-9]+$/)
            print substr(seg, RSTART, RLENGTH)
            in_block = 0
        }
    ' "$file"
}

# Convenience wrapper for the canonical nextest.toml.
_slow_terminate_for() {
    _slow_terminate_for_file "$NEXTEST_TOML" "$1" "$2"
}

# ---------------------------------------------------------------------------
# Helper (task 5141 amend — reviewer test-quality finding): extract the
# `period` seconds integer from a `slow-timeout = { period = "Ns",
# terminate-after = M }` line inside a [[profile.default.overrides]] block
# whose filter contains both package(<pkg>) and binary(<bin>). Mirrors
# _slow_terminate_for_file's block-walk but pulls the period digits instead
# of terminate-after. Feeds Assertion H below so its 2-tier ordering/wall-
# bound arithmetic is computed FROM parsed file content rather than repeating
# hardcoded literals that could never fail regardless of the file's contents.
# Usage: _slow_period_for_file <file> <pkg> <binary>
# ---------------------------------------------------------------------------
_slow_period_for_file() {
    local file="$1" pkg="package(${2})" bin="binary(${3})"
    awk -v pkg="$pkg" -v bin="$bin" '
        /^\[\[/ { in_block = 0 }
        /filter/ && index($0, pkg) && index($0, bin) { in_block = 1 }
        in_block && /^[[:space:]]*slow-timeout[[:space:]]*=/ {
            match($0, /period[[:space:]]*=[[:space:]]*"[0-9]+s"/)
            seg = substr($0, RSTART, RLENGTH)
            match(seg, /[0-9]+/)
            print substr(seg, RSTART, RLENGTH)
            in_block = 0
        }
    ' "$file"
}

# Convenience wrapper for the canonical nextest.toml.
_slow_period_for() {
    _slow_period_for_file "$NEXTEST_TOML" "$1" "$2"
}

# ---------------------------------------------------------------------------
# Helper (task 5141 amend): compute period-seconds * terminate-after for the
# [profile.default] table's slow-timeout — section-scoped to that table only
# (excludes [[profile.default.overrides]] blocks), mirroring
# test_occt_gated_scope.sh's _DEFAULT_ST_AWK extractor. Prints the product
# (e.g. "1200") or an empty string if [profile.default]'s slow-timeout is
# missing. Feeds Assertion H so the default-tier ceiling it compares against
# is likewise parsed from the file, not a repeated literal.
# Usage: _default_slow_timeout_seconds_for_file <file>
# ---------------------------------------------------------------------------
_default_slow_timeout_seconds_for_file() {
    local file="$1"
    awk '
        /^\[profile\.default\]/ { f = 1; next }
        /^\[/ { f = 0 }
        f && /slow-timeout/ {
            match($0, /period[[:space:]]*=[[:space:]]*"[0-9]+s"/)
            pseg = substr($0, RSTART, RLENGTH)
            match(pseg, /[0-9]+/)
            period = substr(pseg, RSTART, RLENGTH) + 0
            match($0, /terminate-after[[:space:]]*=[[:space:]]*[0-9]+/)
            tseg = substr($0, RSTART, RLENGTH)
            match(tseg, /[0-9]+$/)
            term = substr(tseg, RSTART, RLENGTH) + 0
            print period * term
            exit
        }
    ' "$file"
}

# ---------------------------------------------------------------------------
# Helper (task 5984): extract the [profile.default] table's global test-threads
# pool cap — section-scoped to that table only (the /^\[/ reset excludes the
# [[profile.default.overrides]] blocks that follow), mirroring
# _default_slow_timeout_seconds_for_file above and test_occt_gated_scope.sh's
# _DEFAULT_TT_AWK. Prints the integer (e.g. "32") or an empty string if the key
# is absent. Feeds Assertion I.
# Usage: _default_test_threads_for_file <file>
# ---------------------------------------------------------------------------
_default_test_threads_for_file() {
    local file="$1"
    awk '
        /^\[profile\.default\]/ { f = 1; next }
        /^\[/ { f = 0 }
        f && /^test-threads[[:space:]]*=/ {
            match($0, /[0-9]+/)
            print substr($0, RSTART, RLENGTH)
            exit
        }
    ' "$file"
}

# ---------------------------------------------------------------------------
# Precompute priority values from nextest.toml (in current shell, not subshell).
# This makes assertions simple test -n / test -gt checks on already-resolved values.
# ---------------------------------------------------------------------------
P_T0A="$(_priority_for reify-eval tensegrity_t0a)"
P_FEA="$(_priority_for reify-eval-fea-tests fea_diagnostics_e2e)"
P_REPR="$(_priority_for reify-eval representation_within_assertion)"
P_ANAL="$(_priority_for reify-solver-elastic analytical_validation)"
P_DET="$(_priority_for reify-solver-elastic determinism)"

# ---------------------------------------------------------------------------
# Assertion A: priority override present for each of the 5 slow binaries
# (Gate-resident members' priority presence is checked in Assertion K.)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion A: priority override present for each slow binary ---"

assert "nextest.toml: priority override exists for package(reify-eval) & binary(tensegrity_t0a)" \
    test -n "$P_T0A"

assert "nextest.toml: priority override exists for package(reify-eval-fea-tests) & binary(fea_diagnostics_e2e)" \
    test -n "$P_FEA"

assert "nextest.toml: priority override exists for package(reify-eval) & binary(representation_within_assertion)" \
    test -n "$P_REPR"

assert "nextest.toml: priority override exists for package(reify-solver-elastic) & binary(analytical_validation)" \
    test -n "$P_ANAL"

assert "nextest.toml: priority override exists for package(reify-solver-elastic) & binary(determinism)" \
    test -n "$P_DET"

# ---------------------------------------------------------------------------
# Assertion B: occt test-group block still present (coexistence)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion B: occt test-group block coexists ---"

assert "nextest.toml: [test-groups] occt block still present (coexistence)" \
    grep -qF 'occt = { max-threads = ' "$NEXTEST_TOML"

assert "nextest.toml: [[profile.default.overrides]] occt test-group filter still present" \
    grep -qF "test-group = 'occt'" "$NEXTEST_TOML"

# ---------------------------------------------------------------------------
# Assertion C: gen-nextest-config.sh preserves all priority overrides and occt group
# (compile-free — gen-nextest-config.sh only runs sed, never cargo)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion C: gen-nextest-config.sh preserves priority overrides and occt group ---"

# Generate the temp config (compile-free).
_TMP_CFG="$(REIFY_OCCT_NEXTEST_MAX_THREADS=24 bash "$GEN_CFG")"

# Precompute values from the generated config in the current shell.
_C_T0A="$(_priority_for_file "$_TMP_CFG" reify-eval tensegrity_t0a)"
_C_FEA="$(_priority_for_file "$_TMP_CFG" reify-eval-fea-tests fea_diagnostics_e2e)"
_C_REPR="$(_priority_for_file "$_TMP_CFG" reify-eval representation_within_assertion)"
_C_ANAL="$(_priority_for_file "$_TMP_CFG" reify-solver-elastic analytical_validation)"
_C_DET="$(_priority_for_file "$_TMP_CFG" reify-solver-elastic determinism)"

assert "gen-nextest-config.sh: occt test-group still present in generated config" \
    grep -qF 'occt = { max-threads = ' "$_TMP_CFG"

assert "gen-nextest-config.sh: tensegrity_t0a priority override preserved in generated config" \
    test -n "$_C_T0A"

assert "gen-nextest-config.sh: fea_diagnostics_e2e priority override preserved in generated config" \
    test -n "$_C_FEA"

assert "gen-nextest-config.sh: representation_within_assertion priority override preserved in generated config" \
    test -n "$_C_REPR"

assert "gen-nextest-config.sh: analytical_validation priority override preserved in generated config" \
    test -n "$_C_ANAL"

assert "gen-nextest-config.sh: determinism priority override preserved in generated config" \
    test -n "$_C_DET"

rm -f "$_TMP_CFG"

# ---------------------------------------------------------------------------
# Assertion D: drift-guard — each filter package+binary maps to a real test file
# (typo'd/renamed filters would be silent no-ops in nextest; fail here instead)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion D: drift-guard — filter package+binary names map to real test files ---"

assert "crates/reify-eval/tests/tensegrity_t0a.rs exists on disk (filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-eval/tests/tensegrity_t0a.rs"

assert "crates/reify-eval-fea-tests/tests/fea_diagnostics_e2e.rs exists on disk (filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-eval-fea-tests/tests/fea_diagnostics_e2e.rs"

assert "crates/reify-eval/tests/representation_within_assertion.rs exists on disk (filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-eval/tests/representation_within_assertion.rs"

assert "crates/reify-solver-elastic/tests/analytical_validation.rs exists on disk (filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-solver-elastic/tests/analytical_validation.rs"

assert "crates/reify-solver-elastic/tests/determinism.rs exists on disk (filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-solver-elastic/tests/determinism.rs"

# The reduce gate shards' binary is DIRECTORY-form (tests/<bin>/main.rs). Their
# filter's test() clause is resolved against the source in Assertion K, which
# derives it from GATE_RESIDENT_FILTERS rather than restating it here.
assert "crates/reify-eval-core/tests/eval_core/main.rs exists on disk (directory-form binary; filter not dangling)" \
    test -f "$REPO_ROOT/crates/reify-eval-core/tests/eval_core/main.rs"

# ---------------------------------------------------------------------------
# Assertion D2: drift-guard extension (step-3) — all priority values are
# numeric integers in nextest's documented signed-8-bit range (-100..100).
# nextest 0.9.136 hard-rejects out-of-range values at parse time (e.g. 9999
# fails); the assertion ensures a future edit doesn't accidentally write a
# value that nextest silently truncates or rejects at runtime.
# (Gate-resident members' priority range is checked in Assertion K.)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion D2: priority values are integers in nextest's -100..100 range ---"

_check_priority_range() {
    local name="$1" val="$2"
    # Must be non-empty, an integer (optionally negative), and in [-100, 100].
    if [ -z "$val" ]; then return 1; fi
    case "$val" in
        ''|*[!0-9-]*) return 1 ;;
        -*)
            # negative
            abs="${val#-}"
            case "$abs" in (*[!0-9]*) return 1 ;; esac
            [ "$abs" -le 100 ] || return 1
            ;;
        *)
            [ "$val" -le 100 ] || return 1
            ;;
    esac
    return 0
}

assert "tensegrity_t0a priority (${P_T0A:-unset}) is in nextest range -100..100" \
    _check_priority_range tensegrity_t0a "${P_T0A:-}"

assert "fea_diagnostics_e2e priority (${P_FEA:-unset}) is in nextest range -100..100" \
    _check_priority_range fea_diagnostics_e2e "${P_FEA:-}"

assert "representation_within_assertion priority (${P_REPR:-unset}) is in nextest range -100..100" \
    _check_priority_range representation_within_assertion "${P_REPR:-}"

assert "analytical_validation priority (${P_ANAL:-unset}) is in nextest range -100..100" \
    _check_priority_range analytical_validation "${P_ANAL:-}"

assert "determinism priority (${P_DET:-unset}) is in nextest range -100..100" \
    _check_priority_range determinism "${P_DET:-}"

# ---------------------------------------------------------------------------
# Assertion E: LPT ordering — tensegrity_t0a priority strictly greater than others
# (enforces longest-first scheduling; straggler must start at t=0)
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion E: LPT ordering — tensegrity_t0a priority > other four binaries ---"

assert "tensegrity_t0a priority (${P_T0A:-unset}) > fea_diagnostics_e2e priority (${P_FEA:-unset})" \
    bash -c "[ -n '${P_T0A:-}' ] && [ -n '${P_FEA:-}' ] && [ '${P_T0A:-0}' -gt '${P_FEA:-0}' ]"

assert "tensegrity_t0a priority (${P_T0A:-unset}) > representation_within_assertion priority (${P_REPR:-unset})" \
    bash -c "[ -n '${P_T0A:-}' ] && [ -n '${P_REPR:-}' ] && [ '${P_T0A:-0}' -gt '${P_REPR:-0}' ]"

assert "tensegrity_t0a priority (${P_T0A:-unset}) > analytical_validation priority (${P_ANAL:-unset})" \
    bash -c "[ -n '${P_T0A:-}' ] && [ -n '${P_ANAL:-}' ] && [ '${P_T0A:-0}' -gt '${P_ANAL:-0}' ]"

assert "tensegrity_t0a priority (${P_T0A:-unset}) > determinism priority (${P_DET:-unset})" \
    bash -c "[ -n '${P_T0A:-}' ] && [ -n '${P_DET:-}' ] && [ '${P_T0A:-0}' -gt '${P_DET:-0}' ]"

# ---------------------------------------------------------------------------
# Assertion F (task 5141; RETARGETED by task 6485): per-block
# slow-timeout/terminate-after values, BY TIER.
#
# All five of these blocks used to carry terminate-after = 15 (1800s). Task 6485
# split them: the four HEAVY binaries moved to the heavy ceiling (re-sized twice
# within task 7552; 360 before it), while representation_within_assertion is
# GATE-RESIDENT — it still runs on the merge gate, so it keeps 1800s, strictly
# under the 3600s pass-level wall. Pinning each tier's value separately here is
# what makes a block silently changing tier fail; Assertion K enforces that the
# two tiers exhaust every slow-timeout override in the file.
#
# THE BANNER CARRIES NO TIER VALUE, deliberately. It used to, and it drifted: it
# still announced `terminate-after = 27` after the assertions below had been
# re-pointed at 21, so an agent triaging a red F would have grepped the config
# for a number that appears nowhere in it and concluded the tier had been
# removed rather than re-sized. Each value now has exactly one home in this
# assertion — the literal in the `test`, with its seconds spelled out in the
# description on the line directly above it, where a wrong number is adjacent to
# the thing it is wrong about (heuristic 11).
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion F (task 5141, retargeted 6485/7552): each tier's terminate-after, pinned per block ---"

ST_T0A="$(_slow_terminate_for reify-eval tensegrity_t0a)"
ST_FEA="$(_slow_terminate_for reify-eval-fea-tests fea_diagnostics_e2e)"
ST_REPR="$(_slow_terminate_for reify-eval representation_within_assertion)"
ST_ANAL="$(_slow_terminate_for reify-solver-elastic analytical_validation)"
ST_DET="$(_slow_terminate_for reify-solver-elastic determinism)"

assert "nextest.toml: tensegrity_t0a override has slow-timeout terminate-after = 18 (heavy tier, 2160s)" \
    test "${ST_T0A:-}" = "18"

assert "nextest.toml: fea_diagnostics_e2e override has slow-timeout terminate-after = 18 (heavy tier, 2160s)" \
    test "${ST_FEA:-}" = "18"

assert "nextest.toml: representation_within_assertion override has slow-timeout terminate-after = 15 (gate-resident tier, 1800s)" \
    test "${ST_REPR:-}" = "15"

assert "nextest.toml: analytical_validation override has slow-timeout terminate-after = 18 (heavy tier, 2160s)" \
    test "${ST_ANAL:-}" = "18"

assert "nextest.toml: determinism override has slow-timeout terminate-after = 18 (heavy tier, 2160s)" \
    test "${ST_DET:-}" = "18"

# ---------------------------------------------------------------------------
# Assertion G (task 5141): gen-nextest-config.sh preserves each heavy-tier
# slow-timeout verbatim in the generated temp config (compile-free — the
# generator only runs sed on the occt max-threads line, never cargo/nextest).
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion G (task 5141, retargeted 6485/7552): gen-nextest-config.sh preserves each tier's slow-timeout ---"

_TMP_CFG_ST="$(REIFY_OCCT_NEXTEST_MAX_THREADS=24 bash "$GEN_CFG")"

_GST_T0A="$(_slow_terminate_for_file "$_TMP_CFG_ST" reify-eval tensegrity_t0a)"
_GST_FEA="$(_slow_terminate_for_file "$_TMP_CFG_ST" reify-eval-fea-tests fea_diagnostics_e2e)"
_GST_REPR="$(_slow_terminate_for_file "$_TMP_CFG_ST" reify-eval representation_within_assertion)"
_GST_ANAL="$(_slow_terminate_for_file "$_TMP_CFG_ST" reify-solver-elastic analytical_validation)"
_GST_DET="$(_slow_terminate_for_file "$_TMP_CFG_ST" reify-solver-elastic determinism)"

rm -f "$_TMP_CFG_ST"

assert "gen-nextest-config.sh: tensegrity_t0a slow-timeout terminate-after = 18 preserved in generated config" \
    test "${_GST_T0A:-}" = "18"

assert "gen-nextest-config.sh: fea_diagnostics_e2e slow-timeout terminate-after = 18 preserved in generated config" \
    test "${_GST_FEA:-}" = "18"

assert "gen-nextest-config.sh: representation_within_assertion slow-timeout terminate-after = 15 preserved in generated config" \
    test "${_GST_REPR:-}" = "15"

assert "gen-nextest-config.sh: analytical_validation slow-timeout terminate-after = 18 preserved in generated config" \
    test "${_GST_ANAL:-}" = "18"

assert "gen-nextest-config.sh: determinism slow-timeout terminate-after = 18 preserved in generated config" \
    test "${_GST_DET:-}" = "18"

# ---------------------------------------------------------------------------
# Assertion H (task 5141; amended — reviewer test-quality finding): 2-tier
# ordering + wall bound. For each of the 5 heavy binaries, its ceiling
# (period-seconds * terminate-after — BOTH FACTORS EXTRACTED FROM
# nextest.toml via _slow_period_for/ST_* above, not hardcoded literals) is
# strictly greater than the [profile.default] ceiling (likewise extracted via
# _default_slow_timeout_seconds_for_file; test_occt_gated_scope.sh Test 16c
# performs the equivalent file-derived check of the default ceiling against
# the 3600s wall).
#
# RETARGETED by task 6485 — the `< 3600s` conjunct is now applied ONLY to the
# gate-resident block (representation_within_assertion). The invariant it
# encodes is unchanged and NOT dropped: every ceiling must attribute-and-kill
# before its outer wall fires exit 124 with zero attribution. What changed is
# that the applicable wall now differs BY TIER. A gate-resident block still runs
# on the merge gate, so its wall is 3600s and it is still checked here. The four
# heavy blocks no longer run on any gate path, so their wall is the offline
# lane's 13h release wall — 12x larger than 3600s — and their reachability is
# checked against the walls of the roles that run them in
# tests/infra/test_verify_role_policy.py instead (task 9103). Keeping a `< 3600`
# check on a heavy block here would assert a bound that no path actually imposes
# on it.
#
# The original form of this assertion (`test $((120*15)) -gt $((120*10))`)
# was pure arithmetic on literals that never read nextest.toml — it could
# never fail regardless of what the file contained. Deriving both operands
# from the parsed config ties the check to actual state, so an edit to any
# heavy block's period/terminate-after (or to [profile.default]'s) that broke
# the ordering/wall invariant would now fail here.
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion H (task 5141, retargeted 6485): every ceiling > default ceiling; gate-resident ceiling < its 3600s wall (values extracted from nextest.toml) ---"

SP_T0A="$(_slow_period_for reify-eval tensegrity_t0a)"
SP_FEA="$(_slow_period_for reify-eval-fea-tests fea_diagnostics_e2e)"
SP_REPR="$(_slow_period_for reify-eval representation_within_assertion)"
SP_ANAL="$(_slow_period_for reify-solver-elastic analytical_validation)"
SP_DET="$(_slow_period_for reify-solver-elastic determinism)"

DEFAULT_SECONDS="$(_default_slow_timeout_seconds_for_file "$NEXTEST_TOML")"

HS_T0A=$(( ${SP_T0A:-0} * ${ST_T0A:-0} ))
HS_FEA=$(( ${SP_FEA:-0} * ${ST_FEA:-0} ))
HS_REPR=$(( ${SP_REPR:-0} * ${ST_REPR:-0} ))
HS_ANAL=$(( ${SP_ANAL:-0} * ${ST_ANAL:-0} ))
HS_DET=$(( ${SP_DET:-0} * ${ST_DET:-0} ))

assert "tensegrity_t0a heavy ceiling (${HS_T0A}s = period ${SP_T0A:-unset}s * terminate-after ${ST_T0A:-unset}) is strictly greater than the default ceiling (${DEFAULT_SECONDS:-unset}s), both extracted from nextest.toml" \
    bash -c "[ -n '${HS_T0A:-}' ] && [ -n '${DEFAULT_SECONDS:-}' ] && [ '${HS_T0A:-0}' -gt '${DEFAULT_SECONDS:-0}' ]"

assert "fea_diagnostics_e2e heavy ceiling (${HS_FEA}s = period ${SP_FEA:-unset}s * terminate-after ${ST_FEA:-unset}) is strictly greater than the default ceiling (${DEFAULT_SECONDS:-unset}s), both extracted from nextest.toml" \
    bash -c "[ -n '${HS_FEA:-}' ] && [ -n '${DEFAULT_SECONDS:-}' ] && [ '${HS_FEA:-0}' -gt '${DEFAULT_SECONDS:-0}' ]"

assert "representation_within_assertion heavy ceiling (${HS_REPR}s = period ${SP_REPR:-unset}s * terminate-after ${ST_REPR:-unset}) is strictly greater than the default ceiling (${DEFAULT_SECONDS:-unset}s), both extracted from nextest.toml" \
    bash -c "[ -n '${HS_REPR:-}' ] && [ -n '${DEFAULT_SECONDS:-}' ] && [ '${HS_REPR:-0}' -gt '${DEFAULT_SECONDS:-0}' ]"

assert "analytical_validation heavy ceiling (${HS_ANAL}s = period ${SP_ANAL:-unset}s * terminate-after ${ST_ANAL:-unset}) is strictly greater than the default ceiling (${DEFAULT_SECONDS:-unset}s), both extracted from nextest.toml" \
    bash -c "[ -n '${HS_ANAL:-}' ] && [ -n '${DEFAULT_SECONDS:-}' ] && [ '${HS_ANAL:-0}' -gt '${DEFAULT_SECONDS:-0}' ]"

assert "determinism heavy ceiling (${HS_DET}s = period ${SP_DET:-unset}s * terminate-after ${ST_DET:-unset}) is strictly greater than the default ceiling (${DEFAULT_SECONDS:-unset}s), both extracted from nextest.toml" \
    bash -c "[ -n '${HS_DET:-}' ] && [ -n '${DEFAULT_SECONDS:-}' ] && [ '${HS_DET:-0}' -gt '${DEFAULT_SECONDS:-0}' ]"



# The one surviving wall check: representation_within_assertion is
# GATE-RESIDENT, so 3600s really is the wall that binds it.
assert "representation_within_assertion gate-resident ceiling (${HS_REPR}s, extracted from nextest.toml) is strictly less than the 3600s (60m) pass-level wall that binds it" \
    bash -c "[ -n '${HS_REPR:-}' ] && [ '${HS_REPR:-0}' -lt 3600 ]"



# ---------------------------------------------------------------------------
# Assertion I (task 5984): CO-PRESERVATION of BOTH sed anchors in ONE generate.
#
# Extends Assertion C's one-generate-many-assertions pattern.  As of task 5984
# gen-nextest-config.sh rewrites TWO anchors in a single sed pass:
#   ^occt = { max-threads = N }$   (the occt test-group cap, task 4503/4621)
#   ^test-threads = N$            (the global [profile.default] pool cap)
#
# Both anchored substitutions fail SAFE by construction: if a future edit breaks
# an anchor the substitution silently no-ops and the generated config keeps the
# in-file literal.  That is the right failure mode at runtime — but it is
# INVISIBLE, and for the global pool cap it would mean the cap quietly stops
# tracking the host.  This assertion is what converts that silent no-op into a
# loud CI failure: ONE generate carrying BOTH env overrides must produce a
# single config in which BOTH rewritten values AND all five priority overrides
# hold together.  A sed edit that rewrites one anchor while dropping or
# clobbering the other cannot pass here.
#
# Compile-free (gen-nextest-config.sh only runs sed, never cargo).
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion I (task 5984): one generate rewrites BOTH the occt cap and the global test-threads cap, preserving the priority overrides ---"

_CO_CFG="$(REIFY_OCCT_NEXTEST_MAX_THREADS=7 REIFY_NEXTEST_TEST_THREADS=5 bash "$GEN_CFG")"

_CO_OCCT="$(awk '/^\[test-groups\]/{f=1;next}/^\[/{f=0}f&&/occt.*max-threads/{match($0,/[0-9]+/);print substr($0,RSTART,RLENGTH);exit}' "$_CO_CFG")"
_CO_TT="$(_default_test_threads_for_file "$_CO_CFG")"
_CO_T0A="$(_priority_for_file "$_CO_CFG" reify-eval tensegrity_t0a)"
_CO_FEA="$(_priority_for_file "$_CO_CFG" reify-eval-fea-tests fea_diagnostics_e2e)"
_CO_REPR="$(_priority_for_file "$_CO_CFG" reify-eval representation_within_assertion)"
_CO_ANAL="$(_priority_for_file "$_CO_CFG" reify-solver-elastic analytical_validation)"
_CO_DET="$(_priority_for_file "$_CO_CFG" reify-solver-elastic determinism)"

assert "gen-nextest-config.sh (MAX_THREADS=7 + TEST_THREADS=5 in ONE generate): [test-groups] occt max-threads = 7 (got '${_CO_OCCT:-unset}')" \
    test "${_CO_OCCT:-}" = "7"

assert "gen-nextest-config.sh (MAX_THREADS=7 + TEST_THREADS=5 in ONE generate): [profile.default] test-threads = 5 (got '${_CO_TT:-unset}') — the co-preservation conjunct" \
    test "${_CO_TT:-}" = "5"

assert "gen-nextest-config.sh (both caps rewritten): tensegrity_t0a priority override still resolves" \
    test -n "${_CO_T0A:-}"

assert "gen-nextest-config.sh (both caps rewritten): fea_diagnostics_e2e priority override still resolves" \
    test -n "${_CO_FEA:-}"

assert "gen-nextest-config.sh (both caps rewritten): representation_within_assertion priority override still resolves" \
    test -n "${_CO_REPR:-}"

assert "gen-nextest-config.sh (both caps rewritten): analytical_validation priority override still resolves" \
    test -n "${_CO_ANAL:-}"

assert "gen-nextest-config.sh (both caps rewritten): determinism priority override still resolves" \
    test -n "${_CO_DET:-}"

rm -f "$_CO_CFG"

# ===========================================================================
# Assertion J (task 6485): every heavy-filter member carries its own
# slow-timeout override at the heavy ceiling.
#
# Heavy membership is DERIVED from scripts/heavy-test-filter-lib.sh rather than
# restated here. That is the point of the guard: heavy membership already has
# exactly one definition, and a list repeated here would become a second one
# that drifts. A 9th atom added to the lib fails Assertion J immediately, with
# no edit to this file.
#
# The correspondence checked is exact string equality between an atom (outer
# parentheses stripped) and an override block's `filter =` VALUE. That is why
# the two test-scoped atoms must be authored in .config/nextest.toml
# byte-identically to their lib form.
# ===========================================================================

# ---------------------------------------------------------------------------
# _slow_timeout_blocks_for_file <file> — ONE parse, three views (the wrappers
# below). Emits one `<ceiling-seconds><TAB><filter-value><TAB><priority>` line
# per TOML table that carries BOTH a `filter` and a `slow-timeout` key. Ceiling
# is period-seconds * terminate-after. Priority is the `priority` key's raw value
# (trailing comment stripped), EMPTY when the table has none. Tables with a
# filter but no slow-timeout (the occt test-group routing block) are correctly
# omitted: they set a different SETTING and this guard is about ceilings.
#
# Priority is the LAST column so an empty one survives bash `read`: tab is IFS
# whitespace, so an empty MIDDLE column would collapse into its neighbours and
# shift every field after it.
#
# BLOCK-BUFFERED AND QUOTE-AGNOSTIC, deliberately. The first form of this parse
# walked line-by-line and only saw a block whose `slow-timeout` line came AFTER
# its `filter` line, with the value single-quoted. TOML imposes no key order and
# permits either quote character, so an override authored the other way round —
# or with "double quotes" — was INVISIBLE here. That mattered asymmetrically:
# Assertion J failed CLOSED on it (no block found => `<no block>` => red), but
# Assertion K's total classification failed OPEN, silently absorbing exactly the
# unclassified newcomer it exists to catch. Buffering the whole table and reading
# both keys out of it regardless of order closes that.
#
# `/^\[/` (any table header, not just `^\[\[`) terminates a block: a following
# `[profile.X]` must not let one table's filter pair with a later table's
# slow-timeout.
# ---------------------------------------------------------------------------
_slow_timeout_blocks_for_file() {
    local file="$1"
    awk '
        function emit(   pseg, tseg, period, term) {
            if (fil != "" && sto != "") {
                period = 0; term = 0
                if (match(sto, /period[[:space:]]*=[[:space:]]*"[0-9]+s"/)) {
                    pseg = substr(sto, RSTART, RLENGTH)
                    match(pseg, /[0-9]+/)
                    period = substr(pseg, RSTART, RLENGTH) + 0
                }
                if (match(sto, /terminate-after[[:space:]]*=[[:space:]]*[0-9]+/)) {
                    tseg = substr(sto, RSTART, RLENGTH)
                    match(tseg, /[0-9]+$/)
                    term = substr(tseg, RSTART, RLENGTH) + 0
                }
                printf "%d\t%s\t%s\n", period * term, fil, pri
            }
            fil = ""; sto = ""; pri = ""
        }
        /^\[/ { emit() }
        $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
            s = $0
            sub(/^[[:space:]]*filter[[:space:]]*=[[:space:]]*/, "", s)
            qc = substr(s, 1, 1)
            if (qc == "\047" || qc == "\"") {
                rest = substr(s, 2)
                i = index(rest, qc)
                if (i > 0) {
                    val = substr(rest, 1, i - 1)
                    gsub(/[[:space:]]+/, " ", val)
                    sub(/^ /, "", val)
                    sub(/ $/, "", val)
                    fil = val
                }
            }
        }
        $0 ~ "^[[:space:]]*slow-timeout[[:space:]]*=" { sto = $0 }
        $0 ~ "^[[:space:]]*priority[[:space:]]*=" {
            p = $0
            sub(/^[[:space:]]*priority[[:space:]]*=[[:space:]]*/, "", p)
            sub(/[[:space:]]*(#.*)?$/, "", p)
            gsub(/[[:space:]]+/, " ", p)
            pri = p
        }
        END { emit() }
    ' "$file"
}

# ---------------------------------------------------------------------------
# Helper (task 6485): ceiling (period-seconds * terminate-after) for the
# [[profile.default.overrides]] block whose `filter` VALUE equals <filter>
# exactly (whitespace-normalized). Keys on the whole filter value instead of
# the package+binary pair the _slow_period_for_file / _slow_terminate_for_file
# helpers above use.
#
# REQUIRED, not stylistic: the two test-scoped heavy atoms share BOTH package
# (reify-eval) AND binary (harness_fea_solver_e2e), so the package+binary
# helpers above cannot tell them apart -- they would match whichever block
# came first and silently report one ceiling for both.
# Usage: _slow_ceiling_for_filter <file> <filter-value>
# ---------------------------------------------------------------------------
_slow_ceiling_for_filter() {
    local file="$1" want="$2" ceil fil pri
    while IFS="$(printf '\t')" read -r ceil fil pri; do
        [ "$fil" = "$want" ] && { printf '%s' "$ceil"; return 0; }
    done < <(_slow_timeout_blocks_for_file "$file")
    return 0
}

# ---------------------------------------------------------------------------
# _priority_for_filter <file> <filter-value> — the `priority` of the same
# filter-keyed block, from the same parse; empty when the block has none. Keyed
# on the whole filter for the reason above: the store_validity_wider and
# reduce-shard blocks share `package(reify-eval-core) & binary(eval_core)`, so
# _priority_for_file cannot tell them apart.
# ---------------------------------------------------------------------------
_priority_for_filter() {
    local file="$1" want="$2" ceil fil pri
    while IFS="$(printf '\t')" read -r ceil fil pri; do
        [ "$fil" = "$want" ] && { printf '%s' "$pri"; return 0; }
    done < <(_slow_timeout_blocks_for_file "$file")
    return 0
}

# The heavy per-test ceiling: 2160s = 120s x 18 (task 7552; was 3240s and then
# 2520s within the same task, and 43200s before it).
# Basis, in one line: it is a multiple of the 120s period sitting inside
# `[3 x measured per-test max, binding wall MINUS start-offset budget]` for the
# tightest heavy-running role (background: [1635.6s, 2521.3s]), clearing the
# false-kill floor at 4.0x and the reachability bound by 361s.
# The `0.9 x wall` rule this constant carried for one commit is SUPERSEDED: it
# subtracted a fixed 10% where the quantity that actually has to be subtracted is
# the time the pass takes to reach the test, which is not a fraction of the wall
# and is measured, not assumed.
# NOT THE TOP OF THE WINDOW, deliberately. 2520s — the largest step the bound
# allows — was landed first and left 1.3s of slack against the start-offset
# budget (START_OFFSET_BUDGET_SECONDS in tests/infra/test_verify_role_policy.py),
# which is a max over two WARM-target runs on one host and so under-measures the
# build term a cold lane pays. Sitting one step lower keeps
# ~33% margin over that budget while spending only false-kill margin that was
# already ~4x. Derivation, the measurement it rests on and the alternatives
# rejected for it are normative in docs/prds/offline-deep-test-lane.md DA6 — do
# not restate them here.
HEAVY_CEILING_SECONDS=2160

# ---------------------------------------------------------------------------
# Parse the heavy atoms out of the single source of truth. Split the
# or-joined expression on its top-level ' | ' joiner and strip each atom's
# outer parentheses, yielding exactly the filter strings the override blocks
# must carry. (test_heavy_filter_atoms.sh's parser deliberately stops at the
# `package(X) & binary(Y)` PREFIX; here the WHOLE atom text is needed,
# including a trailing `& test(...)` clause, because that whole text is what
# an override block's filter value has to equal.)
# ---------------------------------------------------------------------------
# shellcheck source=scripts/heavy-test-filter-lib.sh
source "$REPO_ROOT/scripts/heavy-test-filter-lib.sh"

HEAVY_ATOMS=()
while IFS= read -r _atom; do
    [ -n "$_atom" ] && HEAVY_ATOMS+=("$_atom")
done < <(printf '%s\n' "${REIFY_HEAVY_NEXTEST_FILTER:-}" \
            | sed 's/ | /\n/g' \
            | sed -e 's/^(//' -e 's/)$//')

# ---------------------------------------------------------------------------
# _heavy_ceilings_ok <file> — returns 0 iff EVERY heavy atom resolves to a
# block at HEAVY_CEILING_SECONDS in <file>. Pointed at the canonical config by
# Assertion J, at a generated config by J-gen, and at deliberately-broken
# fixture copies by the non-vacuity self-check below.
# ---------------------------------------------------------------------------
_heavy_ceilings_ok() {
    local file="$1" atom got
    for atom in ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; do
        got="$(_slow_ceiling_for_filter "$file" "$atom")"
        [ "${got:-}" = "$HEAVY_CEILING_SECONDS" ] || return 1
    done
    return 0
}

# Negation wrapper. assert runs "$@" directly in THIS shell (test_helpers.sh's
# no-subshell idiom), so the rejection cases must be a shell function too --
# a `bash -c '! ...'` child would not inherit _heavy_ceilings_ok or HEAVY_ATOMS
# and would fail for the wrong reason, making the self-check meaningless.
_heavy_ceilings_reject() { ! _heavy_ceilings_ok "$1"; }

echo ""
echo "--- Assertion J (task 6485): every heavy-filter atom has a ${HEAVY_CEILING_SECONDS}s heavy-tier override block ---"

# Non-vacuity floor for the PARSE itself. Deliberately '>= 1', not '== 8': a
# 9th atom added to the lib must fail in the per-atom checks below (naming the
# offender), never here with an unhelpful count mismatch.
echo "    (parsed ${#HEAVY_ATOMS[@]} heavy atoms from scripts/heavy-test-filter-lib.sh)"
assert "heavy-filter lib parsed into at least one atom (guard is non-vacuous)" \
    test "${#HEAVY_ATOMS[@]}" -ge 1

for _atom in ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; do
    _got="$(_slow_ceiling_for_filter "$NEXTEST_TOML" "$_atom")"
    assert "nextest.toml: heavy atom [${_atom}] has an override block at the ${HEAVY_CEILING_SECONDS}s heavy ceiling (got '${_got:-<no block>}')" \
        test "${_got:-}" = "$HEAVY_CEILING_SECONDS"
done

# ---------------------------------------------------------------------------
# Assertion J-gen (task 6485): the same ceilings survive gen-nextest-config.sh
# verbatim, asserted from ONE generate (mirrors Assertion G's
# one-generate-many-assertions pattern). The generator's two sed anchors
# (`^occt = { max-threads = N }$`, `^test-threads = ...$`) do not touch
# slow-timeout lines today; this pins that they never start to.
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion J-gen (task 6485): gen-nextest-config.sh preserves every heavy ceiling ---"

_TMP_CFG_J="$(REIFY_OCCT_NEXTEST_MAX_THREADS=24 bash "$GEN_CFG")"

for _atom in ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; do
    _gotj="$(_slow_ceiling_for_filter "$_TMP_CFG_J" "$_atom")"
    assert "gen-nextest-config.sh: heavy atom [${_atom}] still at the ${HEAVY_CEILING_SECONDS}s ceiling in the generated config (got '${_gotj:-<no block>}')" \
        test "${_gotj:-}" = "$HEAVY_CEILING_SECONDS"
done

rm -f "$_TMP_CFG_J"

# ---------------------------------------------------------------------------
# Assertion J-neg (task 6485): NON-VACUITY SELF-CHECK. A completeness guard
# that is green on arrival proves nothing unless it is also shown to go RED on
# the drift it exists to catch. Each fixture below is a copy of the real
# nextest.toml broken in one specific way; _heavy_ceilings_ok must reject all
# three. Follows assert_guard_rejects in tests/infra/test_verify_offline_partition.sh.
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion J-neg (task 6485): the heavy-ceiling checker REJECTS each seeded drift ---"

_J_FIX="$(mktemp -d)"
_FIRST_ATOM="${HEAVY_ATOMS[0]}"

# (i) the first heavy atom's whole override block deleted.
awk -v want="$_FIRST_ATOM" -v q="'" '
    function flush(   i) {
        if (!drop) { for (i = 1; i <= n; i++) print b[i] }
        n = 0; drop = 0
    }
    /^\[\[/ { flush() }
    { b[++n] = $0 }
    $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
        if (match($0, q "[^" q "]*" q)) {
            val = substr($0, RSTART + 1, RLENGTH - 2)
            if (val == want) drop = 1
        }
    }
    END { flush() }
' "$NEXTEST_TOML" > "$_J_FIX/deleted.toml"

# (ii) the first heavy atom's block left at the old terminate-after = 15.
awk -v want="$_FIRST_ATOM" -v q="'" '
    /^\[\[/ { hit = 0 }
    $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
        hit = 0
        if (match($0, q "[^" q "]*" q)) {
            val = substr($0, RSTART + 1, RLENGTH - 2)
            if (val == want) hit = 1
        }
    }
    hit && /^[[:space:]]*slow-timeout[[:space:]]*=/ {
        sub(/terminate-after[[:space:]]*=[[:space:]]*[0-9]+/, "terminate-after = 15")
        hit = 0
    }
    { print }
' "$NEXTEST_TOML" > "$_J_FIX/stale.toml"

# (iii) the first heavy atom's filter VALUE typo'd so it no longer equals the
# lib atom (the silent-drift shape: nextest still parses the file happily).
sed "s|${_FIRST_ATOM}|&_typo|" "$NEXTEST_TOML" > "$_J_FIX/typo.toml"

assert "J-neg (i): checker REJECTS a nextest.toml with a heavy atom's override block deleted" \
    _heavy_ceilings_reject "$_J_FIX/deleted.toml"

assert "J-neg (ii): checker REJECTS a nextest.toml with a heavy block left at the old terminate-after = 15" \
    _heavy_ceilings_reject "$_J_FIX/stale.toml"

assert "J-neg (iii): checker REJECTS a nextest.toml with a heavy block's filter value typo'd out of correspondence" \
    _heavy_ceilings_reject "$_J_FIX/typo.toml"

# Positive control: the SAME checker accepts the real file, so the three
# rejections above are attributable to the seeded drift and not to a checker
# that rejects everything.
assert "J-neg control: the same checker ACCEPTS the real .config/nextest.toml" \
    _heavy_ceilings_ok "$NEXTEST_TOML"

rm -rf "$_J_FIX"

# ===========================================================================
# Assertion K (task 6485): TOTAL CLASSIFICATION — no override can silently
# drift out of coverage.
#
# Assertion J above proves every HEAVY atom has a block. K proves the converse:
# every slow-timeout override block in .config/nextest.toml is accounted for by
# exactly one of two classes, so a block can neither appear nor vanish unnoticed.
#
#   heavy          — its filter is one of the atoms parsed from
#                    REIFY_HEAVY_NEXTEST_FILTER => ceiling must be HEAVY_CEILING_SECONDS.
#   gate-resident  — its filter is in GATE_RESIDENT_FILTERS below => ceiling must
#                    be GATE_RESIDENT_CEILING_SECONDS, and the block must carry a
#                    positive priority in nextest's range, so it is scheduled
#                    ahead of the default-priority bulk.
#
# Reachability of both classes' ceilings under the walls of the roles that run
# them (DA6's rule): tests/infra/test_verify_role_policy.py (task 9103), which
# reads every role's default profile, walls and heavy partition from
# `python3 -I -B scripts/verify.py --print-role-policy`.
#
# K is the one place the presence (A) and range (D2) of a gate-resident
# member's priority are checked: A to I key on package+binary, which cannot
# tell two blocks on one binary apart.
#
# A block matching NEITHER fails, telling the author to classify it.
#
# The allowlist lives HERE, in the test, and deliberately NOT as a marker in
# .config/nextest.toml. A marker in the config would let whoever adds an override
# self-classify it in the same edit — the guard would then be satisfied by
# construction and would stop guarding, which is the exact failure mode this task
# was filed against. Keeping it here means a newly added override matches neither
# class and RED-lights until a human deliberately classifies it.
# ===========================================================================

# The gate-resident tier: overrides that DO still run on the merge gate, so the
# pass-level wall really binds them.
GATE_RESIDENT_FILTERS=(
    'package(reify-eval) & binary(representation_within_assertion)'
    'package(reify-eval-core) & binary(eval_core) & test(/^sequences::reduce::tests::every_candidate_of_gate_shard_/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^snapshot_function::gate/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^trial_truth::gate/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^store_validity::gate/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^released_once::gate/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^eventually_answered::gate/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^snapshot_function::merging::tests::merging_is_sound_over_/)'
    'package(reify-eval-core) & binary(eval_core) & test(/^must_not_compile::/)'
)
# Reachability of this tier under the walls of the roles that run it (DA6's rule)
# is checked in tests/infra/test_verify_role_policy.py (task 9103).
GATE_RESIDENT_CEILING_SECONDS=1800

# ---------------------------------------------------------------------------
# _slow_timeout_filters_for_file <file> — the filter-value view of
# _slow_timeout_blocks_for_file: one line per override block that carries a
# slow-timeout key. Sharing that one parse is what keeps K's enumeration and
# J's lookup agreeing about which blocks exist; two parsers would let a block
# be visible to one and not the other, which is how K came to fail OPEN.
# ---------------------------------------------------------------------------
_slow_timeout_filters_for_file() {
    _slow_timeout_blocks_for_file "$1" | cut -f2
}

# _in_list <needle> [item...] — exact string membership.
_in_list() {
    local needle="$1"; shift
    local x
    for x in "$@"; do
        [ "$x" = "$needle" ] && return 0
    done
    return 1
}

# _binary_has_no_slow_override <file> <binary> — returns 0 iff NO slow-timeout
# block's filter names binary(<binary>). A substring match over the shared parse,
# so a narrower test-scoped re-add (`... & test(...)`) is caught too.
_binary_has_no_slow_override() {
    local f
    while IFS= read -r f; do
        [[ "$f" == *"binary($2)"* ]] && return 1
    done < <(_slow_timeout_filters_for_file "$1")
    return 0
}

_binary_slow_override_reject() { ! _binary_has_no_slow_override "$1" "$2"; }

# _gate_resident_priority_ok <priority> — present and in nextest's range (D2's
# check), and positive, so the block is scheduled ahead of the default-priority
# bulk and its start offset stays inside the budget (DA6). Positive, because
# nextest's default is 0: `priority = 0` is the unprioritised shape spelled out.
_gate_resident_priority_ok() {
    _check_priority_range gate-resident "${1:-}" && [ "$1" -gt 0 ]
}

# _test_clause_path <filter> — the `::` path inside the filter's
# `test(/^<path>/)` clause, or nothing if it has no clause of that plain shape.
_test_clause_path() {
    sed -nE 's#.*test\(/\^([A-Za-z0-9_:]+)/\).*#\1#p' <<<"$1"
}

# The one parser of `mod` declarations: the resolver and the K-walks guard both
# go through these, so they cannot disagree about which modules exist.
# _MOD_VIS — the visibility a declaration may carry (`pub`, `pub(crate)`, ...).
_MOD_VIS='(pub(\([^)]*\))?[[:space:]]+)?'

# _resolve_mod <file> <dir> <m> — prints the file module <m>, declared in
# <file>, lives in: `mod <m>;` => <dir>/<m>.rs, else <dir>/<m>/mod.rs; an inline
# `mod <m> {` => <file> itself. Fails if <file> declares no module <m>. <dir> is
# the directory <file>'s child modules live in.
_resolve_mod() {
    local file="$1" dir="$2" m="$3"
    if grep -qE "^[[:space:]]*${_MOD_VIS}mod[[:space:]]+${m}[[:space:]]*;" "$file"; then
        if [ -f "$dir/$m.rs" ]; then printf '%s\n' "$dir/$m.rs"
        elif [ -f "$dir/$m/mod.rs" ]; then printf '%s\n' "$dir/$m/mod.rs"
        else return 1
        fi
    elif grep -qE "^[[:space:]]*${_MOD_VIS}mod[[:space:]]+${m}[[:space:]]*\{" "$file"; then
        printf '%s\n' "$file"
    else
        return 1
    fi
}

# _declared_mods <file> — the name of every module <file> declares, `mod x;` or
# inline `mod x {`, one per line, deduplicated.
_declared_mods() {
    sed -nE "s/^[[:space:]]*${_MOD_VIS}mod[[:space:]]+([A-Za-z0-9_]+)[[:space:]]*[;{].*/\\3/p" "$1" | sort -u
}

# _code_carries_test <file> <childdir> — the one definition of "a module's code
# carries a `#[test]`": <file>, the file the module resolves to (the enclosing
# file for an inline module), or any .rs under <childdir>, where its child
# modules live (`x.rs` + `x/`, or `x/mod.rs`). A module whose tests sit only in
# its children counts. The resolver's module-only and name-prefix paths and the
# K-walks enumeration all go through it, so they cannot disagree on a layout.
_code_carries_test() {
    grep -qE '^[[:space:]]*#\[test\]' "$1" && return 0
    [ -d "$2" ] && grep -rqE --include='*.rs' '^[[:space:]]*#\[test\]' "$2"
}

# _mod_carries_test <file> <dir> <m> — true iff module <m>, declared in <file>,
# resolves and its code carries a `#[test]` (_code_carries_test, children under
# <dir>/<m>/).
_mod_carries_test() {
    local f
    f="$(_resolve_mod "$1" "$2" "$3")" || return 1
    _code_carries_test "$f" "$2/$3"
}

# _filter_pkg / _filter_bin <filter> — the package() / binary() name a filter
# names, or nothing.
_filter_pkg() { sed -nE 's#.*package\(([A-Za-z0-9_-]+)\).*#\1#p' <<<"$1"; }
_filter_bin() { sed -nE 's#.*binary\(([A-Za-z0-9_-]+)\).*#\1#p' <<<"$1"; }

# _bin_root_file <root> <pkg> <bin> — prints the crate-root file of integration
# test binary <bin>: tests/<bin>/main.rs, else tests/<bin>.rs. Its directory is
# where its top-level modules live.
_bin_root_file() {
    local d="$1/crates/$2/tests"
    if [ -f "$d/$3/main.rs" ]; then printf '%s\n' "$d/$3/main.rs"
    elif [ -f "$d/$3.rs" ]; then printf '%s\n' "$d/$3.rs"
    else return 1
    fi
}

# _test_clause_resolves <filter> — true iff the filter's `test(/^<path>/)`
# clause names real code, so nextest is not silently matching zero tests. Each
# module segment of <path> must be declared in the file the previous segment
# resolved to: `mod <seg>;` (then <seg>.rs or <seg>/mod.rs) or an inline
# `mod <seg> {`. The file the last module lands in must DEFINE a test whose name
# starts with the final segment, as a `fn` or a macro arm (`<n> => <name>`, the
# shape of reduce.rs's gate_shards!), or DECLARE a module whose name starts with
# it and whose code carries a `#[test]` (a module-name prefix such as
# `test(/^a::gate/)`, task 12055). A module-only path (`test(/^a::b::/)`) must
# name a module whose code carries a `#[test]`. "Code carries" is
# _code_carries_test, shared with K-walks. A filter without a test() clause
# passes; one whose clause is not a plain `::` path, or is a bare `::`, fails
# closed. Not proved: that the definition sits inside the inline module's braces.
_test_clause_resolves() {
    local filter="$1" path pkg bin dir file seg mods prefix m
    local -a segs=()
    [[ "$filter" == *'test('* ]] || return 0
    path="$(_test_clause_path "$filter")"
    pkg="$(_filter_pkg "$filter")"
    bin="$(_filter_bin "$filter")"
    [ -n "$path" ] && [ -n "$pkg" ] && [ -n "$bin" ] || return 1
    file="$(_bin_root_file "$REPO_ROOT" "$pkg" "$bin")" || return 1
    dir="${file%/*}"
    case "$path" in
        *::)  mods="${path%::}";  prefix="" ;;
        *::*) mods="${path%::*}"; prefix="${path##*::}" ;;
        *)    mods="";            prefix="$path" ;;
    esac
    IFS=: read -r -a segs <<<"${mods//::/:}"
    for seg in ${segs+"${segs[@]}"}; do
        file="$(_resolve_mod "$file" "$dir" "$seg")" || return 1
        dir="$dir/$seg"
    done
    if [ -z "$prefix" ]; then
        [ -n "$mods" ] && _code_carries_test "$file" "$dir"
        return
    fi
    grep -qE "^[[:space:]]*([0-9]+[[:space:]]*=>|(pub[[:space:]]+)?(async[[:space:]]+)?fn)[[:space:]]+${prefix}" "$file" && return 0
    while IFS= read -r m; do
        [[ "$m" == "$prefix"* ]] && _mod_carries_test "$file" "$dir" "$m" && return 0
    done < <(_declared_mods "$file")
    return 1
}

_test_clause_rejects() { ! _test_clause_resolves "$1"; }

# ---------------------------------------------------------------------------
# K-walks (task 12055): the gate-resident tier holds a binary's gate walks by
# FAMILY. A gate-walk module is a module named gate* that a top-level module F of
# the binary declares, and whose code carries a #[test]; it is read from the
# source tree through the same mod parser as _test_clause_resolves, never by
# listing a built binary (this member is compile-free). Why: DA6 of
# docs/prds/offline-deep-test-lane.md.
# ---------------------------------------------------------------------------

# _gate_walk_modules <root> <pkg> <bin> — prints `F::M`, one per gate-walk module.
_gate_walk_modules() {
    local file dir fam ffile m
    file="$(_bin_root_file "$1" "$2" "$3")" || return 0
    dir="${file%/*}"
    while IFS= read -r fam; do
        ffile="$(_resolve_mod "$file" "$dir" "$fam")" || continue
        while IFS= read -r m; do
            [[ "$m" == gate* ]] && _mod_carries_test "$ffile" "$dir/$fam" "$m" && printf '%s::%s\n' "$fam" "$m"
        done < <(_declared_mods "$ffile")
    done < <(_declared_mods "$file")
    return 0
}

# _gate_walk_covered_by <pkg> <bin> <F::M> <filter>... — true iff some filter
# names package(<pkg>) and binary(<bin>) and its test() path P makes `F::M::`
# start with P. A test-name-scoped filter (the reduce shards) never covers one.
_gate_walk_covered_by() {
    local pkg="$1" bin="$2" mod="$3" f p
    shift 3
    for f in "$@"; do
        [ "$(_filter_pkg "$f")" = "$pkg" ] && [ "$(_filter_bin "$f")" = "$bin" ] || continue
        p="$(_test_clause_path "$f")"
        [ -n "$p" ] && [[ "$mod::" == "$p"* ]] && return 0
    done
    return 1
}

# _gate_walks_uncovered <root> <pkg> <bin> <filter>... — prints each gate-walk
# module no given filter covers.
_gate_walks_uncovered() {
    local root="$1" pkg="$2" bin="$3" mod
    shift 3
    while IFS= read -r mod; do
        _gate_walk_covered_by "$pkg" "$bin" "$mod" "$@" || printf '%s\n' "$mod"
    done < <(_gate_walk_modules "$root" "$pkg" "$bin")
    return 0
}

# _gate_walks_covered <root> <pkg> <bin> <filter>... — true iff the binary has
# at least one gate-walk module (an empty enumeration is not coverage) and every
# one is covered.
_gate_walks_covered() {
    [ -n "$(_gate_walk_modules "$1" "$2" "$3")" ] && [ -z "$(_gate_walks_uncovered "$@")" ]
}

_gate_walks_reject() { ! _gate_walks_covered "$@"; }

# ---------------------------------------------------------------------------
# _classify_overrides_ok <file> — returns 0 iff EVERY slow-timeout override in
# <file> classifies as heavy or gate-resident at its class's required ceiling
# (a gate-resident one also carrying a positive priority), AND
# every GATE_RESIDENT_FILTERS entry is actually present (so deleting an
# allowlisted block fails too, not just adding an unclassified one).
# The boolean form exists so the non-vacuity self-check below can point the very
# same checker at deliberately-broken fixtures.
# ---------------------------------------------------------------------------
_classify_overrides_ok() {
    local file="$1" f got
    local -a seen=()
    while IFS= read -r f; do
        [ -n "$f" ] || continue
        got="$(_slow_ceiling_for_filter "$file" "$f")"
        if _in_list "$f" ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; then
            [ "${got:-}" = "$HEAVY_CEILING_SECONDS" ] || return 1
        elif _in_list "$f" ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; then
            [ "${got:-}" = "$GATE_RESIDENT_CEILING_SECONDS" ] || return 1
            _gate_resident_priority_ok "$(_priority_for_filter "$file" "$f")" || return 1
        else
            return 1
        fi
        seen+=("$f")
    done < <(_slow_timeout_filters_for_file "$file")
    for f in ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; do
        _in_list "$f" ${seen+"${seen[@]}"} || return 1
    done
    return 0
}

_classify_overrides_reject() { ! _classify_overrides_ok "$1"; }

echo ""
echo "--- Assertion K (task 6485): every slow-timeout override classifies as heavy or gate-resident ---"

_K_SEEN=()
while IFS= read -r _f; do
    [ -n "$_f" ] || continue
    _kgot="$(_slow_ceiling_for_filter "$NEXTEST_TOML" "$_f")"
    if _in_list "$_f" ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; then
        assert "K: [${_f}] classified HEAVY — ceiling is ${HEAVY_CEILING_SECONDS}s (got '${_kgot:-<none>}')" \
            test "${_kgot:-}" = "$HEAVY_CEILING_SECONDS"
    elif _in_list "$_f" ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; then
        _kpri="$(_priority_for_filter "$NEXTEST_TOML" "$_f")"
        assert "K: [${_f}] classified GATE-RESIDENT — ceiling is ${GATE_RESIDENT_CEILING_SECONDS}s (got '${_kgot:-<none>}')" \
            test "${_kgot:-}" = "$GATE_RESIDENT_CEILING_SECONDS"
        assert "K: [${_f}] gate-resident block carries a positive LPT priority in nextest's -100..100 range (got '${_kpri:-<none>}'), so it starts ahead of the default-priority bulk and its start offset stays inside the budget (DA6)" \
            _gate_resident_priority_ok "${_kpri:-}"
        assert "K: [${_f}] filter's test() clause, if any, resolves to real code: each module of its path is declared, and the file the path lands in defines a test (fn or macro arm) named with its final segment (or a module of that name prefix whose code carries a #[test]), or, for a module-only path, names a module whose code carries a #[test], so the block is not a silent no-op" \
            _test_clause_resolves "$_f"
    else
        assert "K: [${_f}] is UNCLASSIFIED — add it to the heavy filterset (scripts/heavy-test-filter-lib.sh) or, if it really does still run on the merge gate, to GATE_RESIDENT_FILTERS in this test. Classify it deliberately; do not widen the guard." \
            false
    fi
    _K_SEEN+=("$_f")
done < <(_slow_timeout_filters_for_file "$NEXTEST_TOML")

# PARTITION, reverse direction: every allowlist entry must actually be in the
# file, so DELETING a gate-resident block fails here too.
for _g in ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; do
    assert "K: gate-resident allowlist entry [${_g}] is present in .config/nextest.toml (a deleted block fails here)" \
        _in_list "$_g" ${_K_SEEN+"${_K_SEEN[@]}"}
done

# Named rather than left to UNCLASSIFIED: this also reds on a block re-added AND
# re-allowlisted, and its message points at the measurements behind the retirement.
assert "K: solve_elastic_static_body_e2e carries NO slow-timeout override — the [profile.default] ceiling (${DEFAULT_SECONDS:-?}s) governs it (task 9910 retired task 7339's contention-headroom block on post-9858 measurements; evidence: docs/notes/elastic-body-e2e-solver-threading-measurement.md)" \
    _binary_has_no_slow_override "$NEXTEST_TOML" solve_elastic_static_body_e2e

assert "K: the two classes PARTITION the file — every enumerated slow-timeout override is consumed by exactly one class" \
    _classify_overrides_ok "$NEXTEST_TOML"

# K-walks (task 12055): no file split can drop an eval_core gate walk out of the
# gate-resident tier. One assert per module, so a RED names it.
echo ""
echo "--- Assertion K-walks (task 12055): every eval_core gate-walk module is covered by a gate-resident filter ---"
_KW_MODS=()
while IFS= read -r _m; do
    [ -n "$_m" ] && _KW_MODS+=("$_m")
done < <(_gate_walk_modules "$REPO_ROOT" reify-eval-core eval_core)

assert "K-walks: the source tree enumerates at least one eval_core gate-walk module (got ${#_KW_MODS[@]}: ${_KW_MODS[*]:-<none>}), so the per-module checks below are not vacuous" \
    test "${#_KW_MODS[@]}" -gt 0

for _m in ${_KW_MODS+"${_KW_MODS[@]}"}; do
    assert "K-walks: eval_core gate-walk module [${_m}] is covered by a gate-resident filter — if not, give its family a module-name-prefix block, test(/^${_m%%::*}::gate/), in .config/nextest.toml and GATE_RESIDENT_FILTERS (DA6, docs/prds/offline-deep-test-lane.md)" \
        _gate_walk_covered_by reify-eval-core eval_core "$_m" ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}
done

# ---------------------------------------------------------------------------
# K-tier: the two tiers must stay ORDERED — every heavy ceiling strictly exceeds
# every gate-resident ceiling. Both operands are read out of .config/nextest.toml
# through _slow_ceiling_for_filter, never from this script's own constants, which
# would be a literal compared against itself.
#
# NEWLY LOAD-BEARING (task 7552). Until this task the two tiers were 24x apart
# (43200s vs 1800s) and could not plausibly collide, so nothing asserted the
# order. At 2160s they are within 1.2x, and the next re-tune in either direction
# could flatten `heavy` into `gate-resident` — or invert them — while every other
# assertion here stayed green, because K classifies by FILTER and each tier's
# value is only ever compared against its own class.
# ---------------------------------------------------------------------------
_MIN_HEAVY_CEIL=""
for _a in ${HEAVY_ATOMS+"${HEAVY_ATOMS[@]}"}; do
    _c="$(_slow_ceiling_for_filter "$NEXTEST_TOML" "$_a")"
    [ -n "$_c" ] || continue
    if [ -z "$_MIN_HEAVY_CEIL" ] || [ "$_c" -lt "$_MIN_HEAVY_CEIL" ]; then _MIN_HEAVY_CEIL="$_c"; fi
done
_MAX_GR_CEIL=""
for _g in ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; do
    _c="$(_slow_ceiling_for_filter "$NEXTEST_TOML" "$_g")"
    [ -n "$_c" ] || continue
    if [ -z "$_MAX_GR_CEIL" ] || [ "$_c" -gt "$_MAX_GR_CEIL" ]; then _MAX_GR_CEIL="$_c"; fi
done

assert "K-tier: both tier ceilings extracted from .config/nextest.toml (heavy min '${_MIN_HEAVY_CEIL:-<none>}', gate-resident max '${_MAX_GR_CEIL:-<none>}') — the ordering below compares two file-derived numbers" \
    bash -c '[ -n "$1" ] && [ -n "$2" ]' _ "${_MIN_HEAVY_CEIL:-}" "${_MAX_GR_CEIL:-}"

assert "K-tier: the smallest HEAVY ceiling (${_MIN_HEAVY_CEIL:-?}s) strictly exceeds the largest GATE-RESIDENT ceiling (${_MAX_GR_CEIL:-?}s) — heavy must remain a strictly higher tier, not merely a differently-named one" \
    test "${_MIN_HEAVY_CEIL:-0}" -gt "${_MAX_GR_CEIL:-0}"

# ---------------------------------------------------------------------------
# Assertion K NON-VACUITY SELF-CHECK. K is green on arrival, which
# proves nothing on its own: a checker that accepts everything would look
# identical. Each fixture below breaks exactly one thing and the corresponding
# checker must REJECT it. Each fixture is also asserted to DIFFER from its
# source, so a seed whose anchor stopped matching fails loudly instead of
# quietly testing the unmodified file.
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertion K non-vacuity: the checkers REJECT each seeded drift ---"

# _files_differ <a> <b> — non-vacuity of a seeded fixture: a sed/awk anchor that
# stopped matching would otherwise produce a copy identical to the original and
# a rejection test that silently tests nothing.
_files_differ() { ! cmp -s "$1" "$2"; }

_KL_FIX="$(mktemp -d)"
_GR_FIRST="${GATE_RESIDENT_FILTERS[0]}"

# (i) an EXTRA override block, belonging to neither class.
cp "$NEXTEST_TOML" "$_KL_FIX/extra.toml"
cat >> "$_KL_FIX/extra.toml" <<'EXTRA'

[[profile.default.overrides]]
filter = 'package(reify-eval) & binary(some_unclassified_newcomer)'
slow-timeout = { period = "120s", terminate-after = 99 }
EXTRA

# (ii) a gate-resident block bumped to the heavy ceiling (the silent-promotion
#      shape: it would then run on the gate carrying the heavy tier's ceiling).
awk -v want="$_GR_FIRST" -v q="'" -v heavy="${ST_T0A:-}" '
    /^\[\[/ { hit = 0 }
    $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
        hit = 0
        if (match($0, q "[^" q "]*" q)) {
            val = substr($0, RSTART + 1, RLENGTH - 2)
            if (val == want) hit = 1
        }
    }
    hit && /^[[:space:]]*slow-timeout[[:space:]]*=/ {
        sub(/terminate-after[[:space:]]*=[[:space:]]*[0-9]+/, "terminate-after = " heavy)
        hit = 0
    }
    { print }
' "$NEXTEST_TOML" > "$_KL_FIX/promoted.toml"

# (iii) a gate-resident block deleted entirely (the reverse-drift shape).
awk -v want="$_GR_FIRST" -v q="'" '
    function flush(   i) {
        if (!drop) { for (i = 1; i <= n; i++) print b[i] }
        n = 0; drop = 0
    }
    /^\[\[/ { flush() }
    { b[++n] = $0 }
    $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
        if (match($0, q "[^" q "]*" q)) {
            val = substr($0, RSTART + 1, RLENGTH - 2)
            if (val == want) drop = 1
        }
    }
    END { flush() }
' "$NEXTEST_TOML" > "$_KL_FIX/gr-deleted.toml"

# (ix) an unclassified override authored slow-timeout BEFORE filter. TOML imposes
#      no key order, so this is a legal way to write the (i) fixture — and the
#      line-ordered parse this file used to carry could not see it at all,
#      absorbing the newcomer silently (K failing OPEN, the one direction a
#      total-classification guard must never fail).
cp "$NEXTEST_TOML" "$_KL_FIX/reordered.toml"
cat >> "$_KL_FIX/reordered.toml" <<'REORDERED'

[[profile.default.overrides]]
slow-timeout = { period = "120s", terminate-after = 99 }
filter = 'package(reify-eval) & binary(reordered_newcomer)'
REORDERED

# (x) an unclassified override whose filter is DOUBLE-quoted. Equally legal TOML,
#     equally invisible to a parse that keys on the single-quote character.
cp "$NEXTEST_TOML" "$_KL_FIX/dquoted.toml"
cat >> "$_KL_FIX/dquoted.toml" <<'DQUOTED'

[[profile.default.overrides]]
filter = "package(reify-eval) & binary(dquoted_newcomer)"
slow-timeout = { period = "120s", terminate-after = 99 }
DQUOTED

# (xii) task 7339's retired solve_elastic_static_body_e2e block, re-added verbatim.
cp "$NEXTEST_TOML" "$_KL_FIX/retired-readded.toml"
cat >> "$_KL_FIX/retired-readded.toml" <<'RETIRED_READDED'

[[profile.default.overrides]]
filter = 'package(reify-eval) & binary(solve_elastic_static_body_e2e)'
slow-timeout = { period = "120s", terminate-after = 15 }
RETIRED_READDED

# (xiii) the same retired override re-added NARROWER, scoped to a test subset.
cp "$NEXTEST_TOML" "$_KL_FIX/retired-test-scoped.toml"
cat >> "$_KL_FIX/retired-test-scoped.toml" <<'RETIRED_TEST_SCOPED'

[[profile.default.overrides]]
filter = 'package(reify-eval) & binary(solve_elastic_static_body_e2e) & test(/^non_prismatic_/)'
slow-timeout = { period = "120s", terminate-after = 15 }
RETIRED_TEST_SCOPED

# _seed_gr_priority <out> [<value>] — copies .config/nextest.toml to <out> with
# the _GR_FIRST block's `priority` line rewritten to `priority = <value>`, or
# dropped when no value is given. Same filter-keyed block buffering as (iii).
_seed_gr_priority() {
    local drop=0
    [ "$#" -ge 2 ] || drop=1
    awk -v want="$_GR_FIRST" -v q="'" -v drop="$drop" -v value="${2:-}" '
        function flush(   i) {
            for (i = 1; i <= n; i++) {
                if (hit && b[i] ~ /^[[:space:]]*priority[[:space:]]*=/) {
                    if (!drop) print "priority = " value
                } else print b[i]
            }
            n = 0; hit = 0
        }
        /^\[\[/ { flush() }
        { b[++n] = $0 }
        $0 ~ "^[[:space:]]*filter[[:space:]]*=" {
            if (match($0, q "[^" q "]*" q)) {
                val = substr($0, RSTART + 1, RLENGTH - 2)
                if (val == want) hit = 1
            }
        }
        END { flush() }
    ' "$NEXTEST_TOML" > "$1"
}

# (xiv) a gate-resident block with its `priority` line dropped: the block would
#       then start wherever nextest's default order put it, so its start offset
#       is no longer the first-wave offset the budget covers (task 11244).
_seed_gr_priority "$_KL_FIX/gr-no-priority.toml"

# (xvi) the same block with its priority rewritten to a value that is IN
#       nextest's range but not positive: 0 is nextest's default, so it is
#       (xiv)'s unprioritised shape spelled out, and a negative value schedules
#       the block behind the bulk. Only K's positivity conjunct catches these,
#       since D2's range check accepts both.
for _xvi in 0 -50; do
    _seed_gr_priority "$_KL_FIX/gr-priority-${_xvi}.toml" "$_xvi"
done

# _seeded_priority_in_range <file> <want> — the seeded block's priority reads
# back as <want> through K's own parse AND passes D2's range check, so a
# rejection of that file is attributable to the sign alone.
_seeded_priority_in_range() {
    local got
    got="$(_priority_for_filter "$1" "$_GR_FIRST")"
    [ "$got" = "$2" ] && _check_priority_range seeded "$got"
}

# (xvii) the first test()-scoped gate-resident filter with its test() path
#        drifted, as the shards' name or module would drift: a typo'd name
#        prefix, and the shards moved out of `mod tests`. Each must fail to
#        resolve, so K's resolution assertion is not vacuous.
_GR_TEST_SCOPED=""
for _g in ${GATE_RESIDENT_FILTERS+"${GATE_RESIDENT_FILTERS[@]}"}; do
    if [[ "$_g" == *'test(/^'*'::'* ]]; then _GR_TEST_SCOPED="$_g"; break; fi
done
_GR_TEST_PATH="$(_test_clause_path "$_GR_TEST_SCOPED")"
_GR_TEST_NAME="${_GR_TEST_PATH##*::}"
_GR_TEST_MOD="${_GR_TEST_PATH%::*}"
_GR_TYPO_NAME="${_GR_TEST_SCOPED/"::${_GR_TEST_NAME}/"/"::x${_GR_TEST_NAME}/"}"
_GR_MOVED_MOD="${_GR_TEST_SCOPED/"/^${_GR_TEST_MOD}::"/"/^${_GR_TEST_MOD}_moved::"}"

assert "K-neg (i): classifier REJECTS an EXTRA override belonging to neither class (a new override must be classified, not absorbed)" \
    _classify_overrides_reject "$_KL_FIX/extra.toml"

assert "K-neg (ii): classifier REJECTS a gate-resident block silently promoted to the ${HEAVY_CEILING_SECONDS}s heavy ceiling" \
    _classify_overrides_reject "$_KL_FIX/promoted.toml"

assert "K-neg (iii): classifier REJECTS a nextest.toml with an allowlisted gate-resident block deleted" \
    _classify_overrides_reject "$_KL_FIX/gr-deleted.toml"

assert "K-neg (ix) fixture is non-vacuous — the reordered-keys seed really changed .config/nextest.toml" \
    _files_differ "$NEXTEST_TOML" "$_KL_FIX/reordered.toml"

assert "K-neg (ix): classifier REJECTS an unclassified override authored slow-timeout BEFORE filter (TOML fixes no key order, so the parse must not either)" \
    _classify_overrides_reject "$_KL_FIX/reordered.toml"

assert "K-neg (x) fixture is non-vacuous — the double-quoted-filter seed really changed .config/nextest.toml" \
    _files_differ "$NEXTEST_TOML" "$_KL_FIX/dquoted.toml"

assert "K-neg (x): classifier REJECTS an unclassified override whose filter is double-quoted (both TOML quote characters must be seen)" \
    _classify_overrides_reject "$_KL_FIX/dquoted.toml"

assert "K-neg (xii) fixture is non-vacuous — the retired-block re-add seed really changed .config/nextest.toml" \
    _files_differ "$NEXTEST_TOML" "$_KL_FIX/retired-readded.toml"

assert "K-neg (xii): the no-override check REJECTS a re-added binary-scoped solve_elastic_static_body_e2e block" \
    _binary_slow_override_reject "$_KL_FIX/retired-readded.toml" solve_elastic_static_body_e2e

assert "K-neg (xiii) fixture is non-vacuous — the test-scoped re-add seed really changed .config/nextest.toml" \
    _files_differ "$NEXTEST_TOML" "$_KL_FIX/retired-test-scoped.toml"

assert "K-neg (xiii): the no-override check REJECTS a re-added test-scoped solve_elastic_static_body_e2e block" \
    _binary_slow_override_reject "$_KL_FIX/retired-test-scoped.toml" solve_elastic_static_body_e2e

assert "K-neg (xiv) fixture is non-vacuous — the dropped-priority seed really changed .config/nextest.toml" \
    _files_differ "$NEXTEST_TOML" "$_KL_FIX/gr-no-priority.toml"

assert "K-neg (xiv): classifier REJECTS a gate-resident block [${_GR_FIRST}] with its priority line dropped (an unprioritised gate-resident member's start offset is unbounded)" \
    _classify_overrides_reject "$_KL_FIX/gr-no-priority.toml"

for _xvi in 0 -50; do
    _xvi_file="$_KL_FIX/gr-priority-${_xvi}.toml"
    assert "K-neg (xvi) fixture is non-vacuous — the priority = ${_xvi} seed really changed .config/nextest.toml" \
        _files_differ "$NEXTEST_TOML" "$_xvi_file"
    assert "K-neg (xvi) witness: the seeded priority reads back as ${_xvi} through K's parse and is IN nextest's range, so only the positivity conjunct can reject it" \
        _seeded_priority_in_range "$_xvi_file" "$_xvi"
    assert "K-neg (xvi): classifier REJECTS a gate-resident block [${_GR_FIRST}] at priority = ${_xvi} (0 is nextest's default, the unprioritised shape spelled out; a negative value runs behind the bulk)" \
        _classify_overrides_reject "$_xvi_file"
done

assert "K-neg (xvii) setup: a test()-scoped gate-resident filter was found and both drifted copies differ from it (got '${_GR_TEST_SCOPED:-<none>}')" \
    bash -c '[ -n "$1" ] && [ "$1" != "$2" ] && [ "$1" != "$3" ]' _ "$_GR_TEST_SCOPED" "$_GR_TYPO_NAME" "$_GR_MOVED_MOD"

assert "K-neg (xvii) control: the real test()-scoped gate-resident filter resolves" \
    _test_clause_resolves "$_GR_TEST_SCOPED"

assert "K-neg (xvii): a typo'd test-name prefix does NOT resolve [${_GR_TYPO_NAME}]" \
    _test_clause_rejects "$_GR_TYPO_NAME"

assert "K-neg (xvii): the tests moved to another module do NOT resolve [${_GR_MOVED_MOD}]" \
    _test_clause_rejects "$_GR_MOVED_MOD"

# (xviii) a module-only path (`test(/^a::b::/)`) whose module is declared but
#         defines no test. Hermetic: a fixture crate tree under $_KL_FIX, with
#         REPO_ROOT overridden in a subshell only.
_KL_CLAUSE_BIN="$_KL_FIX/clause-root/crates/fixture-pkg/tests/fixture_bin"
mkdir -p "$_KL_CLAUSE_BIN"
printf 'mod with_tests;\nmod without_tests;\n' > "$_KL_CLAUSE_BIN/main.rs"
printf '#[test]\nfn a_case() {}\n' > "$_KL_CLAUSE_BIN/with_tests.rs"
printf 'fn helper() {}\n' > "$_KL_CLAUSE_BIN/without_tests.rs"

# _test_clause_resolves_under <root> <filter> — _test_clause_resolves against
# the source tree at <root>, leaving the real REPO_ROOT untouched.
_test_clause_resolves_under() { ( REPO_ROOT="$1"; _test_clause_resolves "$2" ); }
_test_clause_rejects_under() { ! _test_clause_resolves_under "$1" "$2"; }

assert "K-neg (xviii) setup: the fixture crate's with_tests.rs and without_tests.rs both exist" \
    test -f "$_KL_CLAUSE_BIN/with_tests.rs" -a -f "$_KL_CLAUSE_BIN/without_tests.rs"

assert "K-neg (xviii) control: a module-only path landing in a file with a #[test] resolves" \
    _test_clause_resolves_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^with_tests::/)'

assert "K-neg (xviii): a module-only path landing in a file that defines no test does NOT resolve" \
    _test_clause_rejects_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^without_tests::/)'

assert "K-neg (xviii): a bare :: path names no module and does NOT resolve, though the binary's child modules carry a #[test] [test(/^::/)]" \
    _test_clause_rejects_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^::/)'

# (xix) a final segment that is a MODULE-NAME PREFIX (`test(/^a::gate/)`, no
#       trailing `::`), the shape that keeps a family's gate* modules in one tier
#       (task 12055). Same fixture crate as (xviii).
assert "K-neg (xix) control: a name prefix resolves to a declared module of that prefix that carries a #[test] [test(/^with_t/)]" \
    _test_clause_resolves_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^with_t/)'

assert "K-neg (xix): a name prefix matching only a module that carries no #[test] does NOT resolve [test(/^witho/)]" \
    _test_clause_rejects_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^witho/)'

assert "K-neg (xix): a name prefix matching no module and no test fn does NOT resolve [test(/^nomodule/)]" \
    _test_clause_rejects_under "$_KL_FIX/clause-root" 'package(fixture-pkg) & binary(fixture_bin) & test(/^nomodule/)'

# K-walks non-vacuity: the same checkers over hermetic fixture trees. fam
# declares gate and gate_more (each with a #[test]), gate_nested (its #[test]
# only in a child file, gate_nested/inner.rs), gate_quiet (gate* but no
# #[test]) and helper (a #[test] but not gate*), so each exclusion is
# attributable to its own rule. nogate-root's family declares no gate* module.
_KW_ROOT="$_KL_FIX/walks-root"
_KW_FAM="$_KW_ROOT/crates/fixture-pkg/tests/fixture_bin/fam"
mkdir -p "$_KW_FAM/gate_nested"
printf 'mod fam;\n' > "${_KW_FAM%/fam}/main.rs"
printf 'mod gate;\nmod gate_more;\nmod gate_nested;\nmod gate_quiet;\nmod helper;\n' > "$_KW_FAM/mod.rs"
printf '#[test]\nfn a_walk() {}\n' > "$_KW_FAM/gate.rs"
printf '#[test]\nfn another_walk() {}\n' > "$_KW_FAM/gate_more.rs"
printf 'mod inner;\n' > "$_KW_FAM/gate_nested.rs"
printf '#[test]\nfn a_nested_walk() {}\n' > "$_KW_FAM/gate_nested/inner.rs"
printf 'fn quiet() {}\n' > "$_KW_FAM/gate_quiet.rs"
printf '#[test]\nfn a_helper_test() {}\n' > "$_KW_FAM/helper.rs"
_KW_NOGATE_ROOT="$_KL_FIX/nogate-root"
_KW_NOGATE_BIN="$_KW_NOGATE_ROOT/crates/fixture-pkg/tests/fixture_bin"
mkdir -p "$_KW_NOGATE_BIN"
printf 'mod fam;\n' > "$_KW_NOGATE_BIN/main.rs"
printf '#[test]\nfn not_a_walk() {}\n' > "$_KW_NOGATE_BIN/fam.rs"

_KW_P='package(fixture-pkg) & binary(fixture_bin)'
_KW_FIX_MODS="$(_gate_walk_modules "$_KW_ROOT" fixture-pkg fixture_bin)"
_KW_FIX_UNCOVERED="$(_gate_walks_uncovered "$_KW_ROOT" fixture-pkg fixture_bin "$_KW_P & test(/^fam::gate::/)")"

assert "K-walks-neg setup: every seeded fixture file exists (main.rs, fam/{mod,gate,gate_more,gate_nested,gate_nested/inner,gate_quiet,helper}.rs, nogate-root's main.rs and fam.rs)" \
    test -f "${_KW_FAM%/fam}/main.rs" -a -f "$_KW_FAM/mod.rs" -a -f "$_KW_FAM/gate.rs" -a -f "$_KW_FAM/gate_more.rs" \
        -a -f "$_KW_FAM/gate_nested.rs" -a -f "$_KW_FAM/gate_nested/inner.rs" \
        -a -f "$_KW_FAM/gate_quiet.rs" -a -f "$_KW_FAM/helper.rs" -a -f "$_KW_NOGATE_BIN/main.rs" -a -f "$_KW_NOGATE_BIN/fam.rs"

assert "K-walks-neg: the enumeration demands neither gate_quiet (gate* but no #[test]) nor helper (a #[test] but not gate*), and does demand gate_nested (its #[test] only in a child file): exactly fam::gate, fam::gate_more and fam::gate_nested (got '${_KW_FIX_MODS//$'\n'/ }')" \
    test "$_KW_FIX_MODS" = $'fam::gate\nfam::gate_more\nfam::gate_nested'

assert "K-walks-neg: a ::-terminated module filter, test(/^fam::gate::/), is REJECTED — the siblings gate_more and gate_nested are outside it" \
    _gate_walks_reject "$_KW_ROOT" fixture-pkg fixture_bin "$_KW_P & test(/^fam::gate::/)"

assert "K-walks-neg: the uncovered list under test(/^fam::gate::/) names exactly fam::gate_more and fam::gate_nested (got '${_KW_FIX_UNCOVERED//$'\n'/ }')" \
    test "$_KW_FIX_UNCOVERED" = $'fam::gate_more\nfam::gate_nested'

assert "K-walks-neg control: a module-name-prefix filter, test(/^fam::gate/), covers the family and is ACCEPTED" \
    _gate_walks_covered "$_KW_ROOT" fixture-pkg fixture_bin "$_KW_P & test(/^fam::gate/)"

assert "K-walks-neg control: one ::-terminated filter per gate* module (fam::gate::, fam::gate_more::, fam::gate_nested::) is ACCEPTED" \
    _gate_walks_covered "$_KW_ROOT" fixture-pkg fixture_bin "$_KW_P & test(/^fam::gate::/)" "$_KW_P & test(/^fam::gate_more::/)" "$_KW_P & test(/^fam::gate_nested::/)"

# K's resolver must agree with K-walks on gate_nested: both the name-prefix and
# the ::-terminated module-only filter over it resolve (_code_carries_test).
assert "K-walks-neg: the resolver accepts a name prefix matching only gate_nested, whose #[test] sits only in a child file [test(/^fam::gate_n/)]" \
    _test_clause_resolves_under "$_KW_ROOT" "$_KW_P & test(/^fam::gate_n/)"

assert "K-walks-neg: the resolver accepts the module-only filter K-walks counts as covering gate_nested [test(/^fam::gate_nested::/)]" \
    _test_clause_resolves_under "$_KW_ROOT" "$_KW_P & test(/^fam::gate_nested::/)"

assert "K-walks-neg: a covering prefix filter that names a DIFFERENT binary is REJECTED (package and binary must match)" \
    _gate_walks_reject "$_KW_ROOT" fixture-pkg fixture_bin 'package(fixture-pkg) & binary(other_bin) & test(/^fam::gate/)'

assert "K-walks-neg: a covering prefix filter that names a DIFFERENT package is REJECTED (package and binary must match)" \
    _gate_walks_reject "$_KW_ROOT" fixture-pkg fixture_bin 'package(other-pkg) & binary(fixture_bin) & test(/^fam::gate/)'

assert "K-walks-neg: a binary whose families declare no gate* module is REJECTED — an empty enumeration is not coverage" \
    _gate_walks_reject "$_KW_NOGATE_ROOT" fixture-pkg fixture_bin "$_KW_P & test(/^fam::gate/)"

# Positive control: the SAME checker accepts the real file, so the rejections
# above are attributable to the seeded drift and not to a checker that rejects
# everything.
assert "K-neg control: the same classifier ACCEPTS the real .config/nextest.toml" \
    _classify_overrides_ok "$NEXTEST_TOML"

rm -rf "$_KL_FIX"

test_summary
