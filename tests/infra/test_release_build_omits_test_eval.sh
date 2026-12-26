#!/usr/bin/env bash
# run-all-bucket: pool
# Every SCHEMAS entry in a non-test reify build names an annotation a user may
# write: reify-compiler's test-support feature, which carries the test-only
# @test_eval, reaches no non-test build. Thin wrapper; the check is
# test_release_build_omits_test_eval.py (stdlib unittest). Its static arm
# resolves the workspace's non-test features with `cargo tree --frozen`, so
# the locked inputs are fetched here first; its binary arm skips unless the
# trusted binary is a known non-test build.
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"
source "$SCRIPT_DIR/cargo_inputs_lib.sh"

echo "=== test_release_build_omits_test_eval ==="

assert "python3 is available" command -v python3

assert_infra_input "cargo fetch --locked obtains the locked inputs the non-test feature resolve reads (x86_64-unknown-linux-gnu)" \
    "$CARGO_INPUTS_UNAVAILABLE_RC" \
    cargo_inputs_fetch --target x86_64-unknown-linux-gnu --manifest-path "$REPO_ROOT/Cargo.toml"

assert "test_release_build_omits_test_eval.py exits 0" \
    python3 "$SCRIPT_DIR/test_release_build_omits_test_eval.py"

test_summary
