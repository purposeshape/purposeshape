#!/usr/bin/env bash
# run-all-bucket: pool
# pool: reads run-all-classification.manifest only, asserting test_cpu_load_governance.sh's bucket by name.
#
# Infrastructure test for task 8707 (moved out of test_cpu_load_governance.sh's
# Cycle CLASSIFY): test_cpu_load_governance.sh is declared host-exclusive, and
# not pool, in tests/infra/run-all-classification.manifest (task 4997 moved it
# back to host-exclusive). It names that file, not itself; this satellite only
# reads files, so it is a pool member of its own. Whole-manifest drift
# (declared union == discovered set, no overlap, every entry resolves) is
# tests/infra/test_run_all_classification.sh's job.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

CLASSIFICATION_LIB="$SCRIPT_DIR/run-all-classification-lib.sh"
GOVERNANCE_SUITE="test_cpu_load_governance.sh"
DEFLAKE_SUITE="test_cpu_load_governance_deflake.sh"

echo "=== test_cpu_load_governance_classify ==="

if [ ! -f "$CLASSIFICATION_LIB" ]; then
    echo "  SKIP CLASSIFY: run-all-classification-lib.sh not found at $CLASSIFICATION_LIB"
else
    assert "CLASSIFY-1: ${GOVERNANCE_SUITE} is declared host-exclusive in run-all-classification.manifest" \
        bash -c '
            source "$1"
            members="$(classification_bucket host-exclusive "$3")"
            grep -qxF -- "$2" <<< "$members"
        ' _ "$CLASSIFICATION_LIB" "$GOVERNANCE_SUITE" "$SCRIPT_DIR"

    assert "CLASSIFY-2: ${GOVERNANCE_SUITE} is NOT declared pool in run-all-classification.manifest" \
        bash -c '
            source "$1"
            members="$(classification_bucket pool "$3")"
            ! grep -qxF -- "$2" <<< "$members"
        ' _ "$CLASSIFICATION_LIB" "$GOVERNANCE_SUITE" "$SCRIPT_DIR"

    # Moved from test_run_all_classification.sh's Test 7 (task 9303): the
    # deflake harness sibling does the same real CPU burn, so it stays
    # host-exclusive with its suite.
    assert "CLASSIFY-3: ${DEFLAKE_SUITE} is declared host-exclusive" \
        bash -c '
            source "$1"
            members="$(classification_bucket host-exclusive "$3")"
            grep -qxF -- "$2" <<< "$members"
        ' _ "$CLASSIFICATION_LIB" "$DEFLAKE_SUITE" "$SCRIPT_DIR"
fi

test_summary
