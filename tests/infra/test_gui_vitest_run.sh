#!/usr/bin/env bash
# run-all-bucket: pool
# pool: a throwaway tree and a stub npm; the real gui suite never runs.
#
# Infrastructure test for scripts/gui-vitest-run.sh (#9248). run_all.sh
# discovers `test_*.sh` only, so this wrapper is what runs the sibling .py,
# which holds the assertions.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_gui_vitest_run ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_gui_vitest_run.py exits 0" \
    python3 "$SCRIPT_DIR/test_gui_vitest_run.py"

test_summary
