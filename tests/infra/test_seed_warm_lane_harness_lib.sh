#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 8719 (tests/infra/seed_warm_lane_harness_lib.sh:
# the harness the test_seed_warm_lane*.sh suites share).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_seed_warm_lane_harness_lib.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_seed_warm_lane_harness_lib ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_seed_warm_lane_harness_lib.py exits 0" \
    python3 "$SCRIPT_DIR/test_seed_warm_lane_harness_lib.py"

test_summary
