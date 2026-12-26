#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 11384: tests/infra/cargo_metadata_replay.py, the
# PATH farm whose `cargo` replays a `cargo metadata` answer captured earlier in
# the same run, only while the argv, cwd, cargo-relevant env, the tree's path
# listing and every manifest, lock, toolchain and cargo-config file match.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which runs `cargo`
# as a subprocess under the replay's env, mostly with a fake real cargo behind
# the farm, and against the real cargo over a toy workspace when one resolves.
#
# CLASSIFIED `pool`: every tree, farm, store and CARGO_HOME is private to the
# test's own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_cargo_metadata_replay.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_cargo_metadata_replay ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_cargo_metadata_replay.py exits 0" \
    python3 "$SCRIPT_DIR/test_cargo_metadata_replay.py"

test_summary
