#!/usr/bin/env bash
# run-all-bucket: pool
# pool: in process over hand-built metadata dicts and a private tempdir; no
# cargo, no shared state.
# Infrastructure test for task 12926 (skip-unchanged-tests α1): how
# scripts/reify_verify/programs.py names a Rust test pass's programs from
# `cargo metadata`, nextest's binary ids, the target words that build exactly
# those, and the files a pass's steps share.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which imports
# scripts/reify_verify and drives its functions directly.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_programs.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_programs ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_programs.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_programs.py"

test_summary
