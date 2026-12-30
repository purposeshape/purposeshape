#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9097 (S18 β): the narrowing and infra_selection
# sections of the Python verify package's `--print-scope` record — the
# affected-crate closure, narrowing, the vitest lane, the selective-infra
# leaves (degraded inputs included) and the kloc crate set (PRD
# docs/prds/v0_6/verify-structured-plan-and-role-table.md D5, D6, D13, D14).
# Which paths feed the reify-audit ratchets is test_verify_audit_scope.sh's subject.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which drives
# `python3 -I -B scripts/verify.py ... --print-scope` and
# `bash scripts/verify.sh ... --print-plan` as subprocesses and compares them.
#
# CLASSIFIED `pool`: every bash run is a --print-plan, and every scratch file
# (shared clone, private index copies, PATH farms) is private to its own
# tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_narrowing_selection.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_narrowing_selection ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_narrowing_selection.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_narrowing_selection.py"

test_summary
