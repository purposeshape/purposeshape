#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9611 (scripts/lib_lane_seed.sh, the probe behind
# warm-lane-gc.sh's skip-unchanged gate).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which sources the
# real lib in a fresh bash against tempdir fixture lanes, and writes one stamp
# with the real scripts/verify-ledger.py seed-stamp.
#
# CLASSIFIED `pool`: every lane, base, stamp and stub is private to the run.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_lib_lane_seed.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_lib_lane_seed ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_lib_lane_seed.py exits 0" \
    python3 "$SCRIPT_DIR/test_lib_lane_seed.py"

test_summary
