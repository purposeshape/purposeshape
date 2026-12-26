#!/usr/bin/env bash
# run-all-bucket: pool
# pool: a dependency-free three-crate offline build in a private
# CARGO_TARGET_DIR and CARGO_HOME under its own tempdir; no shared state.
# Infrastructure test for task 12926 (skip-unchanged-tests α1): the naming
# and build scripts a Rust test pass runs (scripts/name-test-programs.py,
# scripts/build-test-programs.py), against a real cargo and nextest over a
# fixture workspace: the split lists exactly what one default listing lists,
# and every failure leaves no binaries metadata behind.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_test_programs_build.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_test_programs_build ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_test_programs_build.py exits 0" \
    python3 "$SCRIPT_DIR/test_test_programs_build.py"

test_summary
