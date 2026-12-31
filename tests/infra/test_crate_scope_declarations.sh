#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9313 (S18 υ): the crate scope classes declared
# in [package.metadata.reify-scope] and their one reader,
# scripts/reify_path_attribution.py.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_crate_scope_declarations.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_crate_scope_declarations ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_crate_scope_declarations.py exits 0" \
    python3 "$SCRIPT_DIR/test_crate_scope_declarations.py"

test_summary
