#!/usr/bin/env bash
# run-all-bucket: pool
# pool: reads one tracked file and git's index; no cargo, no shared state.
# Infrastructure test for task 12929 (skip-unchanged-tests β2): verify-units.toml,
# the policy dark-factory's test-unit cache reads: its grammar, its second root,
# and that every variable it names is one something still sets.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_units_policy.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_units_policy ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_units_policy.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_units_policy.py"

test_summary
