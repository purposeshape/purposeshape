#!/usr/bin/env bash
# run-all-bucket: pool
# Scratch git repos and a read-only scan of tracked files; no cargo.
#
# Gate: every `.ri` fixture a capability manifest cites is a resolvable full
# path (task 6432). The rule, and how to run the checker by hand:
# tests/prd-gate/README.md "Where fixtures live".
#
# This wrapper is the member run_all.sh discovers. The sibling .py holds the
# checker's contract, on throwaway repos; the real tree is checked here.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_manifest_fixture_citations.py (stdlib unittest) exits 0
#   3. scripts/check-manifest-fixture-citations.py --help exits 0 (CLI smoke)
#   4. the checker exits 0 on this checkout; a failure lists each violation

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_manifest_fixture_citations ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_manifest_fixture_citations.py exits 0" \
    python3 "$SCRIPT_DIR/test_manifest_fixture_citations.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/check-manifest-fixture-citations.py --help exits 0" \
    python3 "$ROOT/scripts/check-manifest-fixture-citations.py" --help

# ── Real tree ─────────────────────────────────────────────────────────────
assert "every capability-manifest fixture citation resolves" \
    python3 "$ROOT/scripts/check-manifest-fixture-citations.py" --root "$ROOT"

test_summary
