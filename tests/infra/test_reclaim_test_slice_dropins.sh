#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 8826 (reclaim of leaked test-slice drop-ins).
# Verifies that:
#   1. python3 is on PATH
#   2. scripts/test_reclaim_test_slice_dropins.py (stdlib unittest) exits 0
#   3. scripts/reclaim-test-slice-dropins.py --help exits 0 (CLI smoke)
# The unittest stubs systemctl and uses temporary control dirs, so this is
# hermetic: no host unit or host drop-in is read or written.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_reclaim_test_slice_dropins ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "scripts/test_reclaim_test_slice_dropins.py exits 0" \
    python3 "$ROOT/scripts/test_reclaim_test_slice_dropins.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/reclaim-test-slice-dropins.py --help exits 0" \
    python3 "$ROOT/scripts/reclaim-test-slice-dropins.py" --help

test_summary
