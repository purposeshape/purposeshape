#!/usr/bin/env bash
# run-all-bucket: pool
# pool: private pool lock, Lane-X lock and ledger from run_all_fixture; no real CPU burn.
#
# Infrastructure test for task 9303 (run-all-runner υ): run_all.sh records a
# named FAIL, without running it, for any member lacking a valid
# `# run-all-bucket:` line, and runs the rest of the members.
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_run_all_unclassified.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_run_all_unclassified ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "test_run_all_unclassified.py exits 0" \
    python3 "$SCRIPT_DIR/test_run_all_unclassified.py"

test_summary
