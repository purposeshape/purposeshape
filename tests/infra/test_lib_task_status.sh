#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 8641 (warm-lane S20 L3: scripts/lib_task_status.sh,
# the one home of the status-oracle consumer contract).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which sources the
# real lib in a fresh bash under set -euo pipefail against private oracle stubs.
#
# CLASSIFIED `pool`: every oracle stub and fixture is private to the run.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_lib_task_status.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_lib_task_status ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_lib_task_status.py exits 0" \
    python3 "$SCRIPT_DIR/test_lib_task_status.py"

test_summary
