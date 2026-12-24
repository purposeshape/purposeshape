#!/usr/bin/env bash
# Every SCHEMAS entry in a non-test reify build names an annotation a user may
# write: the test-only @test_eval is reported unknown by the release binary.
# Thin wrapper; the check is test_release_build_omits_test_eval.py (stdlib
# unittest), which skips unless the trusted binary is a known non-test build.
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_release_build_omits_test_eval ==="

assert "python3 is available" command -v python3

assert "test_release_build_omits_test_eval.py exits 0" \
    python3 "$SCRIPT_DIR/test_release_build_omits_test_eval.py"

test_summary
