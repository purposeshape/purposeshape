#!/usr/bin/env bash
# run-all-bucket: pool
# pool: stdlib unittest of cpu_gov_instrument.py over tempfile fixtures; no live PSI/cgroup read, no CPU burn.
#
# Infrastructure test for task 8707 (tests/infra/cpu_gov_instrument.py: the
# samplers, analyzers and CLI verbs of the cpu-load-governance gate's
# measurement instrument).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_cpu_gov_instrument.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_cpu_gov_instrument ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_cpu_gov_instrument.py exits 0" \
    python3 "$SCRIPT_DIR/test_cpu_gov_instrument.py"

test_summary
