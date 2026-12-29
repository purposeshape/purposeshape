#!/usr/bin/env bash
# run-all-bucket: pool
# pool: verify.py runs in a shared clone on the executor stub farm, plus plans composed in
# process; no cargo, no shared state.
# Infrastructure test for task 13144 (backstop 2 of the release-delta skip): a
# background verify takes its release-sensitive pass first, so a red step of
# another kind still leaves a release result.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_release_first.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_release_first ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_release_first.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_release_first.py"

test_summary
