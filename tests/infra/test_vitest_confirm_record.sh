#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 12227: the gui vitest step's confirm record.
# scripts/vitest-confirm-record.py reduces the event stream the gui vitest
# reporter appends, with the step's exit status, to the tree-pinned record
# --confirm-failed reads back; a wall kill must never look like nothing failed.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which runs the
# recorder as a process in throwaway one-commit git repos.
#
# CLASSIFIED `pool`: every repo, event stream and record lives in the member's
# own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_vitest_confirm_record.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_vitest_confirm_record ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_vitest_confirm_record.py exits 0" \
    python3 "$SCRIPT_DIR/test_vitest_confirm_record.py"

test_summary
