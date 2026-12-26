#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 11729: the narrow merge gate's docs allowlist in
# dark-factory-orchestrator.yaml is reader-censused. Every live read of an
# admitted docs path is forced to the full gate or covered by an infra-map row
# the narrow docs command runs, and every .rs a test reads as text is forced
# (docs/notes/narrow-merge-gate.md).
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: it reads the yaml and the tracked tree and asks
# scripts/verify-pipeline-guard.sh, all read-only; it writes nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_narrow_merge_gate_policy.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_narrow_merge_gate_policy ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_narrow_merge_gate_policy.py exits 0" \
    python3 "$SCRIPT_DIR/test_narrow_merge_gate_policy.py"

test_summary
