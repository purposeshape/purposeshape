#!/usr/bin/env bash
# run-all-bucket: pool
# Tooling front-end construct ratchets (PRD docs/prds/v0_6/tooling-front-end.md
# §10 α). This wrapper is the member run_all.sh discovers; the assertions live
# in the sibling .py, run outside assert() so the measured row counts reach
# run_all.sh's output on a green run too.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_tooling_front_end_ratchet ==="

assert "python3 is available" command -v python3

_rc=0
python3 "$SCRIPT_DIR/test_tooling_front_end_ratchet.py" || _rc=$?
assert "tests/infra/test_tooling_front_end_ratchet.py exits 0 (rc=$_rc)" test "$_rc" -eq 0

test_summary
