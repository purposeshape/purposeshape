#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 6867 (orchestrator runtime dirs under data/ are
# ignored by a tracked rule). This wrapper is the member run_all.sh discovers:
# it globs `test_*.sh` only. The assertions live in the sibling .py.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_orchestrator_runtime_dirs_gitignored ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_orchestrator_runtime_dirs_gitignored.py exits 0" \
    python3 "$SCRIPT_DIR/test_orchestrator_runtime_dirs_gitignored.py"

test_summary
