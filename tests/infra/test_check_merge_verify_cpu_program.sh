#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for scripts/check-merge-verify-cpu-program.py, the
# before_done predicate of task 5254 (introduced by #9751).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only; discovery is classification_discovered_set in
# run-all-classification-lib.sh. The real assertions live in the sibling
# .py; without this file they would be silently never run, reading as
# coverage while asserting nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_check_merge_verify_cpu_program.py (stdlib unittest) exits 0
#   3. scripts/check-merge-verify-cpu-program.py --help exits 0 (CLI smoke)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_check_merge_verify_cpu_program ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_check_merge_verify_cpu_program.py exits 0" \
    python3 "$SCRIPT_DIR/test_check_merge_verify_cpu_program.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/check-merge-verify-cpu-program.py --help exits 0" \
    python3 "$ROOT/scripts/check-merge-verify-cpu-program.py" --help

test_summary
