#!/usr/bin/env bash
# run-all-bucket: pool
# pool: runs the target runner over a stand-in client in private tempdirs; no
# cargo, no shared state.
# Infrastructure test for task 12929 (skip-unchanged-tests β2): the prefix
# .cargo/run-with-occt.sh puts in front of a test when dark-factory's
# test-unit cache is watching, and what it does without it.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which runs the
# runner itself.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_run_with_occt_units.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_run_with_occt_units ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_run_with_occt_units.py exits 0" \
    python3 "$SCRIPT_DIR/test_run_with_occt_units.py"

test_summary
