#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9403 (cargo-native-harness-layout δ): the
# harness-layout engine scripts/harness_layout.py, driven by the sibling
# tests/infra/test_harness_layout.py (stdlib unittest).
#
# This wrapper is the member run_all.sh discovers (it globs `test_*.sh`
# only). The .py runs un-asserted so the engine's HARNESS_LAYOUT lines reach
# stdout at column 0, where run_all_output_lib.sh::_ra_collect_fail_detail lifts them;
# its exit code is asserted after.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_harness_layout.py exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_harness_layout ==="

assert "python3 is available" command -v python3

rc=0
python3 "$SCRIPT_DIR/test_harness_layout.py" || rc=$?

assert "tests/infra/test_harness_layout.py exits 0" test "$rc" -eq 0

test_summary
