#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9194 (a commit that concludes a merge into main —
# a conflicted `git merge`, or one run with --no-commit, concluded with
# `git commit` or `git merge --continue` — runs the merge gate: hooks/pre-commit
# hands it to hooks/pre-merge-commit, and refuses it when that hook is missing).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# The suite runs OUTSIDE `assert` so unittest's verbose output, including the
# final counts, reaches the log.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_pre_commit_merge_gate.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_pre_commit_merge_gate ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
rc=0
python3 "$SCRIPT_DIR/test_pre_commit_merge_gate.py" -v || rc=$?
assert "tests/infra/test_pre_commit_merge_gate.py exits 0" test "$rc" -eq 0

test_summary
