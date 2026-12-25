#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9303 (run-all-runner υ): the bucket pragma
# contract of tests/infra/run-all-classification-lib.sh. Each member declares
# its run_all.sh bucket with one `# run-all-bucket:` line in its own header;
# the lib's discovery, scan, bucket accessor and stamper are exercised against
# tempdir fixture dirs and the real tree.
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_run_all_classification.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_run_all_classification ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "test_run_all_classification.py exits 0" \
    python3 "$SCRIPT_DIR/test_run_all_classification.py"

test_summary
