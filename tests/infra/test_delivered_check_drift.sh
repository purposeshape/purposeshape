#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 6818 (sidecar <-> task-metadata delivered_check
# drift checker, scripts/delivered_check_drift.py).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py; without this file they would be silently never run.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_delivered_check_drift.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_delivered_check_drift ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_delivered_check_drift.py exits 0" \
    python3 "$SCRIPT_DIR/test_delivered_check_drift.py"

test_summary
