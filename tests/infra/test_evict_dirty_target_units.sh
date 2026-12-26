#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for tasks 10152 and 9712 (scripts/evict-dirty-target-units.py,
# the promote-time eviction of build-script runs and compile units the build
# root's cargo would rerun or rebuild, called by refresh-warm-base.sh Step 3c).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing. It also runs the suite of scripts/cargo_depinfo.py, the dep-info
# codec the evictor imports.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_evict_dirty_target_units.py (stdlib unittest) exits 0
#   3. tests/infra/test_cargo_depinfo.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_evict_dirty_target_units ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_evict_dirty_target_units.py exits 0" \
    python3 "$SCRIPT_DIR/test_evict_dirty_target_units.py"
assert "tests/infra/test_cargo_depinfo.py exits 0" \
    python3 "$SCRIPT_DIR/test_cargo_depinfo.py"

test_summary
