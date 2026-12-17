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
each spelled as stdout spells it. A refusal leaves no record, so a stale one is removed. This module never
imports reify_verify.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin wrapper
tests/infra/test_verify_confirm_outcome.sh.
"""

import json
import shlex
import sys
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    ALL_PASS_JUNIT,
    NOW_PASSES,
    RECORDED,
    STILL_FAILING,
    Setup,
    Side,
    apply_overlay,
    cargo_knob,
    confirm_state,
    discard_farm,
    head_tree,
    plant_recording,
    run_lane,
    stubbed,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402

TEST_ALL = ("test", "--scope", "all")
CONFIRM = ("--test-threads=1", "--confirm-failed")
OFFLINE_PLAN = stubbed("the offline test plan", *TEST_ALL, DF_VERIFY_ROLE="offline")
DEBUG_ID_SUFFIX = " (debug profile)"
ANOTHER_TREE = "1" * 40
NOT_RERUN = "tests::probe_not_rerun"
SKIPPED = "tests::probe_skipped"
OUTCOME_KNOB = "REIFY_VERIFY_CONFIRM_OUTCOME"
STALE_OUTCOME = "stale-outcome.json"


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


def nextest_reports(report: str, rc: int) -> Setup:
    """A setup making the farm's `cargo nextest run` plant `report` at REIFY_VERIFY_CONFIRM_JUNIT and exit
    `rc`, as executor_harness.nextest_reports_two_failures does with its own report."""

    def setup(inputs: Path) -> dict[str, str]:
        planted = inputs / "rerun-report.xml"
        planted.write_text(report, encoding="utf-8")
        stub = inputs / "nextest-run"
        write_stub(
            stub,
            'mkdir -p "$(dirname "$REIFY_VERIFY_CONFIRM_JUNIT")"\n'
            f'cp {shlex.quote(str(planted))} "$REIFY_VERIFY_CONFIRM_JUNIT"\n'
            f"exit {rc}\n",
        )
        return {cargo_knob("nextest", "EXEC"): str(stub)}

    return setup


def _both(*setups: Setup) -> Setup:
    def setup(inputs: Path) -> dict[str, str]:
        env: dict[str, str] = {}
        for each in setups:
            env.update(each(inputs) or {})
        return env

    return setup


def _json_or_none(path: Path) -> dict | None:
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else None


def _text(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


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


def outcome_record(reproduced=(), cleared=(), inconclusive=()) -> dict:
    """The outcome record of a confirm on HEAD's tree, each list sorted."""
    return {
        "tree_oid": head_tree(),
        "reproduced": sorted(reproduced),
        "cleared": sorted(cleared),
        "inconclusive": sorted(inconclusive),
    }


def in_debug(*ids: str) -> list[str]:
    return [f"{each}{DEBUG_ID_SUFFIX}" for each in ids]


def answer_of(*ids: str) -> str:
    """The stdout of a confirm whose answer is `ids`: sorted, one per line."""
    return "".join(f"{each}\n" for each in sorted(ids))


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


class TestClearedIdsAreNamed(LaneTestCase):
    """Each recorded id is reproduced, cleared or inconclusive in the outcome record; stdout is unchanged."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        partial = RECORDED + (NOT_RERUN, SKIPPED)
        rerun = nextest_reports(PARTIAL_JUNIT, 100)
        cls.partial = confirm(
            "a: a debug recording partly cleared",
            _both(lambda inputs: plant_recording(inputs, "debug", partial), rerun),
        )
        cls.cleared = confirm(
            "b: a debug recording all cleared",
            _both(lambda inputs: plant_recording(inputs, "debug", (NOW_PASSES,)), nextest_reports(ALL_PASS_JUNIT, 0)),
        )
        cls.release = confirm(
            "c: a release recording partly cleared",
            _both(lambda inputs: plant_recording(inputs, "release", partial), rerun),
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


if __name__ == "__main__":
    unittest.main(verbosity=2)
