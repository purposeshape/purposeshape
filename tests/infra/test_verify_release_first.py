#!/usr/bin/env python3
"""
test_verify_release_first.py — a background verify takes its release-sensitive pass first (task 13144).

A verify run stops at its first red step, so the plan's order decides what a
red run still reports. The release pass is the one thing a background run
supplies after a delta-clean merge skipped its own (backstop 2,
docs/prds/merge-gate-riders.md §5.4), so no other check may cost the run its
release result.

TestARedCheckKeepsTheReleaseResult drives the command dark-factory's review
checkpoint runs, `verify.py test --scope branch --include-infra` as role
background, in executor_harness's shared clone on its stub farm, with one
phase red per scenario, and reads from the run's own ledger record which
steps ran and with what status.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_release_first.sh.
"""

import json
import sys
import unittest
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    BUILD_FAILED,
    Outcome,
    Scenario,
    Setup,
    Side,
    apply_overlay,
    builds_feed_their_passes,
    discard_farm,
    failed_lines,
    nextest_reports_red_in,
    plant_release_artifacts,
    run_many_py,
    stubbed,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402

TESTS_FAILED = 100


def tearDownModule():
    discard_clone()
    discard_farm()


def checkpoint_run(label: str, setup: Setup | None = None) -> Scenario:
    """The review checkpoint's background run, with `setup` deciding what reds."""
    return stubbed(label, "test", "--scope", "branch", "--include-infra", DF_VERIFY_ROLE="background", setup=setup)


@dataclass(frozen=True)
class Ran:
    """A run's outcome, and the status of each planned step by ledger phase, in plan order; None: never started."""

    outcome: Outcome
    statuses: Mapping[str, tuple[int | None, ...]]


def step_statuses(side: Side) -> dict[str, tuple[int | None, ...]]:
    """Each phase's step statuses in the run's one ledger record, read while the ledger is on disk."""
    (line,) = side.run_ledger.read_text(encoding="utf-8").splitlines()
    statuses: dict[str, tuple[int | None, ...]] = {}
    for step in json.loads(line)["steps"]:
        statuses[step["phase"]] = (*statuses.get(step["phase"], ()), step["rc"])
    return statuses


class TestARedCheckKeepsTheReleaseResult(unittest.TestCase):
    """The first red step ends the run, and a red step other than the release pass's leaves that pass run."""

    SCENARIOS = {
        "debug pass": checkpoint_run("the debug pass reds", nextest_reports_red_in("debug")),
        "debug build": checkpoint_run("the debug build reds", builds_feed_their_passes("debug", BUILD_FAILED)),
        "release pass": checkpoint_run("the release pass reds", nextest_reports_red_in("release")),
    }

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay(cls.SCENARIOS.values())
        ran = run_many_py(cls.SCENARIOS.values(), step_statuses)
        cls.ran = {name: Ran(side.outcome, statuses) for name, (side, statuses) in zip(cls.SCENARIOS, ran)}

    def assert_red(self, name: str, status: int) -> Mapping[str, tuple[int | None, ...]]:
        """The scenario's run exited `status` at one red step; its step statuses."""
        ran = self.ran[name]
        self.assertEqual(ran.outcome.returncode, status, ran.outcome.stderr)
        self.assertEqual(len(failed_lines(ran.outcome)), 1, ran.outcome.stderr)
        return ran.statuses

    def test_a_red_debug_pass(self):
        statuses = self.assert_red("debug pass", TESTS_FAILED)
        self.assertEqual(statuses["debug_nextest"], (TESTS_FAILED,))
        self.assertEqual(statuses["release_nextest"], (0,))

    def test_a_red_debug_build(self):
        statuses = self.assert_red("debug build", BUILD_FAILED)
        self.assertEqual(statuses["debug_nextest_build"], (BUILD_FAILED,))
        self.assertEqual(statuses["release_nextest"], (0,))

    def test_a_red_release_pass_still_ends_the_run(self):
        statuses = self.assert_red("release pass", TESTS_FAILED)
        self.assertEqual(statuses["release_nextest"], (TESTS_FAILED,))
        self.assertEqual(statuses["debug_nextest_build"], (None,))


if __name__ == "__main__":
    unittest.main()
