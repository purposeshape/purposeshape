#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 11729: what `scripts/verify.sh --narrow-merge-gate`
# plans. The switch is dark-factory's narrow merge gate's docs command for
# reify, the one sanctioned exception to contract C2
# (docs/prds/verify-scope-contract.md §C2). Each case plans one branch delta in
# a shared scratch clone of the tree under test and reads --print-plan=json or
# --print-scope.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every run is a --print-plan=json or --print-scope in a
# hermetic scratch clone private to its own tempdir; nothing touches the lane's
# target/.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_narrow_merge_gate.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_narrow_merge_gate ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_narrow_merge_gate.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_narrow_merge_gate.py"

test_summary
