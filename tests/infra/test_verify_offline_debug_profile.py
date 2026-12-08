#!/usr/bin/env python3
"""
test_verify_offline_debug_profile.py — the offline deep lane runs the heavy test set in the debug profile as
well as in release, and its --confirm-failed answer names a debug red's profile (task 10837; PRD
docs/prds/offline-deep-test-lane.md DA3/DA6, docs/prds/v0_6/verify-structured-plan-and-role-table.md D3, D10).

The subject is scripts/run-offline-deep.sh run as dark-factory spawns it: executed from the root of
executor_harness's shared clone, on its stub farm, with no --profile, so the offline role's own default
chooses the profiles. A stub nextest reds in one profile's pass alone. Each recording run's manifests and
sidecars are carried into the confirm run that re-checks them, as dark-factory's detect run feeds its
confirm run. This module never imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_offline_debug_profile.sh.
"""

import json
import sys
import unittest
from collections.abc import Iterator, Mapping
from dataclasses import dataclass, replace
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    PROFILES,
    STILL_FAILING,
    Scenario,
    Side,
    apply_overlay,
    discard_farm,
    head_tree,
    nextest_reports_red_in,
    normalise_text,
    plan_steps,
    run_lane,
    stubbed,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402

TEST_ALL = ("test", "--scope", "all")
DETECT = ("--test-threads=1",)
CONFIRM = ("--test-threads=1", "--confirm-failed")
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")
DEBUG_ID_SUFFIX = " (debug profile)"
OFFLINE_WALL = "13h"
PASS_PHASES = {"debug_nextest": "debug", "release_nextest": "release"}


def tearDownModule():
    discard_clone()
    discard_farm()


def _confirm_knob(kind: str, profile: str) -> str:
    return f"REIFY_VERIFY_CONFIRM_{kind}_{profile.upper()}"


def _text(path: Path) -> str | None:
    return path.read_text(encoding="utf-8") if path.exists() else None


@dataclass(frozen=True)
class Recording:
    """What a lane run left, read before its scratch dir is deleted; a file the run never wrote is None."""

    stub_log: str
    manifests: Mapping[str, str | None]
    sidecars: Mapping[str, str | None]

    @property
    def nextest_runs(self) -> tuple[str, ...]:
        return tuple(line for line in self.stub_log.splitlines() if line.startswith("cargo nextest run "))

    def manifest_ids(self, profile: str) -> list[str]:
        return sorted(line for line in (self.manifests[profile] or "").splitlines() if line)


def _recording(side: Side) -> Recording:
    return Recording(
        stub_log=_text(side.root / "stub.log") or "",
        manifests={profile: _text(side.confirm_manifest(profile)) for profile in PROFILES},
        sidecars={profile: _text(side.confirm_sidecar(profile)) for profile in PROFILES},
    )


def _record(red_in: str) -> tuple[Side, Recording]:
    """A detect run of the lane whose stub nextest reds in `red_in`'s pass alone."""
    seen = []
    side = run_lane(
        stubbed(f"a lane run whose {red_in} pass reds", *DETECT, setup=nextest_reports_red_in(red_in)),
        keep=lambda ran: seen.append(_recording(ran)),
    )
    return side, seen[0]


def _confirm(red_in: str, recording: Recording) -> Side:
    """A confirm run of the lane over `recording`'s manifests and sidecars, its stub nextest still red in
    `red_in`'s pass alone; its two streams merged, as dark-factory reads them."""
    reds = nextest_reports_red_in(red_in)

    def setup(inputs: Path) -> dict[str, str]:
        env = reds(inputs)
        for kind, texts in (("MANIFEST", recording.manifests), ("SIDECAR", recording.sidecars)):
            for profile, text in texts.items():
                if text is not None:
                    carried = inputs / f"recorded-{kind.lower()}-{profile}"
                    carried.write_text(text, encoding="utf-8")
                    env[_confirm_knob(kind, profile)] = str(carried)
        return env

    return run_lane(stubbed(f"a lane confirm of a {red_in} red", *CONFIRM, setup=setup), merged=True)


def _nodes(command, type_name: str) -> Iterator[dict]:
    """Each node of a step's command record whose type is `type_name`, outermost first."""
    match command:
        case dict():
            if command.get("type") == type_name:
                yield command
            for value in command.values():
                yield from _nodes(value, type_name)
        case list():
            for item in command:
                yield from _nodes(item, type_name)


@dataclass(frozen=True)
class HeavyPass:
    """One CARGO step of the lane's plan and the confirm recording that wraps its nextest run."""

    step: dict
    recorded: dict

    @property
    def flags(self) -> dict:
        return self.recorded["run"]["flags"]


def _lane_plan(scenario: Scenario) -> tuple[Side, list[dict]]:
    side = run_lane(replace(scenario, argv=(*scenario.argv, "--print-plan=json")))
    if side.outcome.returncode != 0:
        raise AssertionError(f"premise: the lane plans\n{side.outcome.stderr}")
    return side, [json.loads(line) for line in side.outcome.stdout.splitlines()]


class TestOfflineLaneRunsTheHeavySetInBothProfiles(unittest.TestCase):
    """The lane's own default runs a debug heavy pass, then the release one, both to the end; each records
    its own manifest, and a confirm names a debug red's profile while a release red stays bare."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([OFFLINE_PLAN])
        cls.plan_side, records = _lane_plan(stubbed("the lane's plan", *DETECT))
        cls.passes = [
            HeavyPass(step, next(_nodes(step["command"], "ConfirmRecorded")))
            for step in plan_steps(records)
            if step["kind"] == "cargo"
        ]
        cls.recorded = {profile: _record(profile) for profile in PROFILES}
        cls.confirmed = {profile: _confirm(profile, cls.recorded[profile][1]) for profile in PROFILES}

    def test_a_debug_red_fails_the_lane_run(self):
        side, _ = self.recorded["debug"]
        self.assertEqual(side.outcome.returncode, 100, side.outcome.stderr)

    def test_the_release_pass_runs_after_the_debug_red(self):
        side, seen = self.recorded["debug"]
        self.assertEqual(len(seen.nextest_runs), 2, seen.stub_log + side.outcome.stderr)
        self.assertNotIn(" --release ", f"{seen.nextest_runs[0]} ")
        self.assertIn(" --release ", f"{seen.nextest_runs[1]} ")

    def test_the_debug_manifest_names_the_debug_reds(self):
        _, seen = self.recorded["debug"]
        self.assertEqual(seen.manifest_ids("debug"), sorted(STILL_FAILING), seen.manifests)

    def test_the_debug_sidecar_pins_heads_tree_for_the_debug_profile(self):
        _, seen = self.recorded["debug"]
        self.assertIsNotNone(seen.sidecars["debug"], "the debug sidecar is written")
        stamp = json.loads(seen.sidecars["debug"])
        self.assertEqual((stamp["profiles"], stamp["tree_oid"]), ("debug", head_tree()))

    def test_the_release_manifest_is_written_empty(self):
        _, seen = self.recorded["debug"]
        self.assertEqual(seen.manifests["release"], "")

    def test_a_confirm_names_each_debug_red_by_profile(self):
        outcome = self.confirmed["debug"].outcome
        expected = "".join(f"{name}{DEBUG_ID_SUFFIX}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((outcome.returncode, outcome.stdout), (100, expected))

    def test_a_confirm_prints_a_release_red_bare(self):
        outcome = self.confirmed["release"].outcome
        expected = "".join(f"{name}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((outcome.returncode, outcome.stdout), (100, expected))

    def test_the_plan_runs_a_debug_then_a_release_heavy_only_pass(self):
        self.assertEqual([heavy_pass.step["phase"] for heavy_pass in self.passes], list(PASS_PHASES))
        self.assertEqual([heavy_pass.flags["heavy"] for heavy_pass in self.passes], ["only", "only"])

    def test_both_passes_defer_their_failure(self):
        self.assertEqual([heavy_pass.step["defers_failure"] for heavy_pass in self.passes], [True, True])

    def test_only_the_release_pass_runs_ignored_tests(self):
        self.assertEqual(
            {heavy_pass.step["phase"]: heavy_pass.flags["run_ignored"] for heavy_pass in self.passes},
            {"debug_nextest": False, "release_nextest": True},
        )

    def test_both_passes_take_the_offline_wall(self):
        self.assertEqual([heavy_pass.recorded["run"]["wall"] for heavy_pass in self.passes], [OFFLINE_WALL] * 2)

    def test_each_pass_records_to_its_own_profiles_manifest(self):
        root = self.plan_side.root
        expected = [
            (
                profile,
                normalise_text(str(self.plan_side.confirm_manifest(profile)), root),
                normalise_text(str(self.plan_side.confirm_sidecar(profile)), root),
            )
            for profile in PASS_PHASES.values()
        ]
        recorded = [
            (heavy_pass.recorded["profile"], heavy_pass.recorded["manifest"], heavy_pass.recorded["sidecar"])
            for heavy_pass in self.passes
        ]
        self.assertEqual(recorded, expected)


if __name__ == "__main__":
    unittest.main(verbosity=2)
