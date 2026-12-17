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
exit 0; or one refusal line, exit 64, when the record names no test, pins another tree, or the rerun
names none. The planted record is never overwritten. This module never imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_offline_gui_confirm.sh.
"""

import json
import shlex
import sys
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    NODE_RUNNER,
    Setup,
    Side,
    apply_overlay,
    discard_farm,
    head_tree,
    run_lane,
    stubbed,
    tool_knob,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402

TEST_ALL = ("test", "--scope", "all")
DETECT = ("--test-threads=1",)
CONFIRM = ("--test-threads=1", "--confirm-failed")
REFUSED_PREFIX = "verify.sh: ERROR — confirm refused: "
ANOTHER_TREE = "1" * 40
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")

A = "src/__tests__/a.test.ts"
B = "src/__tests__/b.test.ts"
C = "src/__tests__/c.test.ts"


def setUpModule():
    apply_overlay([OFFLINE_PLAN])


def tearDownModule():
    discard_clone()
    discard_farm()


def ev(event: str, **fields) -> str:
    """One event line, as the gui vitest reporter writes it."""
    return json.dumps({"v": 1, "event": event, **fields}, separators=(",", ":"))


def run_start() -> str:
    return ev("run_start")


def module_start(module: str) -> str:
    return ev("module_start", module=module)


def ran(module: str, test: str, state: str) -> list[str]:
    """One test that started and finished."""
    return [ev("test_start", module=module, test=test), ev("test_end", module=module, test=test, state=state)]


def module_end(module: str, state: str) -> str:
    return ev("module_end", module=module, state=state, errors=0)


def run_end(reason: str = "failed") -> str:
    return ev("run_end", reason=reason, unhandled_errors=0)


def entry(module: str, test: str | None) -> dict:
    return {"module": module, "test": test}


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
                    module_start(B), ev("test_start", module=B, test="b > hangs"),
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
    failed: list[dict],
    unfinished: list[dict] = (),
    step_exit: int = 1,
    tree_oid: str | None = None,
) -> dict[str, str]:
    """A gui record in the inputs, as a recording run leaves it; the knob naming it."""
    record = inputs / "planted-record-gui.json"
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


def _both(*setups: Setup) -> Setup:
    def setup(inputs: Path) -> dict[str, str]:
        env: dict[str, str] = {}
        for each in setups:
            env.update(each(inputs) or {})
        return env

    return setup


class Confirmation:
    """A confirm run's merged outcome, what its stubs logged, and the planted record's bytes before and after."""

    def __init__(self, side: Side, stub_log: str, planted: tuple[bytes, bytes]):
        self.side, self.stub_log, self.planted = side, stub_log, planted

    @property
    def runner_calls(self) -> list[str]:
        return [line for line in self.stub_log.splitlines() if line.split(" ", 1)[0] == NODE_RUNNER]

    def runner_argv(self) -> list[list[str]]:
        return [line.split()[1:] for line in self.runner_calls]


def confirm(label: str, recorded: Setup, rerun: Setup, **env: str) -> Confirmation:
    """A confirm run of the lane over the planted gui record `recorded` plants; the rerun is `rerun`."""
    bytes_before: list[bytes] = []

    def setup(inputs: Path) -> dict[str, str]:
        planted = recorded(inputs)
        bytes_before.append(Path(planted["REIFY_VERIFY_CONFIRM_RECORD_GUI"]).read_bytes())
        return {**planted, **(rerun(inputs) or {})}

    kept = []

    def keep(ran_side: Side) -> None:
        log = ran_side.root / "stub.log"
        after = (ran_side.inputs / "planted-record-gui.json").read_bytes()
        kept.append((log.read_text(encoding="utf-8") if log.exists() else "", after))

    side = run_lane(stubbed(label, *CONFIRM, setup=setup, **env), keep=keep, merged=True)
    stub_log, after = kept[0]
    return Confirmation(side, stub_log, (bytes_before[0], after))


def gui_id(module: str, test: str | None = None) -> str:
    return f"gui/{module} > {test}" if test is not None else f"gui/{module}"


class TestTheConfirmRerunsTheGuiRecord(unittest.TestCase):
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

    def assert_answer(self, confirmation: Confirmation, exit_code: int, stdout: str):
        outcome = confirmation.side.outcome
        self.assertEqual((outcome.returncode, outcome.stdout), (exit_code, stdout), confirmation.stub_log)

    def assert_refused(self, confirmation: Confirmation, *named: str) -> str:
        outcome = confirmation.side.outcome
        self.assertEqual(outcome.returncode, 64, outcome.stdout)
        lines = outcome.stdout.splitlines()
        self.assertEqual(len(lines), 1, outcome.stdout)
        self.assertTrue(lines[0].startswith(REFUSED_PREFIX), lines[0])
        for text in named:
            self.assertIn(text, lines[0])
        return lines[0]

    def test_c1_prints_the_recorded_failure_that_still_fails(self):
        self.assert_answer(self.c1, 100, f"{gui_id(A, 'a > fails')}\n")

    def test_c1_reruns_the_recorded_modules_once(self):
        self.assertEqual(self.c1.runner_argv(), [[A, B]], self.c1.stub_log)

    def test_c2_a_rerun_that_passes_confirms_nothing(self):
        self.assert_answer(self.c2, 0, "")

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


if __name__ == "__main__":
    unittest.main(verbosity=2)
