#!/usr/bin/env bash
# run-all-bucket: pool
# pool: the real deploy script against a temp unit file, a stub cargo, a stub systemctl and a stub MCP server; HOME in its own temp dir.
#
# Infrastructure test for task 7192 (scripts/deploy-reify-audit-predone-hook.sh
# delegates its install to scripts/reify-audit-reinstall.sh) and task 11342 (its
# step 4 writes fused-memory's predone-hook-reify.conf drop-in, not the unit).
#
# This wrapper is the member run_all.sh actually discovers: it globs
# `test_*.sh` only. The real assertions live in the sibling .py; without this
# file they would be silently never run, reading as coverage while asserting
# nothing.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_deploy_reify_audit_predone_hook.py (stdlib unittest) exits 0
#   3. scripts/deploy-reify-audit-predone-hook.sh --help exits 0 (CLI smoke)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_deploy_reify_audit_predone_hook ==="

# ── Preflight ──────────────────────────────────────────────────────────────
assert "python3 is available" command -v python3

# ── Unit tests ────────────────────────────────────────────────────────────
assert "tests/infra/test_deploy_reify_audit_predone_hook.py exits 0" \
    python3 "$SCRIPT_DIR/test_deploy_reify_audit_predone_hook.py"

# ── CLI smoke ─────────────────────────────────────────────────────────────
assert "scripts/deploy-reify-audit-predone-hook.sh --help exits 0" \
    bash "$ROOT/scripts/deploy-reify-audit-predone-hook.sh" --help

test_summary
