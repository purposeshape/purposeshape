#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9104 (S18 η2): the structural claims about
# verify's plan and its execution that suites used to read out of
# scripts/verify.sh's source text, asked of `python3 -I -B scripts/verify.py`'s
# JSON plan and of stub-farm runs instead (PRD
# docs/prds/v0_6/verify-structured-plan-and-role-table.md §3 item 4, D14).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every query and run happens in the member's own scratch
# clone, every semaphore lock, TMPDIR and ledger is private to its tempdirs,
# and every executed step is a stub.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_plan_structure.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_plan_structure ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_plan_structure.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_plan_structure.py"

test_summary
