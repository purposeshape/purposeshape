#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 7383: `reify check prj/printer_v01/printer.ri`
# runs clean, with no crash.
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py; without this file they would be silently never run.
#
# The binary comes from scripts/reify-bin-freshness.sh, the one home of the
# binary-trust rule, so a binary built from another tree never yields a
# verdict. An unvouched or unbuilt binary is a printed SKIP; a vetted one is
# handed to the .py as REIFY_BIN.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_printer_v01_check_clean.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_printer_v01_check_clean ==="

source "$REPO_ROOT/scripts/reify-bin-freshness.sh"
resolve_trusted_reify_bin "$REPO_ROOT" || { echo "SKIP: $REIFY_BIN_SKIP_REASON"; test_summary; exit 0; }

assert "python3 is available" command -v python3

assert "tests/infra/test_printer_v01_check_clean.py exits 0" \
    env REIFY_BIN="$REIFY_BIN_RESOLVED" python3 "$SCRIPT_DIR/test_printer_v01_check_clean.py"

test_summary
