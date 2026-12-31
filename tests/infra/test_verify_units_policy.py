#!/usr/bin/env python3
"""
test_verify_units_policy.py — verify-units.toml, reify's policy for
dark-factory's test-unit cache (task 12929, skip-unchanged-tests β2; PRD
docs/prds/v0_6/skip-unchanged-tests.md, decision 6; the grammar is dark-factory's
plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4 "Policy").

dark-factory's loader refuses a policy it does not know in full, and then the
cache is off for the whole session with one line to say so. The gate runs no
dark-factory code, so the grammar is restated here. A fixed or removed variable
hides a difference between two runs, so a row whose variable nothing sets any
more is dead text that a later reader would trust: each name has to be one this
repository's sources name, one nextest sets (test_test_programs_build.py reads
those off a real run), or one of SET_ELSEWHERE.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_units_policy.sh.
"""

import subprocess
import sys
import tomllib
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from canon_run import CANON_DEFAULT  # noqa: E402
from reify_verify import journal, knobs, policy, testunits  # noqa: E402

# The keys of each kind of row, all of them required.
ROW_KEYS = {
    "fix": {"name", "value", "reason"},
    "remove": {"name", "reason"},
    "ignore": {"path", "reason"},
    "never_trace": {"unit", "reason", "owner"},
    "never_record_build": {"program", "reason", "owner"},
}
# The variables no file of this repository sets or reads, and what sets each.
SET_ELSEWHERE = {
    "INVOCATION_ID": "systemd, on every service and systemd-run unit",
    "JOURNAL_STREAM": "systemd, when a unit's output goes to the journal",
    "PYTEST_DEBUG_TEMPROOT": "dark-factory, on every command it dispatches",
    "SSH_CLIENT": "sshd",
    "SSH_CONNECTION": "sshd",
    "SYSTEMD_EXEC_PID": "systemd, on every unit",
    "XDG_SESSION_ID": "pam_systemd, on every login",
}
NEXTEST_PREFIX = "NEXTEST_"
# Prose naming a variable is no source of it. tests/ holds readers and fixtures, but run_all.sh is product code.
SOURCES = (".", ":!docs", ":!review", ":!tests", ":!*.md", f":!{testunits.POLICY_FILE}")
RUN_ALL = "tests/infra/run_all.sh"


def named_in_sources(name: str) -> bool:
    """Whether a tracked source file names the variable as a word."""
    for paths in (SOURCES, (RUN_ALL,)):
        found = subprocess.run(
            ["git", "grep", "-qwF", "-e", name, "--", *paths], cwd=REPO_ROOT, capture_output=True, text=True
        )
        if found.returncode == 0:
            return True
        if found.returncode != 1:
            raise AssertionError(f"git grep {name}: exit {found.returncode}: {found.stderr}")
    return False


class PolicyCase(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.policy = tomllib.loads((REPO_ROOT / testunits.POLICY_FILE).read_text(encoding="utf-8"))

    def names(self, *kinds: str) -> list[str]:
        return [row["name"] for kind in kinds for row in self.policy.get(kind, [])]


class TestGrammar(PolicyCase):
    """(1), (2) The file is one dark-factory's loader takes: df.verify-policy/1."""

    def test_the_top_level(self):
        self.assertEqual(self.policy["schema"], "df.verify-policy/1")
        self.assertEqual(set(self.policy) - set(ROW_KEYS) - {"schema", "second_roots"}, set())

    def test_the_checkouts_second_root_is_the_canonical_build_path(self):
        self.assertEqual(self.policy["second_roots"], [CANON_DEFAULT])

    def test_every_row_has_its_kinds_keys_and_a_reason(self):
        for kind, keys in ROW_KEYS.items():
            for row in self.policy.get(kind, []):
                with self.subTest(kind=kind, row=row):
                    self.assertEqual(set(row), keys)
                    for key in keys - {"owner", "value"}:
                        self.assertTrue(isinstance(row[key], str) and row[key].strip(), key)
                    if "value" in keys:
                        self.assertIsInstance(row["value"], str)
                    if "owner" in keys:
                        self.assert_owner(row["owner"])

    def assert_owner(self, owner: dict) -> None:
        """A row that can hide an input for good names a live task or a ratification (INV-12), never both."""
        self.assertEqual(len(owner), 1, owner)
        ((kind, value),) = owner.items()
        if kind == "task":
            self.assertTrue(isinstance(value, int) and value > 0, owner)
        else:
            self.assertEqual(kind, "ratification", owner)
            self.assertTrue(isinstance(value, str) and value, owner)

    def test_no_variable_is_named_twice_and_none_is_the_sessions(self):
        names = self.names("fix", "remove")
        self.assertTrue(names)
        self.assertEqual(sorted(names), sorted(set(names)))
        self.assertEqual([name for name in names if name.startswith(testunits.CLIENT_ENV)], [])


class TestVariables(PolicyCase):
    """(3), (4) Each row's variable is one something sets, and the fixed values mean what their readers need."""

    def test_the_variables_set_outside_this_repository_are_exactly_those_accounted_for(self):
        unaccounted = {
            name for name in self.names("fix", "remove")
            if not name.startswith(NEXTEST_PREFIX) and not named_in_sources(name)
        }
        self.assertEqual(unaccounted, set(SET_ELSEWHERE))

    def test_the_role_is_fixed_to_a_role(self):
        fixed = {row["name"]: row["value"] for row in self.policy["fix"]}
        self.assertEqual(policy.parse_role(fixed["DF_VERIFY_ROLE"]), policy.Role.TASK)

    def test_a_verify_a_test_starts_still_knows_it_is_nested(self):
        """With no run id it would be a top-level run, and write the main checkout's ledger."""
        fixed = {row["name"]: row["value"] for row in self.policy["fix"]}
        run_id = knobs.RUN_ID.name
        opened = journal.open_journal((object(),), None, {run_id: fixed[run_id]}, REPO_ROOT)
        self.assertIsInstance(opened, journal.NoJournal)


if __name__ == "__main__":
    unittest.main()
