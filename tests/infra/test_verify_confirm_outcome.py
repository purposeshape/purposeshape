#!/usr/bin/env python3
"""
test_verify_confirm_outcome.py — --confirm-failed names the recorded ids it cleared, in a structured outcome
record beside its stdout answer (task 12226; PRD docs/prds/verify-confirm-failed-self-discovery.md §9.1).

The subject is scripts/run-offline-deep.sh run as dark-factory spawns it: executed from the root of
executor_harness's shared clone, on its stub farm, its two streams merged. Each confirm starts from a
recording planted in the inputs (executor_harness.plant_recording), and a stub nextest plants the JUnit
report its rerun leaves. The confirm's outcome record (REIFY_VERIFY_CONFIRM_OUTCOME, private to the run) is
read before the run's scratch dir is deleted: every recorded id is reproduced (the rerun still fails it,
the stdout answer), cleared (the rerun passed it) or inconclusive (the rerun skipped it or never ran it),
each spelled as stdout spells it. A refusal leaves no record, so a stale one is removed.

A confirm with no recorded id answers from the detect record (REIFY_VERIFY_CONFIRM_DETECT_RECORD) a
recording test run of the lane leaves: each detect run's confirm inputs (both profiles' manifests and
sidecars, the gui record and its event stream, and the detect record) are carried into the confirm that
re-checks them, as dark-factory's detect run feeds its confirm run. A detect run that went red without
recording a test id (a preflight or postflight step, a nextest pass cut short, a refusal at planning) is
refused by name, exit 64; so is a confirm with no detect record, or one recorded on another tree. Only a
green detect run answers '' and exit 0, with an empty outcome record. A confirm whose outcome record
cannot be written, or whose previous one cannot be removed, refuses rather than answer. Only a recording
test run replaces the detect record: an offline-role lint run and a task-role test run leave a planted one
byte for byte, and a recording run whose previous record cannot be removed warns and still runs. This
module never imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_confirm_outcome.sh.
"""

import json
import sys
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    ALL_PASS_JUNIT,
    DETECT_RECORD,
    GUI_EVENTS,
    NOW_PASSES,
    PROFILES,
    RECORDED,
    STILL_FAILING,
    ConfirmFile,
    Setup,
    Side,
    answer_of,
    apply_overlay,
    cargo_knob,
    combined,
    confirm_state,
    discard_farm,
    nextest_reports,
    outcome_record,
    plant_recording,
    run_lane,
    run_py,
    stubbed,
    tool_knob,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402

TEST_ALL = ("test", "--scope", "all")
DETECT = ("--test-threads=1",)
CONFIRM = ("--test-threads=1", "--confirm-failed")
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")
LINT_ALL = ("lint", "--scope", "all")
OFFLINE_LINT = stubbed("the offline lint plan", *LINT_ALL, DF_VERIFY_ROLE="offline")
TASK_TEST = stubbed("the task test plan", *TEST_ALL, DF_VERIFY_ROLE="task")
DEBUG_ID_SUFFIX = " (debug profile)"
ANOTHER_TREE = "1" * 40
NOT_RERUN = "tests::probe_not_rerun"
SKIPPED = "tests::probe_skipped"
OUTCOME_KNOB = "REIFY_VERIFY_CONFIRM_OUTCOME"
STALE_OUTCOME = "stale-outcome.json"
DETECT_KNOB = "REIFY_VERIFY_CONFIRM_DETECT_RECORD"
GUI_RECORD_KNOB = "REIFY_VERIFY_CONFIRM_RECORD_GUI"
GUI_EVENTS_KNOB = "REIFY_VERIFY_CONFIRM_EVENTS_GUI"
PREVIOUS_DETECT = "previous-detect.json"
A_REGULAR_FILE = "a-regular-file"
A_DIRECTORY = "a-directory"
REFUSED_PREFIX = "verify.sh: ERROR — confirm refused: "
PREFLIGHT_SCRIPT = "scripts/check-manifold-deps.sh"
FRESHNESS_SCRIPT = "scripts/tree-sitter-freshness.sh"


def tearDownModule():
    discard_clone()
    discard_farm()


def _case(name: str, child: str = "") -> str:
    return f'        <testcase name="{name}" classname="junitprobe" time="0.010">{child}</testcase>\n'


FAILURE = '<failure message="deliberate probe failure" type="test failure">deliberate probe failure</failure>'
PARTIAL_JUNIT = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<testsuites name="nextest-run" tests="4" failures="2" errors="0" time="0.040">\n'
    '    <testsuite name="junitprobe" tests="4" disabled="0" errors="0" failures="2">\n'
    + _case(STILL_FAILING[1], FAILURE)
    + _case(NOW_PASSES)
    + _case(SKIPPED, "<skipped/>")
    + _case(STILL_FAILING[0], FAILURE)
    + "    </testsuite>\n</testsuites>\n"
)


def _json_or_none(path: Path) -> dict | None:
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None


def _text(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.is_file() else ""


@dataclass(frozen=True)
class Confirmation:
    """A confirm run's merged outcome, the outcome record it left (None when absent) and its private log."""

    side: Side
    outcome: dict | None
    log: str


def confirm(label: str, setup: Setup, outcome_at=None) -> Confirmation:
    """A confirm run of the lane over what `setup` plants, its two streams merged as dark-factory reads them.

    The outcome record is read at the side's own REIFY_VERIFY_CONFIRM_OUTCOME, or at `outcome_at(side)`
    when the setup points the knob elsewhere.
    """
    kept = []

    def keep(ran: Side) -> None:
        path = ran.confirm_outcome if outcome_at is None else outcome_at(ran)
        kept.append((_json_or_none(path), _text(ran.confirm_log)))

    side = run_lane(stubbed(label, *CONFIRM, setup=setup), keep=keep, merged=True)
    outcome, log = kept[0]
    return Confirmation(side, outcome, log)


def in_debug(*ids: str) -> list[str]:
    return [f"{each}{DEBUG_ID_SUFFIX}" for each in ids]


@dataclass(frozen=True)
class Detected:
    """A detect run of the lane: its outcome, what its stubs logged, and every confirm input it left, by the
    knob naming it; a file the run never wrote is not there."""

    side: Side
    stub_log: str
    carried: dict

    def json(self, knob: str) -> dict | None:
        text = self.carried.get(knob)
        return None if text is None else json.loads(text)


def _confirm_inputs(side: Side, detect_record: Path) -> dict[str, Path]:
    return {
        **{kind.knob(profile): kind.under(side.root, profile) for kind in ConfirmFile for profile in PROFILES},
        GUI_RECORD_KNOB: side.gui_record,
        GUI_EVENTS_KNOB: side.root / GUI_EVENTS,
        DETECT_KNOB: detect_record,
    }


def detect(
    label: str, *argv: str, setup: Setup | None = None, detect_record_at=None, runner=run_lane, **env: str
) -> Detected:
    """A detect run of the lane, `argv` its own (DETECT unless given); its detect record is read at the
    side's own REIFY_VERIFY_CONFIRM_DETECT_RECORD, or at `detect_record_at(side)` when the setup points the
    knob elsewhere. `runner` run_py, with the full `argv` and DF_VERIFY_ROLE in `env`, runs verify.py
    instead."""
    kept = []

    def keep(ran: Side) -> None:
        record = ran.detect_record if detect_record_at is None else detect_record_at(ran)
        carried = {
            knob: path.read_text(encoding="utf-8")
            for knob, path in _confirm_inputs(ran, record).items()
            if path.is_file()
        }
        kept.append((_text(ran.root / "stub.log"), carried))

    side = runner(stubbed(label, *(argv or DETECT), setup=setup, **env), keep=keep)
    stub_log, carried = kept[0]
    return Detected(side, stub_log, carried)


def carry(carried: dict) -> Setup:
    """A setup planting each carried text in the confirm's inputs; the knobs naming them."""

    def setup(inputs: Path) -> dict[str, str]:
        env = {}
        for knob, text in carried.items():
            path = inputs / f"carried-{knob.lower()}"
            path.write_text(text, encoding="utf-8")
            env[knob] = str(path)
        return env

    return setup


def green_detect_setup() -> Setup:
    """Every pass of a green detect run: nextest plants ALL_PASS_JUNIT and exits 0 in both profiles, and
    every other stub (the gui step's included) exits 0."""
    return nextest_reports(ALL_PASS_JUNIT, 0)


_GREEN = []


def green_detect() -> Detected:
    """The module's one fully green detect run, run on first use."""
    if not _GREEN:
        _GREEN.append(detect("a fully green detect run", setup=green_detect_setup()))
    return _GREEN[0]


def freshness_check_fails(inputs: Path) -> dict[str, str]:
    """A setup making the overlay stub of scripts/tree-sitter-freshness.sh exit 1 for `check` alone, so the
    preflight `ensure` passes and the postflight check reds."""
    stub = inputs / "tree-sitter-freshness"
    write_stub(stub, 'if [ "${1:-}" = check ]; then exit 1; fi\nexit 0\n')
    return {tool_knob(FRESHNESS_SCRIPT, "EXEC"): str(stub)}


def planted_at(knob: str, name: str, *, directory: bool, under: str = "") -> Setup:
    """A setup planting `name` in the inputs, a directory or else an empty regular file, and pointing `knob`
    at it, or, with `under`, at `under` inside it."""

    def setup(inputs: Path) -> dict[str, str]:
        planted = inputs / name
        if directory:
            planted.mkdir()
        else:
            planted.write_text("", encoding="utf-8")
        return {knob: str(planted / under if under else planted)}

    return setup


class LaneTestCase(unittest.TestCase):
    """The shared clone with every script the offline plan's executed steps run replaced by a stub."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([OFFLINE_PLAN])

    def assert_answer(self, confirmation: Confirmation, exit_code: int, stdout: str):
        outcome = confirmation.side.outcome
        self.assertEqual((outcome.returncode, outcome.stdout), (exit_code, stdout), confirmation.log)

    def assert_refused(self, confirmation: Confirmation, *named: str) -> str:
        """The confirm refused with exactly one ERROR line naming each of `named`, and left no outcome record."""
        outcome = confirmation.side.outcome
        self.assertEqual(outcome.returncode, 64, f"{outcome.stdout}\n{confirmation.log}")
        lines = outcome.stdout.splitlines()
        self.assertEqual(len(lines), 1, outcome.stdout)
        self.assertTrue(lines[0].startswith(REFUSED_PREFIX), lines[0])
        for text in named:
            self.assertIn(text, lines[0])
        self.assertIsNone(confirmation.outcome, "a refused confirm leaves no outcome record")
        return lines[0]


class TestClearedIdsAreNamed(LaneTestCase):
    """Each recorded id is reproduced, cleared or inconclusive in the outcome record; stdout is unchanged."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        partial = RECORDED + (NOT_RERUN, SKIPPED)
        rerun = nextest_reports(PARTIAL_JUNIT, 100)
        cls.partial = confirm(
            "a: a debug recording partly cleared",
            combined(lambda inputs: plant_recording(inputs, "debug", partial), rerun),
        )
        cls.cleared = confirm(
            "b: a debug recording all cleared",
            combined(lambda inputs: plant_recording(inputs, "debug", (NOW_PASSES,)), nextest_reports(ALL_PASS_JUNIT, 0)),
        )
        cls.release = confirm(
            "c: a release recording partly cleared",
            combined(lambda inputs: plant_recording(inputs, "release", partial), rerun),
        )
        stale_drift = confirm_state(tree_oid=ANOTHER_TREE)

        def refused(inputs: Path) -> dict[str, str]:
            stale = inputs / STALE_OUTCOME
            stale.write_text(json.dumps(outcome_record(cleared=in_debug(NOW_PASSES))) + "\n", encoding="utf-8")
            return {**stale_drift(inputs), OUTCOME_KNOB: str(stale)}

        cls.refused = confirm(
            "d: a refused confirm over a stale outcome record",
            refused,
            outcome_at=lambda ran: ran.inputs / STALE_OUTCOME,
        )
        cls.unwritable = confirm(
            "e: a reproducing confirm whose outcome record cannot be written",
            combined(confirm_state(), planted_at(OUTCOME_KNOB, A_REGULAR_FILE, directory=False, under="outcome.json")),
            outcome_at=lambda ran: ran.inputs / A_REGULAR_FILE / "outcome.json",
        )
        cls.unremovable = confirm(
            "f: a reproducing confirm whose previous outcome record cannot be removed",
            combined(confirm_state(), planted_at(OUTCOME_KNOB, A_DIRECTORY, directory=True)),
            outcome_at=lambda ran: ran.inputs / A_DIRECTORY,
        )

    def test_a_stdout_names_only_the_ids_still_failing(self):
        self.assert_answer(self.partial, 100, answer_of(*in_debug(*STILL_FAILING)))

    def test_a_the_record_partitions_every_recorded_id(self):
        self.assertEqual(
            self.partial.outcome,
            outcome_record(
                reproduced=in_debug(*STILL_FAILING),
                cleared=in_debug(NOW_PASSES),
                inconclusive=in_debug(NOT_RERUN, SKIPPED),
            ),
            self.partial.log,
        )

    def test_b_an_all_cleared_confirm_prints_nothing(self):
        self.assert_answer(self.cleared, 0, "")

    def test_b_the_record_names_the_cleared_id(self):
        self.assertEqual(self.cleared.outcome, outcome_record(cleared=in_debug(NOW_PASSES)), self.cleared.log)

    def test_c_a_release_record_spells_its_ids_bare(self):
        self.assert_answer(self.release, 100, answer_of(*STILL_FAILING))
        self.assertEqual(
            self.release.outcome,
            outcome_record(reproduced=STILL_FAILING, cleared=(NOW_PASSES,), inconclusive=(NOT_RERUN, SKIPPED)),
            self.release.log,
        )

    def test_d_a_refusal_removes_a_stale_record(self):
        self.assertEqual(self.refused.side.outcome.returncode, 64, self.refused.side.outcome.stdout)
        self.assertIsNone(self.refused.outcome, "the refused confirm left the stale outcome record in place")

    def test_e_an_unwritable_outcome_record_refuses_rather_than_answer(self):
        self.assert_refused(self.unwritable, "unwritable outcome record", f"{A_REGULAR_FILE}/outcome.json")

    def test_f_a_previous_record_that_cannot_be_removed_refuses(self):
        self.assert_refused(self.unremovable, "stale outcome record", A_DIRECTORY, "could not be removed")


class TestUnnamedRedRefuses(LaneTestCase):
    """A red detect run that recorded no test id is refused by the step that failed, never answered ''; so
    is a confirm with no detect record, or one recorded on another tree."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.preflight = detect("a: a preflight step reds", **{tool_knob(PREFLIGHT_SCRIPT): "1"})
        cls.preflight_confirm = confirm("a: confirm a preflight red", carry(cls.preflight.carried))
        postflight_setup = combined(green_detect_setup(), freshness_check_fails)
        cls.postflight = detect("b: the postflight step reds after a green region", setup=postflight_setup)
        cls.postflight_confirm = confirm("b: confirm a postflight red", carry(cls.postflight.carried))
        cls.timeout = detect("c: both nextest passes hit their wall", **{cargo_knob("nextest"): "124"})
        cls.timeout_confirm = confirm("c: confirm a nextest wall timeout", carry(cls.timeout.carried))
        cls.no_record = confirm("d: no detect record and no ids", confirm_state(manifest=None))
        green = green_detect()
        drifted = dict(green.carried)
        if DETECT_KNOB in drifted:
            drifted[DETECT_KNOB] = json.dumps({**json.loads(drifted[DETECT_KNOB]), "tree_oid": ANOTHER_TREE})
        cls.drift_confirm = confirm("e: a detect record of another tree", carry(drifted))
        previous = green.carried.get(DETECT_KNOB)

        def plant_previous(inputs: Path) -> dict[str, str]:
            if previous is None:
                return {}
            planted = inputs / PREVIOUS_DETECT
            planted.write_text(previous, encoding="utf-8")
            return {DETECT_KNOB: str(planted)}

        cls.refused_detect = detect(
            "f: a detect run the generator refuses",
            "--test-threads=3",
            setup=plant_previous,
            detect_record_at=lambda ran: ran.inputs / PREVIOUS_DETECT,
            REIFY_NEXTEST_TEST_THREADS="2",
        )
        cls.refused_confirm = confirm("f: confirm a detect run refused at planning", carry(cls.refused_detect.carried))

    def test_a_the_preflight_red_fails_the_detect_run(self):
        self.assertNotEqual(self.preflight.side.outcome.returncode, 0, self.preflight.side.outcome.stderr)

    def test_a_a_preflight_red_is_refused_naming_its_step(self):
        self.assert_refused(self.preflight_confirm, "preflight", PREFLIGHT_SCRIPT)

    def test_b_premise_the_region_recorded_no_id(self):
        carried = self.postflight.carried
        self.assertEqual(
            [carried.get(ConfirmFile.MANIFEST.knob(profile)) for profile in PROFILES], ["", ""], self.postflight.stub_log
        )
        self.assertEqual((self.postflight.json(GUI_RECORD_KNOB) or {}).get("step_exit"), 0)
        self.assertNotEqual(self.postflight.side.outcome.returncode, 0, self.postflight.side.outcome.stderr)

    def test_b_a_postflight_red_is_refused_naming_its_step(self):
        self.assert_refused(self.postflight_confirm, "postflight")

    def test_c_premise_neither_pass_recorded(self):
        self.assertNotEqual(self.timeout.side.outcome.returncode, 0, self.timeout.side.outcome.stderr)
        self.assertEqual(
            [ConfirmFile.MANIFEST.knob(profile) in self.timeout.carried for profile in PROFILES], [False, False]
        )

    def test_c_a_nextest_wall_timeout_is_refused_naming_the_pass(self):
        self.assert_refused(self.timeout_confirm, "debug_nextest", "124")

    def test_d_no_detect_record_is_refused_naming_its_path(self):
        self.assert_refused(self.no_record, f"<scratch>/{DETECT_RECORD}")

    def test_e_a_detect_record_of_another_tree_is_refused(self):
        self.assertIn(DETECT_KNOB, green_detect().carried, "premise: a green detect run leaves a detect record")
        self.assert_refused(self.drift_confirm, ANOTHER_TREE)

    def test_f_premise_the_refused_detect_ran_no_step(self):
        self.assertNotEqual(self.refused_detect.side.outcome.returncode, 0, self.refused_detect.side.outcome.stderr)
        self.assertEqual(self.refused_detect.stub_log, "")

    def test_f_a_detect_refused_at_planning_replaces_the_green_record(self):
        self.assertIn(DETECT_KNOB, green_detect().carried, "premise: a green detect run leaves a detect record")
        record = self.refused_detect.json(DETECT_KNOB) or {}
        self.assertNotEqual(record.get("exit_code"), 0, record)
        self.assertEqual(record.get("failed_steps"), [], record)
        self.assert_refused(self.refused_confirm, "unnamed red", "before any step failed")


class TestOnlyARecordingTestRunKeepsTheRecord(LaneTestCase):
    """A run keeps the detect record only when its role records confirm manifests and it runs the test
    family: an offline-role lint run, and a task-role test run, leave a planted record byte for byte, so
    neither erases the verdict a detect run left for its confirm. A recording run whose previous record
    cannot be removed is still run, and warns naming it."""

    PLANTED = json.dumps({"tree_oid": ANOTHER_TREE, "exit_code": 0, "failed_steps": []}, indent=1) + "\n"

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        apply_overlay([OFFLINE_LINT, TASK_TEST])

        def plant_previous(inputs: Path) -> dict[str, str]:
            planted = inputs / PREVIOUS_DETECT
            planted.write_text(cls.PLANTED, encoding="utf-8")
            return {DETECT_KNOB: str(planted)}

        at_previous = lambda ran: ran.inputs / PREVIOUS_DETECT  # noqa: E731
        cls.lint = detect(
            "a: an offline-role lint run over a planted detect record",
            *LINT_ALL,
            setup=plant_previous,
            detect_record_at=at_previous,
            runner=run_py,
            DF_VERIFY_ROLE="offline",
        )
        cls.task = detect(
            "b: a task-role test run over a planted detect record",
            *TEST_ALL,
            *DETECT,
            setup=combined(green_detect_setup(), plant_previous),
            detect_record_at=at_previous,
            runner=run_py,
            DF_VERIFY_ROLE="task",
        )
        cls.unremovable = detect(
            "c: a recording run whose previous detect record cannot be removed",
            setup=combined(green_detect_setup(), planted_at(DETECT_KNOB, A_DIRECTORY, directory=True)),
            detect_record_at=lambda ran: ran.inputs / A_DIRECTORY,
        )

    def assert_kept(self, detected: Detected):
        self.assertNotEqual(detected.stub_log, "", "premise: the run executed its plan's steps")
        self.assertEqual(detected.carried.get(DETECT_KNOB), self.PLANTED, detected.side.outcome.stderr)

    def test_a_a_lint_run_never_replaces_the_record(self):
        self.assert_kept(self.lint)

    def test_b_a_task_role_test_run_never_replaces_the_record(self):
        self.assert_kept(self.task)

    def test_c_an_unremovable_previous_record_warns_and_the_run_still_passes(self):
        outcome = self.unremovable.side.outcome
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        warnings = [line for line in outcome.stderr.splitlines() if "could not be removed" in line]
        self.assertEqual(len(warnings), 1, outcome.stderr)
        self.assertTrue(warnings[0].startswith("verify.sh: WARNING — "), warnings[0])
        self.assertIn(A_DIRECTORY, warnings[0])


class TestNothingFailed(LaneTestCase):
    """A fully green detect run, carried into a confirm, answers '' and exit 0 with an empty outcome record."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.green = green_detect()
        cls.confirmed = confirm("a confirm of a fully green detect run", carry(cls.green.carried))

    def test_the_green_detect_run_passes_and_leaves_a_detect_record(self):
        self.assertEqual(self.green.side.outcome.returncode, 0, self.green.side.outcome.stderr)
        self.assertIn(DETECT_KNOB, self.green.carried)

    def test_the_confirm_answers_nothing(self):
        self.assert_answer(self.confirmed, 0, "")

    def test_the_outcome_record_is_empty(self):
        self.assertEqual(self.confirmed.outcome, outcome_record(), self.confirmed.log)


if __name__ == "__main__":
    unittest.main(verbosity=2)
