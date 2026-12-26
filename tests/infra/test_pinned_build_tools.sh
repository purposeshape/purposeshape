#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 12401: scripts/lib_pinned_build_tools.sh, the
# one home of the sccache and tree-sitter-cli versions scripts/setup-dev.sh
# installs, and its install-or-reinstall-to-pin functions.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every run uses its own scratch HOME and cwd, a minimal
# environment and recording cargo/systemctl stubs first on PATH, so nothing
# reaches ~/.cargo, crates.io or the user manager.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_pinned_build_tools.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_pinned_build_tools ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_pinned_build_tools.py exits 0" \
    python3 "$SCRIPT_DIR/test_pinned_build_tools.py"

test_summary
