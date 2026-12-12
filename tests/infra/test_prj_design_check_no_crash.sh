#!/usr/bin/env bash
# Infrastructure test for task 7383 (prj/ design check never crashes).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py; without this file they would be silently never run.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_prj_design_check_no_crash.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_prj_design_check_no_crash ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_prj_design_check_no_crash.py exits 0" \
    python3 "$SCRIPT_DIR/test_prj_design_check_no_crash.py"

test_summary
