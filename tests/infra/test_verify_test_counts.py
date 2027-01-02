#!/usr/bin/env python3
"""
test_verify_test_counts.py — verify's test-count attestation for dark-factory's
verify cache (task 11975).

When dark-factory names a path in DF_VERIFY_TEST_COUNTS, a verify run that
executed every step of its plan writes there how many tests it selected and
how many it reported; dark-factory's verify cache records a tree green only
when the two agree. Pinned here, in process and through verify.py:

- the dark-factory contract the attestation module writes (its env name,
  schema, the counts' invariants and the atomic write);
- each reader in reify_verify.testcounts, one per plan.CountedBy, over real
  files in a scratch directory: what it counts, and that every input it
  cannot count is an Unknown naming why, never an exception; and
  verify_events_lib.first_run, the run fold the run_all reader shares with
  the verify ledger;
- the tally (testcounts.open_tally) driven step by step over real plan
  Steps, one per plan.CountedBy, so a way of counting with no reader fails
  here; and which run_all event file it reads with and without a journal;
- whole runs of `python3 -I -B scripts/verify.py` in the shared clone, on
  executor_harness's stub farm, whose stubs plant each step's own counts
  record: what the attestation holds after a green run, an honestly short
  one, a run a failure stopped, a run with an uncountable pass, a nested
  run, an empty plan and a run dark-factory asked nothing of; and that
  DF_VERIFY_TEST_COUNTS never reaches a step.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_test_counts.sh.
"""

import contextlib
import dataclasses
import json
import os
import shlex
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import verify_events_lib  # noqa: E402
from executor_harness import (  # noqa: E402
    ALL_PASS_JUNIT,
    NODE_RUNNER,
    TWO_FAILURES_JUNIT,
    Scenario,
    Side,
    apply_overlay,
    discard_farm,
    junit_of,
    nextest_reports_per_pass,
    plant_release_artifacts,
    program_knob,
    run_many_py,
    stubbed,
    tool_knob,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402

from reify_verify import attestation, nextest, testcounts  # noqa: E402
from reify_verify.gatepaths import RUN_ALL  # noqa: E402
from reify_verify.attestation import TestCounts  # noqa: E402
from reify_verify.journal import TIMING_OUT  # noqa: E402
from reify_verify.nextest import ConfigOrigin, NextestConfig, PassKind, PassSpec, TestRunner  # noqa: E402
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import (  # noqa: E402
    CountedBy,
    Guarded,
    InfraCheck,
    InfraLeafLoop,
    Launcher,
    NodeLaneStart,
    NodeProject,
    Script,
    Step,
    StepKind,
    Workspace,
)
from reify_verify.policy import Profile  # noqa: E402
from reify_verify.programs import PassName  # noqa: E402
from reify_verify.testcounts import Unknown  # noqa: E402
from reify_verify.unitdocuments import Uncounted  # noqa: E402


def tearDownModule():
    discard_clone()
    discard_farm()


class ScratchDir(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.dir = Path(scratch.name)


class ReaderCase(ScratchDir):
    def assert_unknown(self, reading, *named: str) -> None:
        """`reading` is an Unknown whose reason names each of `named`."""
        self.assertIsInstance(reading, Unknown, reading)
        for part in named:
            self.assertIn(part, reading.reason)


class TestAttestationContract(ScratchDir):
    """The file dark-factory reads: named by DF_VERIFY_TEST_COUNTS, exactly three fields, written whole."""

    def test_the_variable_and_the_schema(self):
        self.assertEqual(attestation.TEST_COUNTS_ENV, "DF_VERIFY_TEST_COUNTS")
        self.assertEqual(attestation.SCHEMA, "df.verify-test-counts/1")

    def test_counts_are_frozen_and_add(self):
        counts = TestCounts(3, 2)
        with self.assertRaises(dataclasses.FrozenInstanceError):
            counts.selected = 4
        self.assertEqual(TestCounts(3, 2) + TestCounts(4, 4), TestCounts(7, 6))
        self.assertEqual(TestCounts(0, 0) + TestCounts(1, 1), TestCounts(1, 1))

    def test_counts_dark_factory_would_refuse_are_never_built(self):
        cases = (
            ("a negative selection", -1, 0),
            ("a negative report", 2, -1),
            ("a float", 1.0, 1),
            ("a string", "1", 1),
            ("a bool selection", True, 1),
            ("a bool report", 1, False),
            ("None", None, 0),
            ("more reported than selected", 2, 3),
        )
        for label, selected, reported in cases:
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    TestCounts(selected, reported)
                message = str(raised.exception)
                self.assertIn(f"selected={selected!r}", message)
                self.assertIn(f"reported={reported!r}", message)

    def test_equal_and_short_reports_are_built(self):
        self.assertEqual((TestCounts(5, 5).selected, TestCounts(5, 5).reported), (5, 5))
        self.assertEqual((TestCounts(5, 4).selected, TestCounts(5, 4).reported), (5, 4))

    def test_the_file_holds_exactly_the_three_fields(self):
        path = self.dir / "counts.json"
        attestation.write(path, TestCounts(5, 4))
        self.assertEqual(
            json.loads(path.read_text(encoding="utf-8")),
            {"schema": "df.verify-test-counts/1", "selected": 5, "reported": 4},
        )
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_the_write_replaces_an_existing_file(self):
        path = self.dir / "counts.json"
        path.write_text("stale", encoding="utf-8")
        attestation.write(path, TestCounts(1, 1))
        self.assertEqual(json.loads(path.read_text(encoding="utf-8"))["selected"], 1)
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_a_directory_that_does_not_exist_is_an_error_and_creates_nothing(self):
        path = self.dir / "absent" / "counts.json"
        with self.assertRaises(OSError):
            attestation.write(path, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), [])

    def test_a_failed_replace_leaves_no_temporary_file(self):
        target = self.dir / "a-directory"
        target.mkdir()
        with self.assertRaises(OSError):
            attestation.write(target, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), ["a-directory"])
        self.assertEqual(os.listdir(target), [])


class TestNextestCounts(ReaderCase):
    """A pass's tests are its JUnit report's testcases, vouched for as the whole selection by exit 0 alone."""

    def report(self, text: str | None) -> Path:
        path = self.dir / "reify-confirm.xml"
        if text is not None:
            path.write_text(text, encoding="utf-8")
        return path

    def test_a_green_pass_reports_every_testcase(self):
        self.assertEqual(testcounts.nextest_counts(self.report(ALL_PASS_JUNIT), 0), TestCounts(1, 1))
        self.assertEqual(testcounts.nextest_counts(self.report(TWO_FAILURES_JUNIT), 0), TestCounts(3, 3))

    def test_a_red_pass_is_unknown(self):
        self.assert_unknown(testcounts.nextest_counts(self.report(TWO_FAILURES_JUNIT), 100), "100")

    def test_an_absent_report_is_unknown(self):
        path = self.report(None)
        self.assert_unknown(testcounts.nextest_counts(path, 0), str(path))

    def test_a_malformed_report_is_unknown(self):
        path = self.report(ALL_PASS_JUNIT[: len(ALL_PASS_JUNIT) // 2])
        self.assert_unknown(testcounts.nextest_counts(path, 0), str(path))


def event(pid: int, name: str, **fields) -> dict:
    return {"v": 1, "ts_ns": 1, "pid": pid, "event": name, **fields}


def run_start(pid: int, discovered) -> dict:
    return event(pid, "run_start", run_id="r", scope="all", branch="pool", discovered=discovered)


def member_finish(pid: int, member: str, attempt: int = 1, verdict: str = "PASS") -> dict:
    rc = None if verdict == "SKIP" else int(verdict == "FAIL")
    return event(pid, "member_finish", member=member, attempt=attempt, rc=rc, verdict=verdict)


def run_finish(pid: int, discovered: int) -> dict:
    return event(pid, "run_finish", discovered=discovered, failures=0, failed=[], flaky=[], skipped=[])


class TestRunAllCounts(ReaderCase):
    """The pool's members: selected is its run_start's discovered, reported each member that finished."""

    def events(self, *records: dict) -> Path:
        path = self.dir / "run-all.jsonl"
        path.write_text("".join(json.dumps(record) + "\n" for record in records), encoding="utf-8")
        return path

    def test_every_member_finished(self):
        path = self.events(
            run_start(7, 3),
            member_finish(7, "test_a.sh"),
            member_finish(7, "test_b.sh", 1, "FAIL"),
            member_finish(7, "test_c.sh"),
            member_finish(7, "test_b.sh", 2, "PASS"),
            run_finish(7, 3),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(3, 3))

    def test_an_unfinished_member_is_reported_short(self):
        path = self.events(run_start(7, 3), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh"))
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(3, 2))

    def test_a_member_subset_skip_is_reported(self):
        path = self.events(
            run_start(7, 2), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh", 0, "SKIP"),
            run_finish(7, 2),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(2, 2))

    def test_a_nested_runs_records_are_not_this_runs(self):
        path = self.events(
            run_start(7, 2),
            member_finish(7, "test_a.sh"),
            run_start(8, 5),
            member_finish(8, "test_x.sh"),
            member_finish(8, "test_y.sh"),
            run_finish(8, 5),
            member_finish(7, "test_b.sh"),
            run_finish(7, 2),
            member_finish(9, "test_z.sh"),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(2, 2))

    def test_no_run_start_is_unknown(self):
        path = self.events(member_finish(7, "test_a.sh"))
        self.assert_unknown(testcounts.run_all_counts(path), str(path))

    def test_an_absent_file_is_unknown(self):
        path = self.dir / "never-written.jsonl"
        self.assert_unknown(testcounts.run_all_counts(path), str(path))

    def test_a_file_it_cannot_read_is_unknown(self):
        path = self.dir / "a-directory.jsonl"
        path.mkdir()
        self.assert_unknown(testcounts.run_all_counts(path), str(path), "cannot be read")

    def test_a_discovered_count_that_is_not_an_int_is_unknown(self):
        for discovered in ("3", None, True, 2.0):
            with self.subTest(discovered=discovered):
                path = self.events(run_start(7, discovered), member_finish(7, "test_a.sh"))
                self.assert_unknown(testcounts.run_all_counts(path), "discovered")

    def test_more_members_finished_than_discovered_is_unknown(self):
        path = self.events(run_start(7, 1), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh"))
        self.assert_unknown(testcounts.run_all_counts(path), str(path))


def vitest_module(project: str, module: str, collected: bool, selected: int, reported: int) -> dict:
    return {"project": project, "module": module, "collected": collected, "selected": selected, "reported": reported}


class TestVitestCounts(ReaderCase):
    """The gui reporter's lines, one per vitest run: the latest entry for a (project, module) wins."""

    def lines(self, *runs) -> Path:
        path = self.dir / "vitest.jsonl"
        text = "".join((run if isinstance(run, str) else json.dumps({"v": 1, "modules": run})) + "\n" for run in runs)
        path.write_text(text, encoding="utf-8")
        return path

    def test_one_run_sums_its_modules(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 3, 3), vitest_module("shared", "src/b.test.ts", True, 2, 1)]
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(5, 4))

    def test_a_module_is_keyed_by_its_project_too(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 1, 1), vitest_module("fresh", "src/a.test.ts", True, 2, 2)]
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(3, 3))

    def test_a_retry_replaces_the_modules_it_re_runs(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 3, 3), vitest_module("shared", "src/b.test.ts", True, 2, 1)],
            [vitest_module("shared", "src/b.test.ts", True, 2, 2)],
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(5, 5))

    def test_a_module_last_left_uncollected_is_unknown(self):
        cases = (
            ("in its only run", ([vitest_module("shared", "src/a.test.ts", False, 0, 0)],)),
            (
                "in the retry",
                (
                    [vitest_module("shared", "src/a.test.ts", True, 3, 3)],
                    [vitest_module("shared", "src/a.test.ts", False, 0, 0)],
                ),
            ),
        )
        for label, runs in cases:
            with self.subTest(label):
                self.assert_unknown(testcounts.vitest_counts(self.lines(*runs)), "src/a.test.ts")

    def test_a_module_collected_by_the_retry_is_known(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", False, 0, 0)],
            [vitest_module("shared", "src/a.test.ts", True, 4, 4)],
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(4, 4))

    def test_a_run_with_no_module_counts_nothing(self):
        self.assertEqual(testcounts.vitest_counts(self.lines([])), TestCounts(0, 0))

    def test_a_line_it_cannot_read_is_unknown(self):
        good = vitest_module("shared", "src/a.test.ts", True, 1, 1)
        cases = (
            ("not json", "{not json"),
            ("another version", json.dumps({"v": 2, "modules": [good]})),
            ("modules not a list", json.dumps({"v": 1, "modules": {}})),
            ("a string count", json.dumps({"v": 1, "modules": [{**good, "selected": "1"}]})),
            ("a bool count", json.dumps({"v": 1, "modules": [{**good, "reported": True}]})),
            ("a missing field", json.dumps({"v": 1, "modules": [{k: v for k, v in good.items() if k != "collected"}]})),
            ("more reported than selected", json.dumps({"v": 1, "modules": [{**good, "reported": 2}]})),
        )
        for label, line in cases:
            with self.subTest(label):
                path = self.lines([good], line)
                self.assert_unknown(testcounts.vitest_counts(path), str(path))

    def test_an_absent_or_empty_file_is_unknown(self):
        absent = self.dir / "never-written.jsonl"
        self.assert_unknown(testcounts.vitest_counts(absent), str(absent))
        empty = self.dir / "empty.jsonl"
        empty.write_text("", encoding="utf-8")
        self.assert_unknown(testcounts.vitest_counts(empty), str(empty))


class TestInfraLeafCounts(ReaderCase):
    """A selective leaf runs each regular file its glob matches, so a green loop reported every one."""

    GLOB = "tests/infra/test_a*.sh"

    def setUp(self):
        super().setUp()
        infra = self.dir / "tests" / "infra"
        infra.mkdir(parents=True)
        for name in ("test_a1.sh", "test_a2.sh", "test_b1.sh"):
            (infra / name).write_text("exit 0\n", encoding="utf-8")
        (infra / "test_a_directory.sh").mkdir()

    def test_a_green_loop_reports_every_regular_file(self):
        self.assertEqual(testcounts.infra_leaf_counts(self.GLOB, self.dir, 0), TestCounts(2, 2))

    def test_a_red_loop_is_unknown(self):
        self.assert_unknown(testcounts.infra_leaf_counts(self.GLOB, self.dir, 1), self.GLOB)

    def test_a_glob_matching_nothing_counts_nothing(self):
        self.assertEqual(testcounts.infra_leaf_counts("tests/infra/test_zz*.sh", self.dir, 0), TestCounts(0, 0))


class TestInfraScriptCounts(ReaderCase):
    """The static test check is one member, run when its guard file exists."""

    def test_a_present_guard_is_one_member(self):
        guard = self.dir / "sync_comments_test.sh"
        guard.write_text("exit 0\n", encoding="utf-8")
        self.assertEqual(testcounts.infra_script_counts(guard, 0), TestCounts(1, 1))

    def test_an_absent_or_non_file_guard_is_none(self):
        directory = self.dir / "a-directory"
        directory.mkdir()
        for guard in (self.dir / "absent.sh", directory):
            with self.subTest(guard=guard.name):
                self.assertEqual(testcounts.infra_script_counts(guard, 0), TestCounts(0, 0))

    def test_a_red_check_is_unknown(self):
        guard = self.dir / "sync_comments_test.sh"
        guard.write_text("exit 1\n", encoding="utf-8")
        self.assert_unknown(testcounts.infra_script_counts(guard, 1), str(guard))


class TestFirstRun(unittest.TestCase):
    """verify_events_lib.first_run: the first run_start's records through its run_finish, by its pid."""

    def test_the_first_runs_own_records(self):
        records = [
            member_finish(9, "test_early.sh"),
            run_start(7, 1),
            member_finish(8, "test_nested.sh"),
            member_finish(7, "test_a.sh"),
            run_finish(7, 1),
            member_finish(7, "test_after.sh"),
        ]
        self.assertEqual(verify_events_lib.first_run(records), [records[1], records[3], records[4]])

    def test_without_a_run_start_every_record(self):
        records = [member_finish(9, "test_a.sh"), member_finish(8, "test_b.sh")]
        self.assertEqual(verify_events_lib.first_run(records), records)


LEAF_GLOB = "tests/infra/test_leaf_*.sh"
STATIC_CHECK = "tests/sync_comments_test.sh"
GUI_PROJECT = NodeProject("-f", "gui/package.json", "gui", 10, ("npm ci", "../scripts/gui-vitest-run.sh"))
CONFIRM_JUNIT = "REIFY_VERIFY_CONFIRM_JUNIT"


def nextest_pass() -> Step:
    """A nextest pass's run step as the planner emits it: the last of its steps (task 12926), the one its
    JUnit report counts."""
    runner = TestRunner(
        prio="", test_threads=None, config=NextestConfig("nextest.toml", ConfigOrigin.OVERRIDE),
        heavy_filter="H", no_fail_fast=False, confirm=None,
    )
    spec = PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m", build_wall="60m", list_wall="10m")
    return nextest.emit_steps(spec, runner)[-1]


def guarded_script(path: str) -> Guarded:
    return Guarded("-f", path, Script(path, wall="10m", launcher=Launcher.BASH))


def guarded_check(path: str) -> Guarded:
    return Guarded("-f", path, InfraCheck(Script(path, launcher=Launcher.BASH), "10m"))


def write_lines(path: Path, *records: dict) -> None:
    with path.open("a", encoding="utf-8") as out:
        out.write("".join(json.dumps(record) + "\n" for record in records))


@dataclasses.dataclass(frozen=True)
class CountedStep:
    """A counted step, what its command writes while it runs (`during`) and after it ended, before
    the run attests (`after`: the background node lane's reporter, written before the join), and the
    counts its reading holds. Each callable gets the env the step ran under."""

    label: str
    step: Step
    during: Callable[[Mapping[str, str]], None]
    counts: TestCounts
    after: Callable[[Mapping[str, str]], None] | None = None


@contextlib.contextmanager
def fd2_into(sink: list[str]):
    """Collect what is written to fd 2, where diagnostics.emit writes, into `sink`."""
    with tempfile.TemporaryFile() as capture:
        saved = os.dup(2)
        os.dup2(capture.fileno(), 2)
        try:
            yield
        finally:
            os.dup2(saved, 2)
            os.close(saved)
            capture.seek(0)
            sink.extend(capture.read().decode("utf-8", "replace").splitlines())


class TestTallyOverPlanSteps(ScratchDir):
    """The tally, driven through step_env, step_began, step_ended and attest as the executor drives it,
    over the Steps the planner builds: every way of counting has a reader that counts its step."""

    def setUp(self):
        super().setUp()
        self.repo = self.dir / "repo"
        (self.repo / "tests" / "infra").mkdir(parents=True)
        self.tmp = self.dir / "tmp"
        self.tmp.mkdir()
        self.attestation = self.dir / "test-counts.json"
        self.env = {CONFIRM_JUNIT: str(self.dir / "reify-confirm.xml")}

    def write_report(self, env: Mapping[str, str]) -> None:
        Path(env[CONFIRM_JUNIT]).write_text(ALL_PASS_JUNIT, encoding="utf-8")

    def write_vitest_line(self, env: Mapping[str, str]) -> None:
        write_lines(
            Path(env[testcounts.VITEST_COUNTS_ENV]),
            {"v": 1, "modules": [vitest_module("shared", "src/a.test.ts", True, 4, 4)]},
        )

    def write_pool_events(self, env: Mapping[str, str]) -> None:
        write_lines(
            Path(env[TIMING_OUT]),
            run_start(31, 3), member_finish(31, "test_a.sh"), member_finish(31, "test_b.sh"), run_finish(31, 3),
        )

    def plant_leaves(self, _env: Mapping[str, str]) -> None:
        for name in ("test_leaf_1.sh", "test_leaf_2.sh", "test_other.sh"):
            (self.repo / "tests" / "infra" / name).write_text("exit 0\n", encoding="utf-8")
        (self.repo / "tests" / "infra" / "test_leaf_dir.sh").mkdir()

    def plant_static_check(self, _env: Mapping[str, str]) -> None:
        (self.repo / STATIC_CHECK).write_text("exit 0\n", encoding="utf-8")

    def cases(self) -> dict[CountedBy, tuple[CountedStep, ...]]:
        """Each way of counting's steps, as the planner builds them."""
        return {
            CountedBy.NEXTEST_JUNIT: (CountedStep("a nextest pass", nextest_pass(), self.write_report, TestCounts(1, 1)),),
            CountedBy.VITEST_REPORT: (
                CountedStep(
                    "the plain lane's gui project",
                    Step(StepKind.TOOL, Phase.GUI_NODE, GUI_PROJECT, None, None, counted_by=CountedBy.VITEST_REPORT),
                    self.write_vitest_line,
                    TestCounts(4, 4),
                ),
                CountedStep(
                    "the node lane's start, its counts written before the join",
                    Step(
                        StepKind.MAIN_SHELL, Phase.GUI_NODE_LAUNCH, NodeLaneStart((GUI_PROJECT,)), None, None,
                        counted_by=CountedBy.VITEST_REPORT,
                    ),
                    lambda _env: None,
                    TestCounts(4, 4),
                    after=self.write_vitest_line,
                ),
            ),
            CountedBy.RUN_ALL_EVENTS: (
                CountedStep(
                    "the run_all pool",
                    Step(
                        StepKind.TOOL, Phase.INFRA_POOL, guarded_script(RUN_ALL.path), RUN_ALL.path, RUN_ALL.path,
                        counted_by=CountedBy.RUN_ALL_EVENTS,
                    ),
                    self.write_pool_events,
                    TestCounts(3, 2),
                ),
            ),
            CountedBy.INFRA_LEAF_GLOB: (
                CountedStep(
                    "a selective leaf, its glob expanded under the repo root",
                    Step(
                        StepKind.TOOL, Phase.INFRA_SELECTIVE,
                        InfraLeafLoop(LEAF_GLOB, (), "10m", "env -u GIT_DIR", ()), None, None,
                        counted_by=CountedBy.INFRA_LEAF_GLOB,
                    ),
                    self.plant_leaves,
                    TestCounts(2, 2),
                ),
            ),
            CountedBy.INFRA_SCRIPT: (
                CountedStep(
                    "the static test check, its guard under the repo root",
                    Step(
                        StepKind.TOOL, Phase.INFRA_STATIC, guarded_check(STATIC_CHECK), STATIC_CHECK, STATIC_CHECK,
                        counted_by=CountedBy.INFRA_SCRIPT,
                    ),
                    self.plant_static_check,
                    TestCounts(1, 1),
                ),
            ),
        }

    def drive(self, cases, *, left_out=None, journaled: bool = False, env: Mapping[str, str] | None = None):
        """Run `cases` through a fresh tally as the executor would, all green, and attest with the tests of the
        programs `left_out`, by pass; (attestation, fd-2 lines)."""
        tally = testcounts.open_tally(
            {attestation.TEST_COUNTS_ENV: str(self.attestation), "TMPDIR": str(self.tmp)}, self.repo, journaled
        )
        self.assertIsInstance(tally, testcounts.TestTally)
        self.addCleanup(tally.close)
        self.attestation.unlink(missing_ok=True)
        lines: list[str] = []
        with fd2_into(lines):
            afters = []
            for index, case in enumerate(cases):
                step_env = tally.step_env(index, case.step, self.env if env is None else env)
                tally.step_began(index, case.step, step_env)
                case.during(step_env)
                tally.step_ended(index, case.step, step_env, 0)
                if case.after is not None:
                    afters.append((case.after, step_env))
            for after, step_env in afters:
                after(step_env)
            tally.attest(left_out or {})
        attested = json.loads(self.attestation.read_text(encoding="utf-8")) if self.attestation.exists() else None
        return attested, lines

    def assert_attests(self, attested, lines, counts: TestCounts) -> None:
        self.assertEqual(
            attested,
            {"schema": attestation.SCHEMA, "selected": counts.selected, "reported": counts.reported},
            "\n".join(lines),
        )
        self.assertEqual(lines, [])

    def test_every_way_of_counting_has_a_reader_that_counts_its_step(self):
        cases = self.cases()
        for counted_by in CountedBy:
            self.assertIn(counted_by, cases, f"no plan step counted by {counted_by}: add one here, and its reader")
            for case in cases[counted_by]:
                with self.subTest(counted_by=counted_by.value, step=case.label):
                    self.assertIs(case.step.counted_by, counted_by)
                    attested, lines = self.drive((case,))
                    self.assert_attests(attested, lines, case.counts)

    def test_a_run_of_every_way_attests_their_sum(self):
        every = [case for steps in self.cases().values() for case in steps]
        attested, lines = self.drive(every)
        self.assert_attests(attested, lines, sum((case.counts for case in every), TestCounts(0, 0)))

    def test_without_a_journal_an_inherited_event_file_is_not_read(self):
        inherited = self.dir / "inherited.run-all.jsonl"
        write_lines(inherited, run_start(17, 9), member_finish(17, "test_other.sh"))
        before = inherited.read_bytes()
        (pool,) = self.cases()[CountedBy.RUN_ALL_EVENTS]
        attested, lines = self.drive((pool,), env={**self.env, TIMING_OUT: str(inherited)})
        self.assert_attests(attested, lines, pool.counts)
        self.assertEqual(inherited.read_bytes(), before)

    def test_with_a_journal_its_event_file_is_read(self):
        journal_file = self.dir / "journal" / "step-0.run-all.jsonl"
        journal_file.parent.mkdir()
        (pool,) = self.cases()[CountedBy.RUN_ALL_EVENTS]
        attested, lines = self.drive((pool,), journaled=True, env={**self.env, TIMING_OUT: str(journal_file)})
        self.assert_attests(attested, lines, pool.counts)
        self.assertIn('"run_start"', journal_file.read_text(encoding="utf-8"), "the pool wrote the journal's file")

    def a_debug_pass(self, report: str | None = ALL_PASS_JUNIT) -> CountedStep:
        """A debug pass that leaves `report`, or none; its counts are ALL_PASS_JUNIT's one test."""

        def leave(env: Mapping[str, str]) -> None:
            if report is not None:
                Path(env[CONFIRM_JUNIT]).write_text(report, encoding="utf-8")

        return CountedStep("the debug pass", nextest_pass(), leave, TestCounts(1, 1))

    def test_the_tests_of_programs_a_pass_went_without_are_selected_and_reported(self):
        """Task 12930: they are replays no nextest report holds."""
        (pool,) = self.cases()[CountedBy.RUN_ALL_EVENTS]
        for label, cases, left_out, counts in (
            ("beside tests that ran", (self.a_debug_pass(),), {PassName.DEBUG: 2}, TestCounts(3, 3)),
            ("a pass that ran none", (self.a_debug_pass(junit_of(0)),), {PassName.DEBUG: 2}, TestCounts(2, 2)),
            ("another pass's", (self.a_debug_pass(),), {PassName.RELEASE: 2}, TestCounts(1, 1)),
            ("once, beside a step of no pass", (self.a_debug_pass(), pool), {PassName.DEBUG: 2}, TestCounts(6, 5)),
        ):
            with self.subTest(label):
                attested, lines = self.drive(cases, left_out=left_out)
                self.assert_attests(attested, lines, counts)

    def assert_withheld(self, case: CountedStep, left_out, *parts: str) -> None:
        attested, lines = self.drive((case,), left_out=left_out)
        self.assertIsNone(attested)
        self.assertEqual(len(lines), 1, lines)
        for part in (WITHHELD, "debug_nextest", *parts):
            self.assertIn(part, lines[0])

    def test_tests_left_out_that_nobody_counted_withhold_the_attestation(self):
        self.assert_withheld(self.a_debug_pass(), {PassName.DEBUG: Uncounted("close exited 1")}, "close exited 1")

    def test_a_missing_report_is_a_fault_whatever_was_left_out(self):
        """nextest writes a report of no test for an empty run (test_test_programs_build.py), so a pass that left
        none was cut short."""
        self.assert_withheld(self.a_debug_pass(None), {PassName.DEBUG: 2}, "JUnit report")


ATTESTATION = "test-counts.json"
MERGE_TEST = ("test", "--scope", "all", "--include-infra")
COUNTED_NAMES = "DF_VERIFY_TEST_COUNTS REIFY_VITEST_TEST_COUNTS"
PASSES = {"debug": 3, "release": 2, "gui_feature": 1}
GUI_MODULES = (vitest_module("shared", "src/a.test.ts", True, 3, 3), vitest_module("shared", "src/b.test.ts", True, 2, 2))
# The sidecar's vitest config names no project, so its reporter reports "".
SIDECAR_MODULES = (vitest_module("", "sidecar/src/c.test.ts", True, 6, 6),)
POOL_MEMBERS = 4
# The plan's counted steps: the three nextest passes, the run_all pool, the gui vitest run (5 tests),
# the sidecar vitest run (6) and the static test check (tests/sync_comments_test.sh, one member).
EVERY_TEST = sum(PASSES.values()) + POOL_MEMBERS + 5 + 6 + 1
# A vitest step's env reaches every npm call of its project: the gui's `npm ci` and `npm run typecheck`,
# and the sidecar's `npm ci`, two typechecks and `npm test`.
VITEST_STEPS_NPM_CALLS = 2 + 4
WITHHELD = "test-count attestation"


def vitest_run(line: Path, modules) -> str:
    """The stub body of a vitest run that ran `modules`: it appends its line, kept at `line`, where verify asks."""
    line.write_text(json.dumps({"v": 1, "modules": list(modules)}) + "\n", encoding="utf-8")
    return f'[ -z "${{REIFY_VITEST_TEST_COUNTS:-}}" ] || cat {shlex.quote(str(line))} >> "$REIFY_VITEST_TEST_COUNTS"\n'


def counted_run(
    *, finished=POOL_MEMBERS, run_all_rc=0, reports=True, stale_report=False, attest=True, inherited_events=False
):
    """A setup whose stubs plant each counted step's record: per-pass JUnit reports (unless not
    `reports`), the pool's C2 events in REIFY_RUN_ALL_TIMING_OUT (POOL_MEMBERS discovered, `finished`
    finished, then exit `run_all_rc`) and one line per vitest run in REIFY_VITEST_TEST_COUNTS, the
    gui's from its runner and the sidecar's from `npm test`. With `stale_report`,
    REIFY_VERIFY_CONFIRM_JUNIT already holds a report when the run starts. With
    `attest`, DF_VERIFY_TEST_COUNTS names ATTESTATION in the inputs. With `inherited_events`,
    verify's own env names a REIFY_RUN_ALL_TIMING_OUT already holding another run's records."""

    def setup(inputs: Path) -> dict[str, str]:
        env = dict(nextest_reports_per_pass(PASSES)(inputs)) if reports else {}
        events = inputs / "run-all-events.jsonl"
        records = [run_start(4242, POOL_MEMBERS)] + [
            member_finish(4242, f"test_member_{n}.sh") for n in range(finished)
        ]
        events.write_text("".join(json.dumps(record) + "\n" for record in records), encoding="utf-8")
        run_all = inputs / "run-all"
        write_stub(
            run_all,
            f'[ -z "${{REIFY_RUN_ALL_TIMING_OUT:-}}" ] || cat {shlex.quote(str(events))} >> "$REIFY_RUN_ALL_TIMING_OUT"\n'
            f"exit {run_all_rc}\n",
        )
        runner = inputs / "gui-vitest-run"
        write_stub(runner, vitest_run(inputs / "gui-counts.jsonl", GUI_MODULES))
        npm = inputs / "npm"
        write_stub(npm, f'[ "$*" = test ] || exit 0\n{vitest_run(inputs / "sidecar-counts.jsonl", SIDECAR_MODULES)}')
        env[tool_knob(RUN_ALL.path, "EXEC")] = str(run_all)
        env[tool_knob(NODE_RUNNER, "EXEC")] = str(runner)
        env[program_knob("npm", "EXEC")] = str(npm)
        if stale_report:
            stale = inputs / "stale-report.xml"
            stale.write_text(ALL_PASS_JUNIT, encoding="utf-8")
            env["REIFY_VERIFY_CONFIRM_JUNIT"] = str(stale)
        if attest:
            env[attestation.TEST_COUNTS_ENV] = str(inputs / ATTESTATION)
        if inherited_events:
            inherited = inputs / "inherited-events.jsonl"
            write_lines(inherited, run_start(1111, 9), member_finish(1111, "test_another_runs.sh"))
            env[TIMING_OUT] = str(inherited)
        return env

    return setup


def attest_only(inputs: Path) -> dict[str, str]:
    return {attestation.TEST_COUNTS_ENV: str(inputs / ATTESTATION)}


@dataclasses.dataclass(frozen=True)
class CountsSeen:
    """What a run left on disk: the attestation's fields, the stubs' env lines and the tally's scratch dirs."""

    attestation: dict | None
    stub_env: tuple[str, ...]
    tally_dirs: tuple[str, ...]


def _counts_seen(side: Side) -> CountsSeen:
    path = side.inputs / ATTESTATION
    env = side.stub_env.read_text(encoding="utf-8").splitlines() if side.stub_env.exists() else []
    return CountsSeen(
        attestation=json.loads(path.read_text(encoding="utf-8")) if path.exists() else None,
        stub_env=tuple(env),
        tally_dirs=tuple(sorted(p.name for p in (side.root / "tmp").glob("reify-verify-counts.*"))),
    )


def merge_run(label: str, setup, **env) -> Scenario:
    return stubbed(label, *MERGE_TEST, DF_VERIFY_ROLE="merge", STUB_ENV_NAMES=COUNTED_NAMES, setup=setup, **env)


class TestAttestedRuns(unittest.TestCase):
    """verify.py writes the attestation only after executing every step, and only when every count is known."""

    SCENARIOS = {
        "green": merge_run("every step green", counted_run()),
        "short pool": merge_run("the pool finishes 3 of its 4 members", counted_run(finished=POOL_MEMBERS - 1)),
        "red pool": merge_run("the pool fails", counted_run(run_all_rc=1)),
        "no report": merge_run("a pass leaves no report", counted_run(reports=False, stale_report=True)),
        "not asked": merge_run("dark-factory asks for no attestation", counted_run(attest=False)),
        "no journal": merge_run("a nested run keeps no journal", counted_run(), REIFY_VERIFY_RUN_ID="1-2-3"),
        "inherited events": merge_run(
            "a run keeping no journal inherits another run's event file",
            counted_run(inherited_events=True),
            REIFY_VERIFY_RUN_ID="1-2-3",
        ),
        "empty plan": stubbed(
            "nothing staged", "test", "--scope", "staged", DF_VERIFY_ROLE="task", setup=attest_only
        ),
    }

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay([cls.SCENARIOS["green"]])
        cls.runs = dict(zip(cls.SCENARIOS, run_many_py(cls.SCENARIOS.values(), _counts_seen)))

    def run_of(self, name: str, status: int | None = 0):
        side, seen = self.runs[name]
        if status is not None:
            self.assertEqual(side.outcome.returncode, status, side.outcome.stderr)
        return side.outcome, seen

    def assert_attested(self, seen: CountsSeen, selected: int, reported: int):
        self.assertEqual(
            seen.attestation, {"schema": "df.verify-test-counts/1", "selected": selected, "reported": reported}
        )
        self.assertEqual(seen.tally_dirs, ())

    def env_lines(self, seen: CountsSeen, name: str) -> list[tuple[str, str]]:
        """(stub label, what it saw of `name`: its value, or None when unset)."""
        seen_lines = []
        for line in seen.stub_env:
            label, record = line.split(" ", 1)
            if record == f"{name} unset":
                seen_lines.append((label, None))
            elif record.startswith(f"{name}="):
                seen_lines.append((label, record.removeprefix(f"{name}=")))
        return seen_lines

    def test_a_green_run_attests_every_test(self):
        _, seen = self.run_of("green")
        self.assert_attested(seen, EVERY_TEST, EVERY_TEST)

    def test_a_pool_that_finished_short_is_attested_short(self):
        _, seen = self.run_of("short pool")
        self.assert_attested(seen, EVERY_TEST, EVERY_TEST - 1)

    def test_a_run_a_failure_stopped_attests_nothing(self):
        outcome, seen = self.run_of("red pool", status=None)
        self.assertNotEqual(outcome.returncode, 0, outcome.stderr)
        self.assertIsNone(seen.attestation)
        self.assertEqual(seen.tally_dirs, ())

    def test_an_uncountable_pass_withholds_the_attestation_and_says_which(self):
        outcome, seen = self.run_of("no report")
        self.assertIsNone(seen.attestation)
        withheld = [line for line in outcome.stderr.splitlines() if WITHHELD in line]
        self.assertEqual(len(withheld), 1, outcome.stderr)
        self.assertIn("debug_nextest", withheld[0])
        self.assertEqual(seen.tally_dirs, ())

    def test_the_attestation_variable_never_reaches_a_step(self):
        _, seen = self.run_of("green")
        df = self.env_lines(seen, attestation.TEST_COUNTS_ENV)
        labels = {label for label, _ in df}
        for label in ("cargo", "npm", NODE_RUNNER, RUN_ALL.path):
            self.assertIn(label, labels, f"premise: the {label} stub ran\n{seen.stub_env}")
        self.assertEqual([entry for entry in df if entry[1] is not None], [])

    def test_only_the_vitest_steps_are_told_where_to_count(self):
        _, seen = self.run_of("green")
        told = self.env_lines(seen, "REIFY_VITEST_TEST_COUNTS")
        self.assertEqual([value is not None for label, value in told if label == NODE_RUNNER], [True])
        self.assertEqual(
            sum(value is not None for label, value in told if label == "npm"), VITEST_STEPS_NPM_CALLS, told
        )
        self.assertEqual([label for label, value in told if value is not None and label not in (NODE_RUNNER, "npm")], [])

    def test_a_run_dark_factory_asked_nothing_of_counts_nothing(self):
        _, seen = self.run_of("not asked")
        self.assertIsNone(seen.attestation)
        told = self.env_lines(seen, "REIFY_VITEST_TEST_COUNTS")
        self.assertTrue(told, "premise: the stubs recorded the variable")
        self.assertEqual([entry for entry in told if entry[1] is not None], [])
        self.assertEqual(seen.tally_dirs, ())

    def test_a_run_keeping_no_journal_still_counts_its_pool(self):
        _, seen = self.run_of("no journal")
        self.assert_attested(seen, EVERY_TEST, EVERY_TEST)

    def test_a_run_keeping_no_journal_counts_its_own_pool_not_an_inherited_event_file(self):
        _, seen = self.run_of("inherited events")
        self.assert_attested(seen, EVERY_TEST, EVERY_TEST)

    def test_an_empty_plan_attests_no_test(self):
        outcome, seen = self.run_of("empty plan")
        self.assertIn("nothing to verify", outcome.stderr)
        self.assert_attested(seen, 0, 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
