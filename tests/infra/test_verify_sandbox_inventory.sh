#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9108 (S18 ι): every verify sandbox is built by
# copy_list_preflight_lib.sh's copy_verify_sandbox, and a sandbox renders the
# checkout's own `--scope all` plan (PRD
# docs/prds/v0_6/verify-structured-plan-and-role-table.md §5 B4).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which drives the
# lib's public functions and `scripts/verify.sh --print-plan` as subprocesses.
#
# CLASSIFIED `pool`: every sandbox is private to its own tempdir, every
# verify.sh run is a print-only query, and every sandbox builder suite it runs
# is itself a `pool` member.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_sandbox_inventory.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_sandbox_inventory ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_sandbox_inventory.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_sandbox_inventory.py"

test_summary
