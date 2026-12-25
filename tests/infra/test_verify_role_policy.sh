#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9103 (S18 η1): DA6's reachability rule over
# every verify role (docs/prds/offline-deep-test-lane.md DA6), read from
# `python3 -I -B scripts/verify.py --print-role-policy` and .config/nextest.toml.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: the member only runs read-only queries
# (--print-role-policy, a sourced filter lib) and reads tracked files.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_role_policy.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_role_policy ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_role_policy.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_role_policy.py"

test_summary
