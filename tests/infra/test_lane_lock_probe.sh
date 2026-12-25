#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for scripts/lib_lane_lock.sh, the per-lane warm-lane
# mutex (task 5738 the shared probe, task 8624 the rest of the lane-lock API).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only, mirrored by classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling .py;
# without this file they would be silently never run, reading as coverage
# while asserting nothing.
#
# The lib owns the lane-lock path (lane_lock_path, LANE_LOCK_FD), the
# exclusive acquire/release, the tri-state probe (IDLE/BUSY/UNMEASURABLE)
# shared by scripts/warm-lane-audit.sh and scripts/warm-lane-lock-guard.sh,
# and the held-assertion built on it. Each probe caller's own fail direction
# on UNMEASURABLE is asserted in ITS suite (the guard's Block D, the audit's
# Block T). Reasoning: docs/design/merge-verify-lane-dispatch-seam.md §3.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_lane_lock_probe.py (stdlib unittest) exits 0
#   3. the lib is sourceable and defines its five functions (sourcing smoke)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_lane_lock_probe ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_lane_lock_probe.py exits 0" \
    python3 "$SCRIPT_DIR/test_lane_lock_probe.py"

# ── Sourcing smoke ────────────────────────────────────────────────────────
assert "scripts/lib_lane_lock.sh is sourceable and defines its five functions" \
    bash -c 'set -euo pipefail; source "$1"; declare -F lane_lock_path \
        lane_lock_acquire lane_lock_release lane_lock_probe lane_lock_assert_held' \
    _ "$ROOT/scripts/lib_lane_lock.sh"

test_summary
