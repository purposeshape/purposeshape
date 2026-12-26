#!/usr/bin/env bash
# run-all-bucket: pool
# pool: in process over the planner's records plus a few `verify.py --print-plan=json` and
# `--print-role-policy` queries of the real tree; no cargo, no shared state.
# Infrastructure test for task 12926 (skip-unchanged-tests α1): a Rust test pass
# as its own steps inside the held test slot — naming
# (scripts/name-test-programs.py), build (scripts/build-test-programs.py), the
# debug pass's harness dep-info check, listing and run — their renders,
# phases, walls and failure handling, and the region's order.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which imports
# scripts/reify_verify and drives its functions directly.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_pass_split.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_pass_split ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_pass_split.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_pass_split.py"

test_summary
