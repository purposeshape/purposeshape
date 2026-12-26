#!/usr/bin/env bash
# run-all-bucket: pool
# Gate: the code each skill's check covers is as that skill's coverage record
# (every .claude/skills/*/coverage.toml) confirmed it.
# The assertions live in the same-stem .py (stdlib unittest); run_all.sh
# discovers only this wrapper, which runs each of its classes as one assert.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_skill_coverage_records ==="

assert "python3 is available" command -v python3

assert "the record checker refuses drift and bad records on fixture trees" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" RecordAgainstAFixtureTree

assert "the gate finds each skill's record and fails the records a change reaches, on fixture trees" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" GateOverAFixtureSkillsTree

assert "a record a change to which selects no test matching the gate fails, on fixture trees" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" SelectionOverAFixtureSkillsTree

assert "every file each .claude/skills/*/coverage.toml lists has its recorded blob" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" CoveredCodeMatchesItsRecord

assert "a change to each .claude/skills/*/coverage.toml selects this gate at task tier" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" EveryRecordSelectsTheGate

assert "a change to the gate's .py or to the planner module it imports selects this gate at task tier" \
    python3 "$SCRIPT_DIR/test_skill_coverage_records.py" GateInputsSelectTheGate

test_summary
