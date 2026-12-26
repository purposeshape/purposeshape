#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_verify_scope_infra_map.sh —
# Selective infra injection: a changed verify-pipeline artifact selects its
# scripts/verify-pipeline-infra-tests.txt glob (VS-*), every mapped row selects
# (VS-map-*), and every map glob resolves to a real tests/infra file.
#
# One of the verify-scope members: test_verify_scope.sh (staged-scope
# family), test_verify_scope_branch.sh, test_verify_scope_narrowing.sh,
# test_verify_scope_infra_map.sh and test_verify_scope_gui_vitest.sh. Each
# drives throwaway verify sandboxes with `--print-plan`; the helpers and the
# fixture contract come from tests/infra/verify_scope_fixture_lib.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

[ -f "$SCRIPT_DIR/verify_scope_fixture_lib.sh" ] || { echo "ERROR: verify_scope_fixture_lib.sh not found at $SCRIPT_DIR/verify_scope_fixture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/verify_scope_fixture_lib.sh"

trap cleanup EXIT

echo "=== verify.sh selective infra map ==="

# ===========================================================================
# VS-* scenarios: selective infra test injection (task 4523)
#
# When a task-level verify (--scope branch, NO --include-infra) detects that a
# verify-pipeline artifact listed in scripts/verify-pipeline-infra-tests.txt
# was changed, build_plan() must emit a guarded for-loop that runs the
# artifact's infra test glob via `timeout ... bash` BEFORE cargo test poles.
#
# VS-pos:      planner change -> selective loop present
# VS-coverage: glob covers both incident-named guards
# VS-neg:      non-artifact change -> no selective loop
# ===========================================================================
echo ""
echo "=== Selective infra injection (task 4523 VS-* scenarios) ==="

# FIX_VS — branch fixture for VS-pos.  make_branch_fixture now copies the map.
FIX_VS=""
make_branch_fixture FIX_VS

# ---------------------------------------------------------------------------
# Scenario VS-pos: planner change (no --include-infra) -> selective infra loop
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario VS-pos: scripts/reify_verify/plan.py changed -> selective infra loop in plan ---"
plan_for_vs_change "$FIX_VS"
assert "VS-pos: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'
assert "VS-pos: plan contains timeout+bash invocation for infra tests" \
    plan_has 'test_verify.*timeout.*bash'

# ---------------------------------------------------------------------------
# Scenario VS-coverage: glob expands to include both incident-named guards
# Pure filesystem lock; no plan generation involved.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario VS-coverage: glob tests/infra/test_verify_*.sh covers incident guards ---"
assert "VS-coverage: test_verify_gui_feature_check.sh exists under glob" \
    test -f "$REPO_ROOT/tests/infra/test_verify_gui_feature_check.sh"
assert "VS-coverage: test_verify_throughput.sh exists under glob" \
    test -f "$REPO_ROOT/tests/infra/test_verify_throughput.sh"

# ---------------------------------------------------------------------------
# Scenario VS-neg: non-artifact change (no --include-infra) -> NO selective loop
# Negative control: an unmapped change must emit no selective loop.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario VS-neg: crates/reify-doc change -> NO selective infra loop (no --include-infra) ---"
FIX_VS_NEG=""
make_branch_fixture FIX_VS_NEG
git -C "$FIX_VS_NEG" checkout -q -b task-branch
mkdir -p "$FIX_VS_NEG/crates/reify-doc/src"
printf 'x\n' > "$FIX_VS_NEG/crates/reify-doc/src/lib.rs"
git -C "$FIX_VS_NEG" add crates
git -C "$FIX_VS_NEG" commit -q -m "task changes"
fixture_plan "$FIX_VS_NEG" "Scenario VS-neg: PLAN_VS_NEG" PLAN_VS_NEG bash scripts/verify.sh all --profile debug --scope branch --print-plan
git -C "$FIX_VS_NEG" checkout -q main
git -C "$FIX_VS_NEG" branch -q -D task-branch
assert "VS-neg: plan lacks test_verify_*.sh glob (reify-doc not in artifact map)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "tests/infra/test_verify_\*\.sh"' _ "$PLAN_VS_NEG"

# ---------------------------------------------------------------------------
# Scenario VS-incl: planner change WITH --include-infra (role=task) ->
# wholesale run_all.sh ABSENT (task 5125: full pool suite moved to the merge
# tier), selective test_verify_*.sh loop PRESENT instead (no double-run;
# exactly-one: {full pool, selective infra}).
# A verify.sh that re-gates run_all.sh on INCLUDE_INFRA at task tier inverts
# both assertions (run_all.sh present, selective loop absent).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario VS-incl: planner change + --include-infra (role=task) -> run_all.sh ABSENT, selective loop PRESENT ---"

plan_for_vs_change_incl "$FIX_VS"
assert "VS-incl: wholesale run_all.sh ABSENT (role=task; full pool moved to merge tier, task 5125)" \
    plan_lacks 'tests/infra/run_all\.sh'
assert "VS-incl: selective test_verify_*.sh loop PRESENT (role=task pole; no double-run)" \
    plan_has 'tests/infra/test_verify_\*\.sh'

# ===========================================================================
# VS-map-* scenarios: task 5125 broadened verify-pipeline-infra-tests.txt
# coverage. Each changes (or creates) one newly-mapped artifact on a fresh
# task-branch (role=task, --scope branch, NO --include-infra) and asserts its
# selective glob is selected. The negative control for "unmapped artifact ->
# no selection" is already established by Scenario VS-neg above; these
# scenarios only need the positive per-row assertion.
#
# Dropping one of these rows from scripts/verify-pipeline-infra-tests.txt
# makes select_infra_tests() select nothing for that artifact, and its
# scenario reds.
# ===========================================================================
echo ""
echo "=== VS-map-* scenarios: broadened infra-map coverage (task 5125) ==="

echo ""
echo "--- Scenario VS-map-occt: scripts/occt-scope-lib.sh changed -> test_verify_*.sh selected ---"
plan_for_vs_map_append "$FIX_VS" scripts/occt-scope-lib.sh
assert "VS-map-occt: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'

echo ""
echo "--- Scenario VS-map-affected: scripts/affected-crates-lib.sh changed -> test_verify_*.sh selected ---"
plan_for_vs_map_append "$FIX_VS" scripts/affected-crates-lib.sh
assert "VS-map-affected: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'

echo ""
echo "--- Scenario VS-map-release: scripts/release-scope-lib.sh changed -> test_verify_*.sh selected ---"
plan_for_vs_map_append "$FIX_VS" scripts/release-scope-lib.sh
assert "VS-map-release: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'

# The attribution and closure home both bash libs above read (task 8662).
echo ""
echo "--- Scenario VS-map-attribution: scripts/reify_path_attribution.py changed -> its guarding suites selected ---"
plan_for_vs_map_append "$FIX_VS" scripts/reify_path_attribution.py
assert "VS-map-attribution: plan contains tests/infra/test_affected_crates_lib.sh" \
    plan_has 'tests/infra/test_affected_crates_lib\.sh'
assert "VS-map-attribution: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'

echo ""
echo "--- Scenario VS-map-cpuadmit: scripts/cpu-admit.sh changed -> test_verify_*.sh selected ---"
plan_for_vs_map_append "$FIX_VS" scripts/cpu-admit.sh
assert "VS-map-cpuadmit: plan contains test_verify_*.sh glob literal" \
    plan_has 'tests/infra/test_verify_\*\.sh'
assert "VS-map-cpuadmit: plan also contains the dedicated test_cpu_admit.sh glob (review follow-up: plan-generation wiring coverage alone misses cpu-admit.sh's own PSI-admission behavior)" \
    plan_has 'tests/infra/test_cpu_admit\.sh'

echo ""
echo "--- Scenario VS-map-runall: tests/infra/run_all.sh created -> test_run_all*.sh selected ---"
plan_for_vs_map_new "$FIX_VS" tests/infra/run_all.sh
assert "VS-map-runall: plan contains test_run_all*.sh glob literal" \
    plan_has 'tests/infra/test_run_all\*\.sh'

echo ""
echo "--- Scenario VS-map-land: scripts/land.sh created -> test_land_*.sh selected ---"
plan_for_vs_map_new "$FIX_VS" scripts/land.sh
assert "VS-map-land: plan contains test_land_*.sh glob literal" \
    plan_has 'tests/infra/test_land_\*\.sh'

echo ""
echo "--- Scenario VS-map-premerge: hooks/pre-merge-commit created -> test_hooks_call_verify.sh selected ---"
plan_for_vs_map_new "$FIX_VS" hooks/pre-merge-commit
assert "VS-map-premerge: plan contains test_hooks_call_verify.sh glob literal" \
    plan_has 'tests/infra/test_hooks_call_verify\.sh'

# ---------------------------------------------------------------------------
# VS-map-glob-resolve: drift-guard (task 5125 review). Every glob in
# scripts/verify-pipeline-infra-tests.txt must expand to >= 1 real
# tests/infra/*.sh file. A glob that matches zero files (rename, typo, or a
# map row added ahead of its test) silently drops per-task fail-fast
# coverage for whatever artifact maps to it -- exactly the failure mode this
# task's selective-infra tier exists to close, leaving only the merge-tier
# pool suite to catch the regression. Drives the REAL shipped map against
# the REAL tests/infra tree (no verify.sh invocation, no fixture needed --
# this is a static check of the map file's own promise). It guards against
# future drift.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario VS-map-glob-resolve: every verify-pipeline-infra-tests.txt glob expands to >= 1 real file (drift guard, task 5125 review) ---"
assert "VS-map-glob-resolve: all map globs resolve to at least one existing tests/infra file" \
    verify_pipeline_map_globs_resolve

test_summary
