#!/usr/bin/env bash
# run-all-bucket: pool
# pool: a dependency-free three-crate offline build in a private
# CARGO_TARGET_DIR and CARGO_HOME under its own tempdir; no shared state.
# Measured 2026-12-26 at load ~160: about 11 s of CPU (6 user, 5.5 sys),
# 55 s wall. Not host-exclusive: every verify sets
# REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1, which would take the only
# gate-resident proof of the split out of the gate, and nothing here reads
# host load.
# Infrastructure test for tasks 12926 and 12928 (skip-unchanged-tests α1,
# β1): the naming, build and describe scripts a Rust test pass runs
# (scripts/name-test-programs.py, scripts/build-test-programs.py,
# scripts/describe-test-programs.py), against a real cargo and nextest over a
# fixture workspace: the split lists exactly what one default listing lists,
# every failure leaves no binaries metadata behind, and the describe script's
# begin and open documents carry each program's facts, path, tests and inputs.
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
