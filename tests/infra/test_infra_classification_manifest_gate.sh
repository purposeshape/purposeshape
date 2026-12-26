#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for tasks 5252 and 9303: scripts/check-infra-
# classification-manifest.sh, verify's first plan entry, validates every
# tests/infra member's `# run-all-bucket:` pragma.
#
# Assertions:
#   (py) tests/infra/test_infra_classification_manifest_gate.py (stdlib
#        unittest) exits 0: the script as the pragma validator, run against
#        tempdir fixture dirs passed as its optional [infra-dir] argument.
#   (c)  the script exists, is executable, and exits 0 on the real tree.
#   (e)  verify's plan emits it early, before the expensive poles.
#
# Hermetic: never runs cargo/npm; the (e) captures are --print-plan only.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

GATE="$REPO_ROOT/scripts/check-infra-classification-manifest.sh"

echo "=== infra classification gate tests (tasks 5252, 9303) ==="

# ---------------------------------------------------------------------------
# (py) the pragma validator's fixture cases
# ---------------------------------------------------------------------------
echo ""
echo "--- (py) pragma validator fixture cases ---"

assert "python3 is available" command -v python3

assert "test_infra_classification_manifest_gate.py exits 0" \
    python3 "$SCRIPT_DIR/test_infra_classification_manifest_gate.py"

# ---------------------------------------------------------------------------
# (c) gate script exists + executable + exits 0 on the real tree
# ---------------------------------------------------------------------------
echo ""
echo "--- (c) gate script exists + executable + exits 0 on the real tree ---"

assert "scripts/check-infra-classification-manifest.sh exists" \
    test -f "$GATE"

assert "scripts/check-infra-classification-manifest.sh is executable" \
    test -x "$GATE"

assert "gate exits 0 on the real (drift-free) tree" \
    bash "$GATE"

# ---------------------------------------------------------------------------
# (e) plan-shape: verify.sh emits the gate EARLY, before the expensive poles.
# Hermetic --print-plan oracle + `grep -n` relative-index technique (as in
# test_verify_failfast_order.sh's top-of-file plan captures; never runs cargo/npm).
#
# Two plan captures are needed because the two "expensive pole" anchors live in
# different tiers: the role=task `all --scope all` plan carries the psi-gate and
# check-manifold-deps.sh poles but NOT run_all.sh (the wholesale pool suite
# moved to the merge tier — test_verify_failfast_order.sh Test 6e), while the
# merge-tier plan carries run_all.sh. So the check-manifold/psi-gate anchors
# read the task plan and the run_all.sh anchor reads the merge plan. Both tiers
# run at RUN_RUST=1, where the gate is emitted.
#
# The NEGATIVE invariant — docs-only / gui-src-only diffs (RUN_RUST=0) must NOT
# emit the gate line — is deliberately NOT re-encoded here: it is delegated to
# and enforced by test_verify_scope_branch.sh's Scenario B1 `plan_cmdcount -eq 0`
# assertion (branch/docs "zero command leaves"). The docs-only STAGED plan is
# no longer zero commands: test_verify_scope.sh's Scenario 1 pins its two
# cheap leaves (`plan_cmdcount -eq 2`), so a leaked gate line would red that
# count too. The RUN_RUST=1 gating in verify.sh preserves both: were the gate
# line to leak into a RUN_RUST=0 plan, those counts would change and the
# scope members would go RED.
# ---------------------------------------------------------------------------
echo ""
echo "--- (e) verify.sh emits the gate early, before the expensive poles (plan-shape) ---"

GATE_LINE='./scripts/check-infra-classification-manifest.sh'
TASK_ALL_PLAN_FULL=""
MERGE_ALL_PLAN_FULL=""
capture_print_plan TASK_ALL_PLAN_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    bash "$REPO_ROOT/scripts/verify.sh" all --scope all --print-plan || true
capture_print_plan MERGE_ALL_PLAN_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    env DF_VERIFY_ROLE=merge bash "$REPO_ROOT/scripts/verify.sh" all --scope all --print-plan || true
assert "task all plan: capture is complete" plan_capture_complete "$TASK_ALL_PLAN_FULL"
assert "merge all plan: capture is complete" plan_capture_complete "$MERGE_ALL_PLAN_FULL"
TASK_ALL_PLAN="$(plan_strip_comments "$TASK_ALL_PLAN_FULL")"
MERGE_ALL_PLAN="$(plan_strip_comments "$MERGE_ALL_PLAN_FULL")"
export GATE_LINE TASK_ALL_PLAN MERGE_ALL_PLAN

assert "task all plan: contains the gate line ($GATE_LINE)" \
    bash -c 'printf "%s\n" "$2" | grep -qF -- "$1"' _ "$GATE_LINE" "$TASK_ALL_PLAN"

assert "merge all plan: contains the gate line ($GATE_LINE)" \
    bash -c 'printf "%s\n" "$2" | grep -qF -- "$1"' _ "$GATE_LINE" "$MERGE_ALL_PLAN"

# gate index < check-manifold-deps.sh index — the gate is the FIRST plan entry.
assert "task all plan: gate index < check-manifold-deps.sh index (gate emitted first)" \
    bash -c '
        G=$(printf "%s\n" "$2" | grep -nF -- "$1" | head -1 | cut -d: -f1)
        M=$(printf "%s\n" "$2" | grep -n "check-manifold-deps\.sh" | head -1 | cut -d: -f1)
        [ -n "$G" ] && [ -n "$M" ] && [ "$G" -lt "$M" ]
    ' _ "$GATE_LINE" "$TASK_ALL_PLAN"

# gate index < psi-gate index — before the expensive rust pole.
assert "task all plan: gate index < psi-gate index (before the expensive pole)" \
    bash -c '
        G=$(printf "%s\n" "$2" | grep -nF -- "$1" | head -1 | cut -d: -f1)
        P=$(printf "%s\n" "$2" | grep -n "\./scripts/verify\.sh psi-gate" | head -1 | cut -d: -f1)
        [ -n "$G" ] && [ -n "$P" ] && [ "$G" -lt "$P" ]
    ' _ "$GATE_LINE" "$TASK_ALL_PLAN"

# gate index < run_all.sh index — before the wholesale pool suite (merge tier).
assert "merge all plan: gate index < run_all.sh index (before the wholesale pool suite)" \
    bash -c '
        G=$(printf "%s\n" "$2" | grep -nF -- "$1" | head -1 | cut -d: -f1)
        R=$(printf "%s\n" "$2" | grep -n "run_all\.sh" | head -1 | cut -d: -f1)
        [ -n "$G" ] && [ -n "$R" ] && [ "$G" -lt "$R" ]
    ' _ "$GATE_LINE" "$MERGE_ALL_PLAN"

test_summary
