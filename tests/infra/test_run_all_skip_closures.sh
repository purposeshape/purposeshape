#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for tasks 9780 and 12224: tests/infra/skip_closures_guard.py
# computes each content-skip member's closure from its source (what
# run_all.sh's skip engine reads through `--print-closures`), and lints
# tests/infra/run-all-skip-closures.manifest and run-all-skip-literals.manifest
# (globs in rows, literal exemptions, exclusion records; PRD §4.1, K3).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: the guard only reads tracked files and runs git, either
# read-only in the real checkout or in fixture repos private to their own
# tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_run_all_skip_closures.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_run_all_skip_closures ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_run_all_skip_closures.py exits 0" \
    python3 "$SCRIPT_DIR/test_run_all_skip_closures.py"

test_summary
