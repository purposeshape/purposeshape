#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task #11975 (verify writes dark-factory's
# test-count attestation, DF_VERIFY_TEST_COUNTS, so the verify cache can
# record tree greens).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py: the attestation
# contract, the per-step count readers, and verify.py runs on the executor
# stub farm.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_test_counts.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_test_counts ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_test_counts.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_test_counts.py"

test_summary
