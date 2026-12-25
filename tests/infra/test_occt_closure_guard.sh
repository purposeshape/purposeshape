#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 7440 (the OCCT closure guard).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py; without this file they would be silently never run, reading as
# coverage while asserting nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_occt_closure_guard.py (stdlib unittest) exits 0
#   3. scripts/occt_closure.py pinned exits 0 (CLI smoke)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_occt_closure_guard ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_occt_closure_guard.py exits 0" \
    python3 "$SCRIPT_DIR/test_occt_closure_guard.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/occt_closure.py pinned exits 0" \
    python3 -I "$ROOT/scripts/occt_closure.py" pinned

test_summary
