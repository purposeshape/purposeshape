#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for scripts/prd-gate-fixture-census.py (task 6434).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py, which builds throwaway git repos and never reads the real tree: the
# census is a report, not a merge gate (tests/prd-gate/README.md).
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_prd_gate_fixture_census.py (stdlib unittest) exits 0
#   3. scripts/prd-gate-fixture-census.py --help exits 0 (CLI smoke)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_prd_gate_fixture_census ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_prd_gate_fixture_census.py exits 0" \
    python3 "$SCRIPT_DIR/test_prd_gate_fixture_census.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/prd-gate-fixture-census.py --help exits 0" \
    python3 "$ROOT/scripts/prd-gate-fixture-census.py" --help

test_summary
