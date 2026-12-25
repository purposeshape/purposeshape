#!/usr/bin/env python3
"""
test_verify_offline_debug_profile.py — the offline deep lane runs the heavy test set in the debug profile as
well as in release, and its --confirm-failed answer names a debug red's profile (task 10837; PRD
docs/prds/offline-deep-test-lane.md DA3/DA6, docs/prds/v0_6/verify-structured-plan-and-role-table.md D3, D10).

The subject is scripts/run-offline-deep.sh run as dark-factory spawns it: executed from the root of
executor_harness's shared clone, on its stub farm, with no --profile, so the offline role's own default
chooses the profiles. A stub nextest reds in one profile's pass alone. Each recording run's manifests and
sidecars are carried into the confirm run that re-checks them, as dark-factory's detect run feeds its
confirm run. A debug pass whose build fails records nothing, so a debug manifest pinned to another tree
outlives it; the confirm still answers with the release reds. A red gui vitest step, the plan's first
test step, keeps neither heavy pass from running (task 12235). This module never imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_offline_debug_profile.sh.
"""

import json
import sys
import unittest
from collections.abc import Collection, Iterator, Mapping
from dataclasses import dataclass, replace
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    BUILD_FAILED,
    FAILED_PREFIX,
    NODE_RUNNER,
    PROFILES,
    RECORDED,
    STILL_FAILING,
    ConfirmFile,
    Scenario,
    Side,
    apply_overlay,
    combined,
    discard_farm,
    failed_lines,
    head_tree,
    nextest_reports_red_in,
    normalise_text,
    plan_steps,
    plant_recording,
    run_lane,
    stubbed,
    tool_knob,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402

TEST_ALL = ("test", "--scope", "all")
DETECT = ("--test-threads=1",)
CONFIRM = ("--test-threads=1", "--confirm-failed")
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")
DEBUG_ID_SUFFIX = " (debug profile)"
OFFLINE_WALL = "13h"
PASS_PHASES = {"debug_nextest": "debug", "release_nextest": "release"}
ANOTHER_TREE = "1" * 40
GUI_RED = 3
GUI_STEP_TEXT = "gui-vitest-run.sh"


def tearDownModule():
    discard_clone()
    discard_farm()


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
        """The stub log's `cargo nextest run` calls that run tests; the debug pass's `--no-run` build runs none."""
        return tuple(
            line for line in self.stub_log.splitlines()
            if line.startswith("cargo nextest run ") and not line.startswith("cargo nextest run --no-run ")
        )

    def manifest_ids(self, profile: str) -> list[str]:
        return sorted(line for line in (self.manifests[profile] or "").splitlines() if line)


def _recording(side: Side, planted: Collection[str] = ()) -> Recording:
    """What `side` recorded; a profile in `planted` read where plant_recording wrote it in the inputs."""

    def texts(kind: ConfirmFile) -> dict[str, str | None]:
        return {
            profile: _text(kind.under(side.inputs if profile in planted else side.root, profile))
            for profile in PROFILES
        }

    return Recording(
        stub_log=_text(side.root / "stub.log") or "",
        manifests=texts(ConfirmFile.MANIFEST),
        sidecars=texts(ConfirmFile.SIDECAR),
    )


def _record(red_in: str) -> tuple[Side, Recording]:
    """A detect run of the lane whose stub nextest reds in `red_in`'s pass alone."""
    seen = []
    side = run_lane(
        stubbed(f"a lane run whose {red_in} pass reds", *DETECT, setup=nextest_reports_red_in(red_in)),
        keep=lambda ran: seen.append(_recording(ran)),
    )
    return side, seen[0]


def _record_over_a_stale_debug_manifest() -> tuple[Side, Recording]:
    """A detect run of the lane whose debug pass fails to build and whose release pass reds, over a debug
    manifest and sidecar a recording on another tree left."""
    breaks = nextest_reports_red_in("release", other_builds=False)

    def setup(inputs: Path) -> dict[str, str]:
        return {**breaks(inputs), **plant_recording(inputs, "debug", RECORDED, ANOTHER_TREE)}

    seen = []
    side = run_lane(
        stubbed("a lane run whose debug build fails over a stale manifest", *DETECT, setup=setup),
        keep=lambda ran: seen.append(_recording(ran, planted=("debug",))),
    )
    return side, seen[0]


@dataclass(frozen=True)
class Confirmation:
    """A confirm run's outcome, its two streams merged, and the private log it wrote."""

    side: Side
    log: str


def _confirm(red_in: str, recording: Recording) -> Confirmation:
    """A confirm run of the lane over `recording`'s manifests and sidecars, its stub nextest still red in
    `red_in`'s pass alone; its two streams merged, as dark-factory reads them."""
    reds = nextest_reports_red_in(red_in)

    def setup(inputs: Path) -> dict[str, str]:
        env = reds(inputs)
        for kind, texts in ((ConfirmFile.MANIFEST, recording.manifests), (ConfirmFile.SIDECAR, recording.sidecars)):
            for profile, text in texts.items():
                if text is not None:
                    carried = kind.under(inputs, profile)
                    carried.write_text(text, encoding="utf-8")
                    env[kind.knob(profile)] = str(carried)
        return env

    logs = []
    side = run_lane(
        stubbed(f"a lane confirm of a {red_in} red", *CONFIRM, setup=setup),
        keep=lambda ran: logs.append(_text(ran.confirm_log) or ""),
        merged=True,
    )
    return Confirmation(side, logs[0])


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
    """One nextest-pass step of the lane's plan and the confirm recording that wraps its nextest run."""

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
            if step["phase"] in PASS_PHASES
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
        outcome = self.confirmed["debug"].side.outcome
        expected = "".join(f"{name}{DEBUG_ID_SUFFIX}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((outcome.returncode, outcome.stdout), (100, expected))

    def test_a_confirm_prints_a_release_red_bare(self):
        outcome = self.confirmed["release"].side.outcome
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


class TestAStaleManifestHidesNoRed(unittest.TestCase):
    """A debug pass whose build fails records nothing, so a debug manifest pinned to another tree outlives
    the run; a confirm still prints the release reds, and only its log names the debug profile's refusal."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([OFFLINE_PLAN])
        cls.side, cls.recording = _record_over_a_stale_debug_manifest()
        cls.confirmed = _confirm("release", cls.recording)

    def test_the_lane_run_fails_with_the_debug_build_status(self):
        self.assertEqual(self.side.outcome.returncode, BUILD_FAILED, self.side.outcome.stderr)

    def test_the_stale_debug_recording_is_left_as_it_was(self):
        self.assertEqual(self.recording.manifest_ids("debug"), sorted(RECORDED))
        self.assertEqual(json.loads(self.recording.sidecars["debug"])["tree_oid"], ANOTHER_TREE)

    def test_the_release_manifest_names_the_release_reds(self):
        self.assertEqual(self.recording.manifest_ids("release"), sorted(STILL_FAILING), self.recording.manifests)

    def test_a_confirm_prints_the_release_reds(self):
        outcome = self.confirmed.side.outcome
        expected = "".join(f"{name}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((outcome.returncode, outcome.stdout), (100, expected), self.confirmed.log)

    def test_the_confirm_log_names_the_debug_refusal(self):
        refusals = [line for line in self.confirmed.log.splitlines() if "tree drift — the debug manifest" in line]
        self.assertEqual(len(refusals), 1, self.confirmed.log)
        self.assertIn(ANOTHER_TREE, refusals[0])


def _gui_runner_reds(inputs: Path) -> dict[str, str]:
    """The overlay stub of scripts/gui-vitest-run.sh exits GUI_RED, a status no other step uses."""
    return {tool_knob(NODE_RUNNER, "RC"): str(GUI_RED)}


def _stale_recordings(inputs: Path) -> dict[str, str]:
    """A manifest of RECORDED and a sidecar pinning another tree for each profile, as an earlier run left them."""
    env: dict[str, str] = {}
    for profile in PROFILES:
        env.update(plant_recording(inputs, profile, RECORDED, ANOTHER_TREE))
    return env


class TestARedGuiStepStopsNoHeavyPass(unittest.TestCase):
    """Reproduces defect followup:12227:a1209ee72e19bed8 (task 12235): a red gui vitest step, the offline plan's
    first test step, ended the lane run before either heavy pass ran, so both profiles' manifests and sidecars
    were left from an earlier run and a confirm refused them as tree drift. Now the gui red is held: both heavy
    passes run and record on HEAD's tree, and the run ends with the gui step's status."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([OFFLINE_PLAN])
        seen = []
        cls.side = run_lane(
            stubbed(
                "a lane run whose gui step and debug pass red, over stale recordings",
                *DETECT,
                setup=combined(_gui_runner_reds, nextest_reports_red_in("debug"), _stale_recordings),
            ),
            keep=lambda ran: seen.append(_recording(ran, planted=PROFILES)),
        )
        cls.recording = seen[0]
        cls.failed = failed_lines(cls.side.outcome)
        cls.confirmed = _confirm("debug", cls.recording)

    def test_the_run_exits_with_the_gui_steps_status(self):
        outcome = self.side.outcome
        self.assertEqual(outcome.returncode, GUI_RED, outcome.stderr)
        self.assertNotIn("all checks passed", outcome.stderr)

    def test_both_heavy_passes_run_after_the_red_gui_step(self):
        runs = self.recording.nextest_runs
        self.assertEqual(len(runs), 2, self.recording.stub_log + self.side.outcome.stderr)
        self.assertNotIn(" --release ", f"{runs[0]} ")
        self.assertIn(" --release ", f"{runs[1]} ")

    def test_the_manifests_are_this_runs_own(self):
        self.assertEqual(self.recording.manifest_ids("debug"), sorted(STILL_FAILING), self.recording.manifests)
        self.assertEqual(self.recording.manifests["release"], "", self.recording.manifests)

    def test_the_sidecars_pin_heads_tree(self):
        stamps = {
            profile: json.loads(text) if text is not None else None
            for profile, text in self.recording.sidecars.items()
        }
        self.assertEqual(
            {profile: stamp and (stamp["tree_oid"], stamp["profiles"]) for profile, stamp in stamps.items()},
            {profile: (head_tree(), profile) for profile in PROFILES},
        )

    def test_the_failed_lines_name_the_gui_step_then_the_debug_pass(self):
        self.assertEqual(len(self.failed), 2, self.side.outcome.stderr)
        gui, debug = self.failed
        self.assertTrue(gui.startswith(f"{FAILED_PREFIX}(exit {GUI_RED}): "), gui)
        self.assertIn(GUI_STEP_TEXT, gui)
        self.assertTrue(debug.startswith(f"{FAILED_PREFIX}(exit 100): "), debug)
        self.assertIn("cargo nextest run ", debug)
        self.assertNotIn(" --release ", f"{debug} ")

    def test_a_confirm_answers_with_the_debug_reds(self):
        outcome = self.confirmed.side.outcome
        expected = "".join(f"{name}{DEBUG_ID_SUFFIX}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((outcome.returncode, outcome.stdout), (100, expected), self.confirmed.log)
        self.assertNotIn("tree drift", self.confirmed.log)


if __name__ == "__main__":
    unittest.main(verbosity=2)
