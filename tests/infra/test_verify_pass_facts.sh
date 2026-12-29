#!/usr/bin/env bash
# run-all-bucket: pool
# pool: stub tools and a checkout in a private tempdir; no real toolchain,
# no shared state.
# Infrastructure test for task 12928 (skip-unchanged-tests β1): how
# scripts/reify_verify/passfacts.py states what the host contributes to how
# a Rust test pass's programs are built (tool versions, flags, native libs,
# checkout) and started (launch files, loader path, nextest and its config),
# or says what it cannot state.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which imports
# scripts/reify_verify and drives its functions directly.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_pass_facts.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_pass_facts ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_pass_facts.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_pass_facts.py"

test_summary
