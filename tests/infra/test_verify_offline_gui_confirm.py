#!/usr/bin/env python3
"""
test_verify_offline_gui_confirm.py — the offline deep lane records the ids of the gui vitest step's failing
tests, so its --confirm-failed can rerun them (task 12227).

The subject is scripts/run-offline-deep.sh run as dark-factory spawns it: executed from the root of
executor_harness's shared clone, on its stub farm. The overlay stub of scripts/gui-vitest-run.sh EXECs a
scenario script that appends the gui vitest reporter's event lines to $REIFY_VITEST_CONFIRM_EVENTS, as
gui/vitest-confirm-failed-reporter.ts would, and exits a chosen status; the farm's npm stub stands in for
`npm ci` and `npm run typecheck`. Each detect run's gui record (REIFY_VERIFY_CONFIRM_RECORD_GUI, private to
the run) is read before its scratch dir is deleted: a red run names its failed tests, a wall kill names
what was in flight too, a run killed before vitest still records its exit, and a green run records
nothing.

The confirm runs (--confirm-failed, its two streams merged as dark-factory reads them) start from a gui
record planted in the inputs, in the record shape scripts/reify_verify/vitestrecord.py writes. The rerun
is the same stub: it is invoked with the recorded modules as its arguments, and the answer is each
recorded entry the rerun still fails, as `gui/<module> > <test>` (or `gui/<module>`), exit 100; nothing,
exit 0; or one refusal line, exit 64, when the record names no test, pins another tree, is not JSON, is
missing beside the step's event stream (a step that ended unrecorded), or the rerun names none. Planted beside a
debug manifest (executor_harness.confirm_state), the gui ids and the profile's are one sorted answer, and
either leg's refusal is a WARNING in the private log when the other confirmed ids. The confirm's outcome
record (REIFY_VERIFY_CONFIRM_OUTCOME, private to the run) names the recorded gui ids the rerun cleared
beside those it reproduced, and a refusal leaves none. Under the task role,
whose plan has no recording gui step, a red record is refused by that cause. The planted record is never
overwritten. This module never imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_offline_gui_confirm.sh.
"""

import json
import shlex
import sys
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    NODE_RUNNER,
    NOW_PASSES,
    STILL_FAILING,
    Setup,
    Side,
    apply_overlay,
    confirm_state,
    discard_farm,
    head_tree,
    run_lane,
    run_py,
    stubbed,
    tool_knob,
)
from scope_record_harness import discard_clone  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402
from vitest_confirm_events import (  # noqa: E402
    A,
    B,
    C,
    entry,
    module_end,
    module_start,
    ran,
    run_end,
    run_start,
    test_start,
)

TEST_ALL = ("test", "--scope", "all")
DETECT = ("--test-threads=1",)
CONFIRM = ("--test-threads=1", "--confirm-failed")
REFUSED_PREFIX = "verify.sh: ERROR — confirm refused: "
LEFT_OUT_PREFIX = "verify.sh: WARNING — confirm: the answer leaves this profile out: "
DEBUG_ID_SUFFIX = " (debug profile)"
ANOTHER_TREE = "1" * 40
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")
PLANTED_RECORD = "planted-record-gui.json"


def setUpModule():
    apply_overlay([OFFLINE_PLAN])


def tearDownModule():
    discard_clone()
    discard_farm()


def vitest_run(events_lines: list[str], rc: int) -> Setup:
    """A setup making the overlay stub of scripts/gui-vitest-run.sh append `events_lines` to
    $REIFY_VITEST_CONFIRM_EVENTS, when verify names one, and exit `rc`."""

    def setup(inputs: Path) -> dict[str, str]:
        stub = inputs / "gui-vitest-run"
        appends = "".join(
            f"    printf '%s\\n' {shlex.quote(line)} >> \"$REIFY_VITEST_CONFIRM_EVENTS\"\n" for line in events_lines
        )
        write_stub(stub, f'if [ -n "${{REIFY_VITEST_CONFIRM_EVENTS:-}}" ]; then\n:\n{appends}fi\nexit {rc}\n')
        return {tool_knob(NODE_RUNNER, "EXEC"): str(stub)}

    return setup


def _record_of(side: Side) -> dict | None:
    path = side.gui_record
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else None


def detect(label: str, setup: Setup, **env: str) -> tuple[Side, dict | None]:
    """A detect run of the lane; its outcome, and the gui record it left (None when it wrote none)."""
    seen = []
    side = run_lane(stubbed(label, *DETECT, setup=setup, **env), keep=lambda ran_side: seen.append(_record_of(ran_side)))
    return side, seen[0]


class TestTheGuiStepRecordsItsFailures(unittest.TestCase):
    """Each detect run's gui record: its entries, the gui step's exit, and the tree it was recorded on."""

    @classmethod
    def setUpClass(cls):
        cls.red = detect(
            "D1: two failing gui tests in two modules",
            vitest_run(
                [
                    run_start(),
                    module_start(B), *ran(B, "b > fails", "failed"), module_end(B, "failed"),
                    module_start(A), *ran(A, "a > passes", "passed"), *ran(A, "a > fails", "failed"),
                    module_end(A, "failed"),
                    run_end(),
                ],
                1,
            ),
        )
        cls.killed = detect(
            "D2: a wall kill with a test in flight",
            vitest_run(
                [
                    run_start(),
                    module_start(A), *ran(A, "a > times out", "failed"), module_end(A, "failed"),
                    module_start(B), test_start(B, "b > hangs"),
                ],
                124,
            ),
        )
        cls.before_vitest = detect(
            "D3: killed before vitest", vitest_run([run_start()], 0), STUB_NPM_RC="124"
        )
        cls.green = detect(
            "D4: a green gui run",
            vitest_run(
                [run_start(), module_start(A), *ran(A, "a > passes", "passed"), module_end(A, "passed"), run_end("passed")],
                0,
            ),
        )

    def assert_recorded(self, ran_detect: tuple[Side, dict | None]) -> dict:
        side, record = ran_detect
        self.assertIsNotNone(record, f"no gui record written\n{side.outcome.stderr}")
        self.assertEqual(record["tree_oid"], head_tree())
        return record

    def test_d1_a_red_gui_step_fails_the_lane_run(self):
        side, _ = self.red
        self.assertNotEqual(side.outcome.returncode, 0, side.outcome.stderr)

    def test_d1_the_record_names_both_failed_tests(self):
        record = self.assert_recorded(self.red)
        self.assertEqual(record["step_exit"], 1)
        self.assertEqual(record["failed"], [entry(A, "a > fails"), entry(B, "b > fails")])
        self.assertEqual(record["unfinished"], [])

    def test_d2_a_wall_kill_names_the_failed_and_the_in_flight_test(self):
        side, _ = self.killed
        self.assertNotEqual(side.outcome.returncode, 0, side.outcome.stderr)
        record = self.assert_recorded(self.killed)
        self.assertEqual(record["step_exit"], 124)
        self.assertIs(record["run_ended"], False)
        self.assertEqual(record["failed"], [entry(A, "a > times out")])
        self.assertEqual(record["unfinished"], [entry(B, "b > hangs")])

    def test_d3_a_kill_before_vitest_records_the_exit_with_no_entries(self):
        record = self.assert_recorded(self.before_vitest)
        self.assertEqual(record["step_exit"], 124)
        self.assertEqual((record["failed"], record["unfinished"]), ([], []))

    def test_d4_a_green_gui_step_records_nothing(self):
        record = self.assert_recorded(self.green)
        self.assertEqual(record["step_exit"], 0)
        self.assertEqual((record["failed"], record["unfinished"]), ([], []))


def plant_gui_record(
    inputs: Path,
    failed: Sequence[dict],
    unfinished: Sequence[dict] = (),
    step_exit: int = 1,
    tree_oid: str | None = None,
) -> dict[str, str]:
    """A gui record in the inputs, as a recording run leaves it; the knob naming it."""
    record = inputs / PLANTED_RECORD
    data = {
        "v": 1,
        "tree_oid": head_tree() if tree_oid is None else tree_oid,
        "timestamp": "2026-12-17T00:00:00+00:00",
        "step_exit": step_exit,
        "run_ended": not unfinished,
        "failed": list(failed),
        "unfinished": list(unfinished),
    }
    record.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    return {"REIFY_VERIFY_CONFIRM_RECORD_GUI": str(record)}


def plant_unreadable_gui_record(inputs: Path) -> dict[str, str]:
    """A gui record in the inputs that is not JSON; the knob naming it."""
    record = inputs / PLANTED_RECORD
    record.write_text("{not a record\n", encoding="utf-8")
    return {"REIFY_VERIFY_CONFIRM_RECORD_GUI": str(record)}


def plant_stream_without_record(inputs: Path) -> dict[str, str]:
    """What a gui step that ended unrecorded leaves: its event stream, and no record beside it; the knobs
    naming both."""
    events = inputs / "planted-events-gui.jsonl"
    events.write_text("".join(f"{line}\n" for line in (run_start(), module_start(A))), encoding="utf-8")
    return {
        "REIFY_VERIFY_CONFIRM_RECORD_GUI": str(inputs / PLANTED_RECORD),
        "REIFY_VERIFY_CONFIRM_EVENTS_GUI": str(events),
    }


class Confirmation:
    """A confirm run's merged outcome, what its stubs logged, its private log, the planted record's
    bytes before and after (b'' when there is none), and the outcome record it left (None when absent)."""

    def __init__(
        self, side: Side, stub_log: str, log: str, planted: tuple[bytes, bytes], outcome: dict | None = None
    ):
        self.side, self.stub_log, self.log, self.planted, self.outcome = side, stub_log, log, planted, outcome

    @property
    def runner_calls(self) -> list[str]:
        return [line for line in self.stub_log.splitlines() if line.split(" ", 1)[0] == NODE_RUNNER]

    def runner_argv(self) -> list[list[str]]:
        return [line.split()[1:] for line in self.runner_calls]


def _read_bytes(path: Path) -> bytes:
    return path.read_bytes() if path.exists() else b""


def _read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def confirm(
    label: str,
    recorded: Setup,
    rerun: Setup,
    *,
    argv: tuple[str, ...] = CONFIRM,
    runner: Callable[..., Side] = run_lane,
    **env: str,
) -> Confirmation:
    """A confirm run over the planted gui record `recorded` plants; the rerun is `rerun`. By default the
    run is the lane's; `runner` run_py with its own `argv` runs verify.py under the role `env` names."""
    bytes_before: list[bytes] = []

    def setup(inputs: Path) -> dict[str, str]:
        planted = recorded(inputs)
        bytes_before.append(_read_bytes(Path(planted["REIFY_VERIFY_CONFIRM_RECORD_GUI"])))
        return {**planted, **(rerun(inputs) or {})}

    kept = []

    def keep(ran_side: Side) -> None:
        after = _read_bytes(ran_side.inputs / PLANTED_RECORD)
        outcome = ran_side.confirm_outcome
        kept.append(
            (
                _read_text(ran_side.root / "stub.log"),
                _read_text(ran_side.confirm_log),
                after,
                json.loads(outcome.read_text(encoding="utf-8")) if outcome.exists() else None,
            )
        )

    side = runner(stubbed(label, *argv, setup=setup, **env), keep=keep, merged=True)
    stub_log, log, after, outcome = kept[0]
    return Confirmation(side, stub_log, log, (bytes_before[0], after), outcome)


def _both(*setups: Setup) -> Setup:
    def setup(inputs: Path) -> dict[str, str]:
        env: dict[str, str] = {}
        for each in setups:
            env.update(each(inputs) or {})
        return env

    return setup


def gui_id(module: str, test: str | None = None) -> str:
    return f"gui/{module} > {test}" if test is not None else f"gui/{module}"


def debug_ids() -> list[str]:
    """The ids confirm_state's debug pass still fails, as the confirm prints them."""
    return [f"{name}{DEBUG_ID_SUFFIX}" for name in STILL_FAILING]


def answer_of(*ids: str) -> str:
    """The stdout of a confirm whose answer is `ids`: sorted, one per line."""
    return "".join(f"{each}\n" for each in sorted(ids))


def outcome_record(reproduced=(), cleared=(), inconclusive=()) -> dict:
    """The outcome record of a confirm on HEAD's tree, each list sorted."""
    return {
        "tree_oid": head_tree(),
        "reproduced": sorted(reproduced),
        "cleared": sorted(cleared),
        "inconclusive": sorted(inconclusive),
    }


class ConfirmAssertions(unittest.TestCase):
    """The answer and the refusal shapes of a confirm run's merged streams."""

    def assert_answer(self, confirmation: Confirmation, exit_code: int, stdout: str):
        outcome = confirmation.side.outcome
        self.assertEqual(
            (outcome.returncode, outcome.stdout), (exit_code, stdout), f"{confirmation.stub_log}\n{confirmation.log}"
        )

    def assert_refused(self, confirmation: Confirmation, *named: str) -> str:
        outcome = confirmation.side.outcome
        self.assertEqual(outcome.returncode, 64, outcome.stdout)
        lines = outcome.stdout.splitlines()
        self.assertEqual(len(lines), 1, outcome.stdout)
        self.assertTrue(lines[0].startswith(REFUSED_PREFIX), lines[0])
        for text in named:
            self.assertIn(text, lines[0])
        return lines[0]

    def assert_left_out(self, confirmation: Confirmation, *named: str):
        """The log holds one leg's refusal, demoted to a WARNING because another leg confirmed ids."""
        warnings = [line for line in confirmation.log.splitlines() if line.startswith(LEFT_OUT_PREFIX)]
        self.assertEqual(len(warnings), 1, confirmation.log)
        for text in named:
            self.assertIn(text, warnings[0])


class TestTheConfirmRerunsTheGuiRecord(ConfirmAssertions):
    """--confirm-failed reruns the recorded gui modules and prints the recorded entries that still fail."""

    @classmethod
    def setUpClass(cls):
        two_failed = [entry(A, "a > fails"), entry(B, "b > fails")]
        cls.c1 = confirm(
            "C1: one of two recorded failures still fails",
            lambda inputs: plant_gui_record(inputs, two_failed),
            vitest_run(
                [
                    run_start(),
                    module_start(A), *ran(A, "a > fails", "failed"), module_end(A, "failed"),
                    module_start(B), *ran(B, "b > fails", "passed"), module_end(B, "passed"),
                    run_end(),
                ],
                1,
            ),
        )
        cls.c2 = confirm(
            "C2: every recorded failure now passes",
            lambda inputs: plant_gui_record(inputs, two_failed),
            vitest_run(
                [
                    run_start(),
                    module_start(A), *ran(A, "a > fails", "passed"), module_end(A, "passed"),
                    module_start(B), *ran(B, "b > fails", "passed"), module_end(B, "passed"),
                    run_end("passed"),
                ],
                0,
            ),
        )
        cls.c3 = confirm(
            "C3: the recorded step named no test",
            lambda inputs: plant_gui_record(inputs, [], step_exit=124),
            vitest_run([run_start()], 0),
        )
        cls.c4 = confirm(
            "C4: the record pins another tree",
            lambda inputs: plant_gui_record(inputs, two_failed, tree_oid=ANOTHER_TREE),
            vitest_run([run_start()], 0),
        )
        cls.c5 = confirm(
            "C5: a module the kill left unfinished still fails",
            lambda inputs: plant_gui_record(inputs, [], unfinished=[entry(C, None)], step_exit=124),
            vitest_run(
                [run_start(), module_start(C), *ran(C, "c > fails", "failed"), module_end(C, "failed"), run_end()],
                1,
            ),
        )
        cls.c7 = confirm(
            "C7: the rerun dies before vitest",
            lambda inputs: plant_gui_record(inputs, two_failed),
            vitest_run([run_start()], 0),
            STUB_NPM_RC="1",
        )
        two_lines = "a > two\nlines"
        cls.c8 = confirm(
            "C8: a test name holding a newline",
            lambda inputs: plant_gui_record(inputs, [entry(A, two_lines)]),
            vitest_run(
                [run_start(), module_start(A), *ran(A, two_lines, "failed"), module_end(A, "failed"), run_end()],
                1,
            ),
        )
        cls.c9 = confirm("C9: the planted record is not JSON", plant_unreadable_gui_record, vitest_run([run_start()], 0))
        cls.c10 = confirm(
            "C10: the step's event stream with no record beside it",
            plant_stream_without_record,
            vitest_run([run_start()], 0),
        )
        a_fails = [entry(A, "a > fails")]
        a_still_fails = vitest_run(
            [run_start(), module_start(A), *ran(A, "a > fails", "failed"), module_end(A, "failed"), run_end()], 1
        )
        cls.c11 = confirm(
            "C11: a debug manifest and a gui record both still fail",
            _both(lambda inputs: plant_gui_record(inputs, a_fails), confirm_state()),
            a_still_fails,
        )
        cls.c12 = confirm(
            "C12: the debug manifest still fails, the gui record pins another tree",
            _both(lambda inputs: plant_gui_record(inputs, a_fails, tree_oid=ANOTHER_TREE), confirm_state()),
            a_still_fails,
        )
        cls.c13 = confirm(
            "C13: the gui record still fails, the debug manifest pins another tree",
            _both(lambda inputs: plant_gui_record(inputs, a_fails), confirm_state(tree_oid=ANOTHER_TREE)),
            a_still_fails,
        )

    def test_c1_prints_the_recorded_failure_that_still_fails(self):
        self.assert_answer(self.c1, 100, f"{gui_id(A, 'a > fails')}\n")

    def test_c1_the_outcome_record_names_the_cleared_gui_id(self):
        self.assertEqual(
            self.c1.outcome,
            outcome_record(reproduced=[gui_id(A, "a > fails")], cleared=[gui_id(B, "b > fails")]),
            self.c1.log,
        )

    def test_c1_reruns_the_recorded_modules_once(self):
        self.assertEqual(self.c1.runner_argv(), [[A, B]], self.c1.stub_log)

    def test_c2_a_rerun_that_passes_confirms_nothing(self):
        self.assert_answer(self.c2, 0, "")

    def test_c2_the_outcome_record_names_both_gui_ids_cleared(self):
        self.assertEqual(
            self.c2.outcome, outcome_record(cleared=[gui_id(A, "a > fails"), gui_id(B, "b > fails")]), self.c2.log
        )

    def test_c3_a_refusal_leaves_no_outcome_record(self):
        self.assertIsNone(self.c3.outcome)

    def test_c3_a_record_with_no_test_is_refused_by_name(self):
        self.assert_refused(self.c3, "gui vitest step", "exit 124")
        self.assertEqual(self.c3.runner_calls, [], "the gui rerun never runs")

    def test_c4_a_record_of_another_tree_is_refused(self):
        self.assert_refused(self.c4, "tree drift", "gui", ANOTHER_TREE)
        self.assertEqual(self.c4.runner_calls, [], "the gui rerun never runs")

    def test_c5_an_unfinished_module_that_still_fails_is_printed_at_module_level(self):
        self.assert_answer(self.c5, 100, f"{gui_id(C)}\n")
        self.assertEqual(self.c5.runner_argv(), [[C]], self.c5.stub_log)

    def test_c6_the_rerun_never_overwrites_the_planted_record(self):
        before, after = self.c1.planted
        self.assertEqual(after, before)

    def test_c7_a_rerun_that_names_no_test_is_refused_by_name(self):
        self.assert_refused(self.c7, "gui vitest rerun", "exit 1")

    def test_c8_a_test_name_holding_a_newline_prints_as_one_line(self):
        self.assert_answer(self.c8, 100, f"{gui_id(A, 'a > two lines')}\n")

    def test_c9_an_unreadable_record_is_refused_naming_it(self):
        self.assert_refused(self.c9, "unreadable record", PLANTED_RECORD)
        self.assertEqual(self.c9.runner_calls, [], "the gui rerun never runs")

    def test_c10_a_stream_with_no_record_is_refused_never_read_as_nothing_recorded(self):
        self.assert_refused(self.c10, "no record", "planted-events-gui.jsonl", PLANTED_RECORD)
        self.assertEqual(self.c10.runner_calls, [], "the gui rerun never runs")

    def test_c11_the_gui_and_the_profile_ids_are_one_sorted_answer(self):
        self.assert_answer(self.c11, 100, answer_of(gui_id(A, "a > fails"), *debug_ids()))
        self.assertEqual(self.c11.runner_argv(), [[A]], self.c11.stub_log)

    def test_c11_the_outcome_record_merges_both_legs(self):
        self.assertEqual(
            self.c11.outcome,
            outcome_record(
                reproduced=[gui_id(A, "a > fails"), *debug_ids()], cleared=[f"{NOW_PASSES}{DEBUG_ID_SUFFIX}"]
            ),
            self.c11.log,
        )

    def test_c12_a_gui_refusal_is_a_warning_when_a_profile_confirmed_ids(self):
        self.assert_answer(self.c12, 100, answer_of(*debug_ids()))
        self.assert_left_out(self.c12, "tree drift", "gui vitest record", ANOTHER_TREE)
        self.assertEqual(self.c12.runner_calls, [], "the gui rerun never runs")

    def test_c13_a_profile_refusal_is_a_warning_when_the_gui_leg_confirmed_ids(self):
        self.assert_answer(self.c13, 100, answer_of(gui_id(A, "a > fails")))
        self.assert_left_out(self.c13, "tree drift", "debug manifest", ANOTHER_TREE)


class TestARoleThatRecordsNoGuiStep(ConfirmAssertions):
    """A confirm under a role whose plan has no recording gui step refuses a red gui record by that cause,
    never as a rerun that left no record."""

    @classmethod
    def setUpClass(cls):
        cls.n1 = confirm(
            "N1: a red gui record under the task role",
            lambda inputs: plant_gui_record(inputs, [entry(A, "a > fails")]),
            vitest_run([run_start()], 0),
            argv=("test", "--confirm-failed"),
            runner=run_py,
            DF_VERIFY_ROLE="task",
        )

    def test_n1_the_refusal_names_the_role_without_a_recording_step(self):
        line = self.assert_refused(self.n1, "no recording step", "task role", PLANTED_RECORD)
        self.assertNotIn("no report", line)
        self.assertEqual(self.n1.runner_calls, [], "no gui step runs")


if __name__ == "__main__":
    unittest.main(verbosity=2)
