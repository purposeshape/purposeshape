#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 6077: an edit of a doc under docs/ that a
# compiled test reads runs that test's crate, or vitest
# (docs/prds/verify-scope-contract.md §3).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which drives
# `python3 -I -B scripts/verify.py ... --print-scope` and
# `scripts/reify_path_attribution.py attribute` as subprocesses.
#
# CLASSIFIED `pool`: every run is a --print-scope query, and every scratch file
# (the shared clone, its private indexes) is private to its own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_docs_readers.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_docs_readers ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_docs_readers.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_docs_readers.py"

test_summary
