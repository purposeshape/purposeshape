#!/usr/bin/env bash
# run-all-bucket: pool
# pool: sources cpu_gov_cycle_lib.sh in scrubbed bash subprocesses with a logging systemctl stub; no real unit, no CPU burn.
#
# Infrastructure test for task 8707 (tests/infra/cpu_gov_cycle_lib.sh: the
# run lifecycle and confined-quota derivation the cpu-load-governance
# ROW cycles share).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_cpu_gov_cycle_lib.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_cpu_gov_cycle_lib ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_cpu_gov_cycle_lib.py exits 0" \
    python3 "$SCRIPT_DIR/test_cpu_gov_cycle_lib.py"

test_summary
