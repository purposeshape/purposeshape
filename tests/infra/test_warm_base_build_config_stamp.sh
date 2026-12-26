#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9317 (the warm base's one build-config stamp:
# refresh-warm-base.sh writes <base>.gen.<N>.buildconfig before its swap;
# seed-warm-lane.sh and warm-lane-preflight.sh read it, and the seed refuses a
# gen without it).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# The suite runs OUTSIDE `assert` so unittest's verbose output, including any
# skipped test's named reason and the final counts, reaches the log.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_warm_base_build_config_stamp.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_warm_base_build_config_stamp ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
rc=0
python3 "$SCRIPT_DIR/test_warm_base_build_config_stamp.py" -v || rc=$?
assert "tests/infra/test_warm_base_build_config_stamp.py exits 0" test "$rc" -eq 0

test_summary
