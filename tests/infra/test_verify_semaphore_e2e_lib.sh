#!/usr/bin/env bash
# run-all-bucket: pool
# pool: sources the lib into throwaway bash processes under private temp dirs; runs no real verify.sh.
# Infrastructure test for task 9114: the source contract of
# verify_semaphore_e2e_lib.sh, the hermetic verify harness of the
# test_verify_semaphore_e2e*.sh members.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# test_*.sh only); the assertions live in the sibling .py. Guards that
# sourcing the lib returns control, installs no EXIT trap, leaves the shell's
# options and open fds unchanged and creates nothing under TMPDIR, and that the
# sourced helpers need no caller global: each slot driver spawns the verify.sh
# of the lib's own root.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_semaphore_e2e_lib ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_verify_semaphore_e2e_lib.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_semaphore_e2e_lib.py"

test_summary
