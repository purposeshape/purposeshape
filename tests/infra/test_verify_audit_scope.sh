#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 9314 (S18 φ): scripts/reify_verify/auditscope.py
# reads crates/reify-audit/scope-predicates.toml, the file reify-audit embeds,
# to the same meaning, and selection picks the PTODO, PDIAG, PDOCCOVER and
# PDROP ratchet leaves by it.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py.
#
# CLASSIFIED `pool`: every scratch file (shared clone, private index copies)
# is private to its own tempdirs.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_verify_audit_scope.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_verify_audit_scope ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_verify_audit_scope.py exits 0" \
    python3 "$SCRIPT_DIR/test_verify_audit_scope.py"

test_summary
