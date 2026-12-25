#!/usr/bin/env bash
# run-all-bucket: pool
# pool: static reads of gui/src-tauri/src plus one --print-plan capture with cargo stubbed; no cargo, no build.
#
# reify-gui debug_server / debug_protocol gating boundary (PRD
# docs/prds/debug-server-gating-boundary.md §5). This wrapper is the member
# run_all.sh discovers; the assertions live in the sibling .py.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_debug_server_gating_boundary ==="

assert "python3 is available" command -v python3

_rc=0
python3 "$SCRIPT_DIR/test_debug_server_gating_boundary.py" || _rc=$?
assert "tests/infra/test_debug_server_gating_boundary.py exits 0 (rc=$_rc)" test "$_rc" -eq 0

test_summary
