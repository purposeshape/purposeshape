#!/usr/bin/env bash
# run-all-bucket: pool
# pool: runs run_all.sh over fixture members and a stand-in client, with
# private locks and tempdirs; no shared state.
# Infrastructure test for task 12931 (skip-unchanged-tests γ): run_all.sh
# starts each member through scripts/run-test-unit.sh while dark-factory's
# test-unit cache is watching, and as before when it is not.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which runs the
# real run_all.sh.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_run_all_test_units.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_run_all_test_units ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_run_all_test_units.py exits 0" \
    python3 "$SCRIPT_DIR/test_run_all_test_units.py"

test_summary
