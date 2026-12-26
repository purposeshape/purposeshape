#!/usr/bin/env bash
# run-all-bucket: intra-run-serial
# test_spec_conformance_suite.sh (task #6909): same reason — its .py provisions
# reify-audit through reify_audit_guard rebuild-budget-safe, which may fork
# cargo build and mutate the lane-shared CoW target/. The bucket landed in the
# same diff as the member's wiring (esc-4914-162).
#
# Infrastructure test for task 6909 (spec-conformance leaf θ,
# docs/prds/v0_6/spec-conformance-suite.md): the suite's merge-time checks
# that no cargo test target can make — the anchor lint at branch scope
# (an explicit --base), PSPEC over the real tree, PSPEC seeded fire on mini
# repos, and probe (c), the heavy partition of the conformance crate.
#
# This wrapper is the member run_all.sh actually discovers (it globs
# `test_*.sh` only); the assertions live in the sibling .py, which states
# each leg and its fail-closed rules.
#
# CLASSIFIED `intra-run-serial`: the .py provisions reify-audit through
# scripts/reify-audit-freshness.sh's reify_audit_guard rebuild-budget-safe,
# which may fork `cargo build --release -p reify-audit` into the lane-shared
# CoW target/, the reason test_reify_audit_pdoccover.sh's row carries.
#
# Verifies that:
#   1. python3 is on PATH
#   2. tests/infra/test_spec_conformance_suite.py (stdlib unittest) exits 0

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_spec_conformance_suite ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_spec_conformance_suite.py exits 0" \
    python3 "$SCRIPT_DIR/test_spec_conformance_suite.py"

test_summary
