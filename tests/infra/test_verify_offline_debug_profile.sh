#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 10837: the offline deep lane runs the heavy
# test set in the debug profile as well as release, every pass to the end, and
# its --confirm-failed answer names a debug red's profile (PRD
# docs/prds/offline-deep-test-lane.md DA3/DA6).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which runs
# scripts/run-offline-deep.sh as dark-factory spawns it, in executor_harness's
# shared clone.
#
# CLASSIFIED `pool`: every semaphore lock, ledger, TMPDIR and confirm path is
# private to the member's own tempdirs, and every executed step is a stub.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_offline_debug_profile.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_offline_debug_profile ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_offline_debug_profile.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_offline_debug_profile.py"

test_summary
