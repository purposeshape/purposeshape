#!/usr/bin/env bash
# run-all-bucket: pool
# pool: temp goldens in a private TemporaryDirectory; no lane, lock or host state.
# Infrastructure test for task 8709: tests/infra/warm_lane_golden_fixtures.py,
# the builder tests/infra/test_warm_lane_audit.sh derives its plan and
# lane-state fixtures through, refuses every golden it cannot derive from by
# substituting values only.
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# The suite runs OUTSIDE `assert` so unittest's verbose output, including the
# final counts, reaches the log.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_warm_lane_golden_fixtures.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_warm_lane_golden_fixtures ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
rc=0
python3 "$SCRIPT_DIR/test_warm_lane_golden_fixtures.py" -v || rc=$?
assert "tests/infra/test_warm_lane_golden_fixtures.py exits 0" test "$rc" -eq 0

test_summary
