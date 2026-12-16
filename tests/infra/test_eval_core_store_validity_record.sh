#!/usr/bin/env bash
# Gate: the code the eval-core store-validity check covers is as its coverage
# record (.claude/skills/eval-core-store-validity/coverage.toml) confirmed it.
# The assertions live in the same-stem .py (stdlib unittest); run_all.sh
# discovers only this wrapper, which runs each of its classes as one assert.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_eval_core_store_validity_record ==="

assert "python3 is available" command -v python3

assert "the record checker refuses drift and bad records on fixture trees" \
    python3 "$SCRIPT_DIR/test_eval_core_store_validity_record.py" RecordAgainstAFixtureTree

assert "every file .claude/skills/eval-core-store-validity/coverage.toml lists has its recorded blob" \
    python3 "$SCRIPT_DIR/test_eval_core_store_validity_record.py" CoveredCodeMatchesItsRecord

test_summary
