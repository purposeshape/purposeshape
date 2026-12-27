#!/usr/bin/env bash
# run-all-bucket: pool
# pool: in process over synthetic target trees in a private tempdir; no
# cargo, no shared state.
# Infrastructure test for task 12928 (skip-unchanged-tests β1): how
# scripts/reify_verify/builtinputs.py reads what one built test program was
# built from out of cargo's own records of that build (fingerprint graph,
# dep-info, build-script output), or sends it without inputs.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which imports
# scripts/reify_verify and drives its functions directly.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_build_inputs.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_build_inputs ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_build_inputs.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_build_inputs.py"

test_summary
