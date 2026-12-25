#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9112 (S18 ζ): what the gate plans, case by case.
# Each case runs one scenario through scripts/verify.sh, executed as the shim
# dark-factory and the hooks execute, in a shared clone of the tree under test,
# and asserts the case's own expectations of the outcome (PRD
# docs/prds/v0_6/verify-structured-plan-and-role-table.md D8, D13). The cases
# are the premises the retired plan-parity members checked before comparing
# bash with verify.py.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every run is a --print-plan, --print-plan=json or
# --print-scope, and the shared clone, the scratch sidecars and filter files,
# and the stub cargo and HOME are private to their own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_plan_cases.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_plan_cases ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_plan_cases.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_plan_cases.py"

test_summary
