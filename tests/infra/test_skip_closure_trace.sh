#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 12224: tests/infra/skip_closure_trace.py, the
# audit tool that runs one content-skip member under strace and reports the
# tracked reads its computed closure misses (the extras a closures row must
# declare).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: the parser cases are pure, and the live case (skipped
# when strace is unusable) traces fixture members in fixture repos private to
# their own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_skip_closure_trace.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_skip_closure_trace ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_skip_closure_trace.py exits 0" \
    python3 "$SCRIPT_DIR/test_skip_closure_trace.py"

test_summary
