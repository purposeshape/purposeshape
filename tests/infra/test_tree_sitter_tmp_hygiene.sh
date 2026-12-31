#!/usr/bin/env bash
# run-all-bucket: pool
# pool: each nested run is one case of a pool member, on temp fixtures in a
# private TMPDIR, with cargo stubbed.
# Infrastructure test for task 9247: the tree-sitter infra members leave no
# fixture in TMPDIR after a clean, a failing or a killed run.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_tree_sitter_tmp_hygiene.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_tree_sitter_tmp_hygiene ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_tree_sitter_tmp_hygiene.py exits 0" \
    python3 "$SCRIPT_DIR/test_tree_sitter_tmp_hygiene.py"

test_summary
