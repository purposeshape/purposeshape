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
nothing. This module never imports reify_verify.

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


if __name__ == "__main__":
    unittest.main(verbosity=2)
