#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 8476: the source contract of
# verify_scope_fixture_lib.sh, the helper library of the test_verify_scope*.sh
# members.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# test_*.sh only); the assertions live in the sibling .py. Guards that
# sourcing the lib defines every helper and builds nothing, that each helper
# refuses a fixture it was not handed by a constructor, and that running the
# scope suite directly still reclaims its fixtures on exit.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_scope_source_mode ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_verify_scope_source_mode.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_scope_source_mode.py"

test_summary
