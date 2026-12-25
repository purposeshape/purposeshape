#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 7335: reify-jobserver.service's one rendering
# site (scripts/setup-dev.sh's sourceable library block) and
# scripts/redeploy-jobserver-unit.sh's live-unit corroboration.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every run uses its own scratch HOME, a recording
# systemctl stub first on PATH and scratch jobserver paths, so nothing reaches
# the user manager, ~/.config or the live /tmp/reify-jobserver-* files.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_redeploy_jobserver_unit.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_redeploy_jobserver_unit ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_redeploy_jobserver_unit.py exits 0" \
    python3 "$SCRIPT_DIR/test_redeploy_jobserver_unit.py"

test_summary
