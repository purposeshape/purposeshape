#!/usr/bin/env bash
# run-all-bucket: pool
# pool: whole verify runs over a stub farm in a private clone, and the module in
# process over a private tempdir; no cargo, no shared state.
# Infrastructure test for task 12929 (skip-unchanged-tests β2): the calls verify
# makes to dark-factory's test-unit cache around its Rust test passes, over a
# stand-in client (scripts/reify_verify/testunits.py).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_test_units.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_test_units ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_test_units.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_test_units.py"

test_summary
