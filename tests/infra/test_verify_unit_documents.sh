#!/usr/bin/env bash
# run-all-bucket: pool
# pool: in process over session reports written into a private tempdir; no
# cargo, no shared state.
# Infrastructure test for task 12930 (skip-unchanged-tests β3): what verify
# counts in the report of a test-unit cache session
# (scripts/reify_verify/unitdocuments.py).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_unit_documents.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_unit_documents ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_unit_documents.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_unit_documents.py"

test_summary
