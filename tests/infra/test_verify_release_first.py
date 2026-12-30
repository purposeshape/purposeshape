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
steps ran and with what status. TestReleaseFirstPlan composes the same plan in
process: only set-up runs ahead of the release build, and the role's
release_first field moves steps without adding or dropping one.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_release_first.sh.
"""

import dataclasses
import json
import sys
import unittest
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(INFRA_DIR.parents[1] / "scripts"))
from executor_harness import (  # noqa: E402
    BUILD_FAILED,
    NODE_RUNNER,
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
    tool_knob,
)
from scope_record_harness import base_env, discard_clone, the_clone  # noqa: E402
from verify_plan_builders import lint_inputs, region_inputs  # noqa: E402

from reify_verify import build, policy, testregion  # noqa: E402
from reify_verify.gatepaths import RUN_ALL  # noqa: E402
from reify_verify.invocation import Action  # noqa: E402
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import Step  # noqa: E402
from reify_verify.policy import Role, RolePolicy  # noqa: E402
from reify_verify.render import render_step  # noqa: E402

TESTS_FAILED = 100


def tearDownModule():
    discard_clone()
    discard_farm()


def checkpoint_run(label: str, setup: Setup | None = None, **env: str) -> Scenario:
    """The review checkpoint's background run, with `setup` or `env`'s stub knobs deciding what reds."""
    return stubbed(
        label, "test", "--scope", "branch", "--include-infra", DF_VERIFY_ROLE="background", setup=setup, **env
    )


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
        "nothing": checkpoint_run("nothing reds"),
        "node lane": checkpoint_run("the node lane reds", **{tool_knob(NODE_RUNNER): "1"}),
        "infra pool": checkpoint_run("the infra pool reds", **{tool_knob(RUN_ALL.path): "1"}),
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

    def test_a_green_run_runs_every_step(self):
        ran = self.ran["nothing"]
        self.assertEqual(ran.outcome.returncode, 0, ran.outcome.stderr)
        for phase in ("release_nextest", "debug_nextest", "gui_feature_nextest", "gui_node", "infra_pool"):
            with self.subTest(phase=phase):
                self.assertIn(phase, ran.statuses)
        self.assertEqual({status for statuses in ran.statuses.values() for status in statuses}, {0}, ran.statuses)

    def test_a_red_node_lane(self):
        statuses = self.assert_red("node lane", 1)
        self.assertIn(1, statuses["gui_node"])
        self.assertEqual(statuses["release_nextest"], (0,))
        self.assertEqual(statuses["infra_pool"], (None,))

    def test_a_red_infra_pool(self):
        statuses = self.assert_red("infra pool", 1)
        self.assertEqual(statuses["infra_pool"], (1,))
        self.assertEqual(statuses["release_nextest"], (0,))
        self.assertEqual(statuses["debug_nextest"], (0,))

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
        for never_started in ("debug_nextest_build", "infra_pool"):
            with self.subTest(phase=never_started):
                self.assertEqual(statuses[never_started], (None,))


SET_UP_PHASES = frozenset(
    {
        Phase.PREFLIGHT,
        Phase.MESH_WORKER_PREBUILD,
        Phase.PSI_GATE,
        Phase.COMPILE_GATE,
        Phase.TEST_SLOT_ACQUIRE,
        Phase.BOOKKEEPING,
    }
)


class TestReleaseFirstPlan(unittest.TestCase):
    """The background test plan, composed over the real tree: what release_first moves."""

    @classmethod
    def setUpClass(cls):
        cls.inputs = lint_inputs(base_env(DF_VERIFY_ROLE="background"))

    def composed(self, role_policy: RolePolicy) -> tuple[Step, ...]:
        """The background test plan's steps, its region included, under `role_policy`."""
        region = testregion.resolve(region_inputs(Role.BACKGROUND, role_policy=role_policy))
        self.assertIsInstance(region, testregion.TestRegion, "premise: the background region resolves")
        return build.build_steps(
            dataclasses.replace(
                self.inputs, families=build.Families.of(Action.TEST), role_policy=role_policy, test_region=region
            )
        )

    def test_only_set_up_runs_ahead_of_the_release_build(self):
        phases = [step.phase for step in self.composed(policy.ROLE_TABLE[Role.BACKGROUND])]
        ahead = phases[: phases.index(Phase.RELEASE_NEXTEST_BUILD)]
        self.assertEqual(set(ahead) - SET_UP_PHASES, set(), ahead)

    def test_the_field_reorders_the_plan_and_adds_and_drops_nothing(self):
        release_first = policy.ROLE_TABLE[Role.BACKGROUND]
        moved = [render_step(step) for step in self.composed(release_first)]
        usual = [render_step(step) for step in self.composed(dataclasses.replace(release_first, release_first=False))]
        self.assertEqual(sorted(moved), sorted(usual))
        self.assertNotEqual(moved, usual)


if __name__ == "__main__":
    unittest.main()
