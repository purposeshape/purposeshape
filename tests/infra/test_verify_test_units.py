#!/usr/bin/env python3
"""
test_verify_test_units.py — the calls verify makes to dark-factory's test-unit
cache around its Rust test passes (task 12929, skip-unchanged-tests β2) and for
the infra scripts it starts (task 12931, γ). PRD
docs/prds/v0_6/skip-unchanged-tests.md; the contract is dark-factory's
plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4.

Every client here is the stand-in of units_client_stand_in.py.

- TestOpenUnits to TestCleanUp drive reify_verify.testunits, and the cleanup
  that makes its close call, in process, over a temporary repo root and pass
  files written by hand as the naming and describe steps write them;
- TestStubEnvironmentRecord runs one stub of executor_harness's farm alone;
- TestWholeRuns to TestQueries run verify.py in executor_harness's shared clone
  on its stub farm. Every repo script a step runs is a stub; the naming,
  describe and build stubs exec PASS_STEPS, which writes the pass files those
  scripts write. The clone holds one set of pass files, so these runs never
  overlap.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_test_units.sh.
"""

import contextlib
import errno
import itertools
import json
import os
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import tomllib
import unittest
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from unittest import mock

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from executor_harness import (  # noqa: E402
    ALL_PASS_JUNIT,
    BUILD_SCRIPT,
    DESCRIBE_SCRIPT,
    LEDGER_DIR,
    NAMING_SCRIPT,
    NEXTEST_BUILD_CALL,
    NEXTEST_CALL,
    NEXTEST_LIST_CALL,
    NODE_RUNNER,
    Outcome,
    Scenario,
    apply_overlay,
    await_handshake,
    cargo_knob,
    combined,
    confirm_state,
    discard_farm,
    failed_lines,
    junit_of,
    launch,
    nextest_reports,
    open_fifo,
    plant_release_artifacts,
    program_knob,
    run_py,
    stubbed,
    the_farm,
    tool_knob,
)
from scope_record_harness import discard_clone, the_clone  # noqa: E402
from units_client_stand_in import (  # noqa: E402
    CLIENT_VARIABLE,
    SESSION_VARIABLES,
    Call,
    StandIn,
    build_answer,
    session_report,
)
from verify_plan_builders import debug_spec, nextest_run, recording_runner  # noqa: E402
from verify_scenarios import write_stub  # noqa: E402

from reify_verify import atomicfile, attestation, execute, nextest, programs, testunits  # noqa: E402
from reify_verify.detectrecord import Recorder  # noqa: E402
from reify_verify.gatepaths import GUI_CRATE_GUARD, RUN_ALL  # noqa: E402
from reify_verify.journal import Journal  # noqa: E402
from reify_verify.nextest import ConfigOrigin, NextestConfig  # noqa: E402
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import (  # noqa: E402
    Guarded,
    InfraCheck,
    InfraLeafLoop,
    Launcher,
    NextestRun,
    Script,
    SlotFdClosed,
    Step,
    StepKind,
    TestUnitsBegin,
    TestUnitsOpen,
    pass_body,
)
from reify_verify.programs import PassFiles, PassName, Program  # noqa: E402
from reify_verify.sweep import BackgroundVerdict  # noqa: E402
from reify_verify.testcounts import TestTally  # noqa: E402
from reify_verify.unitdocuments import Uncounted, UnitClass, UnitCounts  # noqa: E402

FILES = PassFiles(PassName.DEBUG)
# A pass over a workspace of two packages that share the test name `common`, less gamma, which it does not cover.
NAMED = ("alpha", "alpha::bin/tool", "alpha::common", "alpha::only", "beta", "beta::common")
UNCOVERED = ("gamma",)
CALL_SECS, CLOSE_SECS = "REIFY_TEST_UNITS_CALL_SECS", "REIFY_TEST_UNITS_CLOSE_SECS"
# The calls' deadlines: AMPLE where the client is to answer, so that a slow start on a loaded host fails no case, and
# SHORT where one call hangs, since only that one waits its deadline out.
AMPLE, SHORT = "60", "3"
# A byte that is no UTF-8, as Python reads it from a file name or a variable: it cannot be written back as strict
# UTF-8. verify shows it as RAW_SHOWN in what the client said, and as `printable` gives it in a value of its own.
RAW, RAW_SHOWN = os.fsdecode(b"\xff"), r"\xff"
HAND_OVER = ("REIFY_TEST_UNITS_PASS", "REIFY_TEST_UNITS_LIMIT_SECS", "REIFY_TEST_UNITS_POLICY")
STEP_ENV = {"PATH": os.environ["PATH"], "LD_LIBRARY_PATH": "/plan/loader", "REIFY_AMBIENT_LD_LIBRARY_PATH": "/ambient"}


def deadlines(canned: Mapping[str, object]) -> dict[str, str]:
    """The calls' deadlines for a session whose client answers a call as `canned` (StandIn.answers) says."""
    return dict.fromkeys((CALL_SECS, CLOSE_SECS), SHORT if canned.get("hang") else AMPLE)


def printable(text: str) -> str:
    """`text` as verify prints it: a byte Python could not decode from the environment as its escape."""
    return text.encode("utf-8", "backslashreplace").decode("utf-8")


def class_line(unit_class: str, replayed: int, would_replay: int, ran: int, programs_left_out: int) -> str:
    """What a closed session's run prints of one class."""
    return (
        f"verify.sh: test-unit cache: {unit_class}: {replayed} tests replayed, {would_replay} would have replayed "
        f"but ran, {ran} others ran, {programs_left_out} programs not built"
    )


@contextlib.contextmanager
def stderr_to(fd: int):
    """In the block, fd 2 is `fd`."""
    sys.stderr.flush()
    saved = os.dup(2)
    os.dup2(fd, 2)
    try:
        yield
    finally:
        os.dup2(saved, 2)
        os.close(saved)


def run_step(**fields) -> Step:
    """The debug pass's run step."""
    return Step(StepKind.CARGO, Phase.DEBUG_NEXTEST, SlotFdClosed(nextest_run(**fields)), None, None)


STATIC_CHECK, LEAF_GLOB = "scripts/check_event_inventory.sh", "tests/infra/test_leaf_*.sh"


def infra_step(phase: Phase) -> Step:
    """The step of an infra `phase` as the planner emits it: a static check, a leaf loop or the run_all.sh pool."""
    commands = {
        Phase.INFRA_STATIC: Guarded(
            "-f", STATIC_CHECK, InfraCheck(Script(STATIC_CHECK, launcher=Launcher.BASH), "5m")
        ),
        Phase.INFRA_SELECTIVE: InfraLeafLoop(LEAF_GLOB, (), "10m", "env -u GIT_DIR", ()),
        Phase.INFRA_POOL: Guarded("-f", RUN_ALL.path, Script(RUN_ALL.path, wall="60m", launcher=Launcher.BASH)),
    }
    return Step(StepKind.TOOL, phase, commands[phase], None, None)


INFRA_PHASES = (Phase.INFRA_STATIC, Phase.INFRA_SELECTIVE, Phase.INFRA_POOL)


def units(*binary_ids) -> list[str]:
    return [f"{binary_id}@debug" for binary_id in binary_ids]


def document(binary_ids) -> str:
    entries = [
        {"program": name, "selection": "s", "facts": {"packages": "workspace"}} for name in units(*binary_ids)
    ]
    return json.dumps(
        {"schema": "df.verify-programs/1", "class": "rust", "launch": {"files": [], "facts": {}}, "programs": entries}
    )


class InProcess(unittest.TestCase):
    """A repo root holding the debug pass's files as its naming and describe begin leave them, and a stand-in."""

    RUN = 7

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="verify-test-units-")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve() / "repo"
        self.stand_in = StandIn(self.root.parent / "units")
        self.rebuilds = 0
        self.rebuild_status = 0
        (self.root / FILES.directory).mkdir(parents=True)
        self.name_pass()
        self.named_files = self.pass_files()

    def name_pass(self) -> None:
        """Write what the pass's naming and describe begin steps write."""
        self.write(FILES.programs, "".join(f"{name}\n" for name in NAMED))
        self.write(FILES.left_out, "".join(f"{name}\n" for name in UNCOVERED))
        self.write(FILES.run_args, "")
        self.write(FILES.begin_document, document(NAMED))

    def write(self, relative: str, text: str) -> None:
        (self.root / relative).write_text(text, encoding="utf-8")

    def read(self, relative: str) -> str:
        return (self.root / relative).read_text(encoding="utf-8")

    def pass_files(self) -> tuple[str, str]:
        return self.read(FILES.programs), self.read(FILES.left_out)

    def env(self, **extra) -> dict[str, str]:
        return {"PATH": os.environ["PATH"], **deadlines({}), **self.stand_in.env, **extra}

    @contextlib.contextmanager
    def lines(self, count: int, *parts: str):
        """The block prints exactly `count` lines on fd 2, the first holding every one of `parts`; yields a list
        that holds them once it ends."""
        printed: list[str] = []
        with tempfile.TemporaryFile() as captured:
            with stderr_to(captured.fileno()):
                yield printed
            captured.seek(0)
            printed.extend(captured.read().decode("utf-8").splitlines())
        self.assertEqual(len(printed), count, printed)
        for part in parts:
            self.assertIn(part, printed[0])

    @contextlib.contextmanager
    def disk_full(self, at: Callable[[int, Path], bool]):
        """In the block, the whole-file write fails as on a full disk whenever `at` picks it, by its number from 1
        and its path; the others write. A read-only directory would fail every one, and none under root."""
        write_text, numbers = atomicfile.write_text, itertools.count(1)

        def full(path: Path, text: str) -> None:
            if at(next(numbers), path):
                raise OSError(errno.ENOSPC, os.strerror(errno.ENOSPC), str(path))
            write_text(path, text)

        with mock.patch.object(atomicfile, "write_text", full):
            yield

    def opened(self, **extra) -> testunits.TestUnits:
        found = testunits.open_units(self.env(**extra), self.root, contextlib.nullcontext())
        self.assertIsInstance(found, testunits.TestUnits)
        return found

    def begin(self, session: testunits.TestUnits) -> None:
        session.begin(TestUnitsBegin(FILES), STEP_ENV)

    def rebuild(self) -> int:
        self.rebuilds += 1
        return self.rebuild_status

    def open(self, session: testunits.TestUnits) -> int:
        """The open call, after a build of the programs file, its listing and its describe open."""
        built = self.read(FILES.programs).splitlines()
        self.write(FILES.tests, "{}")
        self.write(FILES.open_document, document(built))
        return session.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild)

    def narrowed(self, *binary_ids, tests=("t",), **extra) -> testunits.TestUnits:
        """A session whose begin left `binary_ids` out."""
        self.stand_in.leaves_out(dict.fromkeys(units(*binary_ids), tests))
        session = self.opened(**extra)
        with self.lines(0):
            self.begin(session)
        return session

    def config(self, text: str) -> str:
        """A nextest config holding `text`; its path."""
        path = self.root / "nextest.toml"
        path.write_text(text, encoding="utf-8")
        return str(path)

    def ran(self, session: testunits.TestUnits) -> testunits.TestUnits:
        """`session`, which has handed itself to the debug pass's run, step RUN, and not to the step before it."""
        config = self.config("[profile.default]\nretries = 0\n")
        before = Step(StepKind.SENTINEL, Phase.BOOKKEEPING, TestUnitsOpen(FILES), None, None)
        for index, step in ((self.RUN - 1, before), (self.RUN, run_step(config_file=config))):
            session.step_env(index, step, STEP_ENV)
        return session


class TestOpenUnits(InProcess):
    """(1) Whether this verify makes calls at all is $DF_VERIFY_UNITS's to say."""

    def assert_does_nothing(self, found) -> None:
        self.assertIsInstance(found, testunits.NoTestUnits)
        with self.lines(0):
            found.begin(TestUnitsBegin(FILES), STEP_ENV)
            self.assertEqual(found.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild), 0)
            self.assertIs(found.step_env(0, run_step(), STEP_ENV), STEP_ENV)
            found.close()
            self.assertEqual((found.counts_by_step(), found.left_out_tests()), ({}, {}))
        self.assertEqual((self.stand_in.calls(), self.rebuilds, self.pass_files()), ((), 0, self.named_files))

    def test_no_session_makes_no_call_and_prints_nothing(self):
        for value in (None, ""):
            with self.subTest(value=value), self.lines(0):
                env = {name: text for name, text in self.env().items() if name != CLIENT_VARIABLE}
                if value is not None:
                    env[CLIENT_VARIABLE] = value
                self.assert_does_nothing(testunits.open_units(env, self.root, contextlib.nullcontext()))

    def test_a_client_that_is_no_executable_file_is_named_once_and_makes_no_call(self):
        plain = self.root.parent / "plain"
        plain.write_text("", encoding="utf-8")
        for client in (self.root.parent / "nowhere", plain, self.root):
            with self.subTest(client=client.name):
                with self.lines(1, str(client)):
                    found = testunits.open_units(
                        self.env(**{CLIENT_VARIABLE: str(client)}), self.root, contextlib.nullcontext()
                    )
                self.assert_does_nothing(found)

    def test_a_client_path_that_is_no_utf_8_is_named_all_the_same(self):
        """The line quotes the variable (review:12929:fb113b5510b0)."""
        client = f"{self.root.parent}/{RAW}/client"
        with self.lines(1, printable(client)):
            found = testunits.open_units(self.env(**{CLIENT_VARIABLE: client}), self.root, contextlib.nullcontext())
        self.assert_does_nothing(found)

    def test_the_module_names_the_variables_the_session_sets(self):
        self.assertEqual(testunits.SESSION_ENV, SESSION_VARIABLES)


class TestBegin(InProcess):
    """(2) begin's answer narrows the pass's own programs and left-out files."""

    def test_the_call_as_the_contract_states_it(self):
        with self.lines(0):
            self.begin(self.opened())
        (call,) = self.stand_in.calls()
        self.assertEqual(
            call.argv,
            ("begin", "--programs", str(self.root / FILES.begin_document), "--policy", str(self.root / "verify-units.toml")),
        )
        self.assertEqual((call.cwd, call.sid), (str(self.root), os.getsid(0)), "the collector outlives this session")
        self.assertEqual(call.env["LD_LIBRARY_PATH"], "/ambient", "the client is no program of reify's")
        for name in SESSION_VARIABLES:
            self.assertEqual(call.env[name], self.stand_in.env[name])

    def test_nothing_left_out_changes_neither_file(self):
        with self.lines(0):
            self.begin(self.opened())
        self.assertEqual(self.pass_files(), self.named_files)

    def test_left_out_programs_move_from_the_builds_targets_to_the_left_out_file(self):
        self.stand_in.leaves_out(dict.fromkeys(units("alpha::bin/tool", "alpha::only"), ["t"]))
        with self.lines(0):
            self.begin(self.opened())
        self.assertEqual(
            self.pass_files(),
            ("alpha\nalpha::common\nbeta\nbeta::common\n", "alpha::bin/tool\nalpha::only\ngamma\n"),
        )

    def test_a_program_built_with_a_chosen_one_is_not_left_out(self):
        """`--test common` builds alpha's and beta's, and `--lib` both libraries."""
        self.stand_in.leaves_out(dict.fromkeys(units("alpha", "alpha::common", "alpha::only"), ["t"]))
        with self.lines(0):
            self.begin(self.opened())
        self.assertEqual(
            self.pass_files(), ("alpha\nalpha::bin/tool\nalpha::common\nbeta\nbeta::common\n", "alpha::only\ngamma\n")
        )
        chosen = tuple(map(Program.parse, ("alpha::bin/tool", "beta", "beta::common")))
        together = programs.built_together(chosen, tuple(map(Program.parse, NAMED)))
        self.assertEqual(programs.read_programs(self.root / FILES.programs), together)

    def test_every_program_left_out_empties_the_programs_file(self):
        self.stand_in.leaves_out(dict.fromkeys(units(*NAMED), ["t"]))
        with self.lines(0):
            self.begin(self.opened())
        self.assertEqual(self.pass_files(), ("", "".join(f"{name}\n" for name in sorted((*NAMED, *UNCOVERED)))))


class TestBeginFailsOpen(InProcess):
    """(3) Whatever is wrong with begin's answer, the whole pass is built, and one line says why."""

    def assert_builds_everything(self, *parts: str, **extra) -> None:
        with self.lines(1, "begin", "debug", *parts):
            self.begin(self.opened(**extra))
        self.assertEqual(self.pass_files(), self.named_files)

    def test_a_failed_or_late_call(self):
        cases = (
            ("exit 1", {"status": 1, "stderr": "no journal\n"}, ("1", "no journal")),
            ("a hang", {"hang": True}, (f"{SHORT} s",)),
            ("exit 1 naming no UTF-8 (review:12929:fb113b5510b0)",
             {"status": 1, "stderr": f"no journal at /x/{RAW}\n"}, (f"/x/{RAW_SHOWN}",)),
        )
        for label, canned, parts in cases:
            with self.subTest(label):
                self.stand_in.answers("begin", **canned)
                self.assert_builds_everything(*parts, **deadlines(canned))

    def test_an_answer_it_cannot_use(self):
        rest = units(*NAMED[1:])
        whole = build_answer(units(*NAMED))
        cases = (
            ("no JSON", "built everything\n", "JSON"),
            ("no object", "[]", "object"),
            ("another schema", {**whole, "schema": "df.verify-build/2"}, "df.verify-build/2"),
            ("an unknown key", {**whole, "extra": 1}, "extra"),
            ("a missing key", {key: value for key, value in whole.items() if key != "build"}, "build"),
            ("a build that is no list of names", {**whole, "build": "alpha@debug"}, "build"),
            ("a left out entry of another shape", {**whole, "left_out": [{"program": "alpha@debug"}]}, "left_out"),
            ("a program of no such pass", build_answer([*units(*NAMED), "delta@debug"]), "delta@debug"),
            ("a program in neither list", build_answer(rest), "alpha@debug"),
            ("a program in both", build_answer(units(*NAMED), {"alpha@debug": []}), "alpha@debug"),
        )
        for label, stdout, part in cases:
            with self.subTest(label):
                self.stand_in.answers("begin", stdout=stdout)
                self.assert_builds_everything(part)

    def test_files_it_cannot_write_leave_the_whole_pass_to_be_built(self):
        """review:12929:fb113b5510b0 — whichever of the two writes fails, the build's targets are the whole pass, so
        open has nothing to ask about."""
        self.stand_in.leaves_out({"alpha::only@debug": ["t"]})
        for number in (1, 2):
            with self.subTest(write=number):
                self.name_pass()
                session = self.opened()
                with self.disk_full(lambda n, _: n == number):
                    with self.lines(1, "begin", "debug", os.strerror(errno.ENOSPC), "every program is built"):
                        self.begin(session)
                self.assertEqual(self.read(FILES.programs), self.named_files[0])
                with self.lines(0):
                    self.assertEqual(self.open(session), 0)
                self.assertEqual((self.rebuilds, self.read(FILES.run_args)), (0, ""))

    def test_a_programs_file_it_cannot_read_is_one_line(self):
        """review:12929:fb113b5510b0"""
        (self.root / FILES.programs).unlink()
        (self.root / FILES.programs).mkdir()
        with self.lines(1, "begin", "debug", FILES.programs, "every program is built"):
            self.begin(self.opened())

    def test_no_begin_document_makes_no_call(self):
        """describe begin wrote none, and has said why."""
        (self.root / FILES.begin_document).unlink()
        with self.lines(0):
            self.begin(self.opened())
        self.assertEqual((self.stand_in.calls(), self.pass_files()), ((), self.named_files))


class TestOpenCall(InProcess):
    """(4)-(6) open says what stays left out, and whatever it does not vouch for is built after all."""

    BAD_OPENS = (
        ("exit 1", {"status": 1, "stderr": "gone\n"}, "gone"),
        ("a hang", {"hang": True}, f"{SHORT} s"),
        ("no JSON", {"stdout": "what"}, "JSON"),
        ("exit 1 naming no UTF-8 (review:12929:fb113b5510b0)",
         {"status": 1, "stderr": f"no journal at /x/{RAW}\n"}, f"/x/{RAW_SHOWN}"),
    )

    def test_the_call_as_the_contract_states_it(self):
        session = self.opened()
        with self.lines(0):
            self.begin(session)
            self.assertEqual(self.open(session), 0)
        call = self.stand_in.calls()[-1]
        self.assertEqual(
            call.argv,
            ("open", "--programs", str(self.root / FILES.open_document), "--policy", str(self.root / "verify-units.toml")),
        )
        self.assertEqual((call.cwd, call.sid), (str(self.root), os.getsid(0)))

    def test_nothing_left_out_runs_as_usual_whatever_open_answers(self):
        self.write(FILES.open_document, document(NAMED))
        for label, canned, part in (("an answer", None, None), *self.BAD_OPENS):
            with self.subTest(label):
                session = self.opened(**deadlines(canned or {}))
                with self.lines(0):
                    self.begin(session)
                if canned is not None:
                    self.stand_in.answers("open", **canned)
                with self.lines(0) if part is None else self.lines(1, "open", "debug", part):
                    self.assertEqual(self.open(session), 0)
                self.assertEqual((self.read(FILES.run_args), self.rebuilds), ("", 0))
                self.assertEqual(self.pass_files(), self.named_files)
                self.assertTrue((self.root / FILES.tests).exists() and (self.root / FILES.open_document).exists())

    def test_no_open_document_and_nothing_left_out_makes_no_call(self):
        session = self.opened()
        with self.lines(0):
            self.begin(session)
            self.assertEqual(session.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild), 0)
        self.assertEqual(([call.name for call in self.stand_in.calls()], self.rebuilds), (["begin"], 0))

    def test_an_empty_run_is_allowed_exactly_when_a_program_left_out_holds_a_test(self):
        for tests, words in ((("t",), "--no-tests=pass"), ((), "")):
            with self.subTest(tests=tests):
                session = self.narrowed("alpha::only", tests=tests)
                narrowed = self.pass_files()
                with self.lines(0):
                    self.assertEqual(self.open(session), 0)
                self.assertEqual((self.read(FILES.run_args).strip(), self.rebuilds), (words, 0))
                self.assertEqual(self.pass_files(), narrowed, "what open vouched for stays left out")
                self.name_pass()

    def assert_built_after_all(self, open_call, *parts: str) -> None:
        """The rebuild runs once, its status is the step's, and the pass is as its naming left it."""
        with self.lines(1, "open", "debug", *parts):
            self.assertEqual(open_call(), self.rebuild_status)
        self.assertEqual(self.rebuilds, 1)
        self.assertEqual(self.pass_files(), self.named_files)
        self.assertFalse((self.root / FILES.tests).exists(), "the listing of the narrowed build")
        self.assertFalse((self.root / FILES.open_document).exists())
        self.assertEqual(self.read(FILES.run_args), "")

    def test_a_failed_or_late_open_builds_what_was_left_out(self):
        for (label, canned, part), status in zip(self.BAD_OPENS, (0, 101, 0, 101), strict=True):
            with self.subTest(label, rebuild=status):
                self.rebuilds, self.rebuild_status = 0, status
                session = self.narrowed("alpha::only", **deadlines(canned))
                self.stand_in.answers("open", **canned)
                self.assert_built_after_all(lambda: self.open(session), part)

    def test_an_open_that_does_not_name_a_program_left_out_builds_it(self):
        session = self.narrowed("alpha::only", "alpha::bin/tool")
        built = units("alpha", "alpha::common", "beta", "beta::common")
        self.stand_in.answers("open", stdout=build_answer(built, {"alpha::only@debug": ["t"]}))
        self.assert_built_after_all(lambda: self.open(session), "alpha::bin/tool@debug")

    def test_a_run_args_file_it_cannot_write_builds_what_was_left_out(self):
        """review:12929:fb113b5510b0 — open vouched, but the run could not be told that it may be empty."""
        session = self.narrowed("alpha::only")
        with self.disk_full(lambda _, path: path.name == Path(FILES.run_args).name):
            self.assert_built_after_all(lambda: self.open(session), os.strerror(errno.ENOSPC))

    def assert_fails_the_step(self, open_call, *parts: str) -> None:
        """No rebuild over files that are not the whole pass's; the step's one line is a failing step's."""
        with self.lines(1, "open", "debug", *parts) as printed:
            self.assertEqual(open_call(), 1)
        self.assertTrue(printed[0].startswith("verify.sh: FAILED (exit 1): "), printed[0])
        self.assertEqual(self.rebuilds, 0)

    def test_files_it_cannot_put_back_fail_the_step(self):
        """review:12929:fb113b5510b0 — the run would go without tests nobody vouched for."""
        for number in (1, 2):
            with self.subTest(write=number):
                self.name_pass()
                session = self.narrowed("alpha::only")
                self.stand_in.answers("open", status=1, stderr="gone\n")
                with self.disk_full(lambda n, _: n == number):
                    self.assert_fails_the_step(lambda: self.open(session), "gone", os.strerror(errno.ENOSPC))

    def test_a_stale_listing_it_cannot_remove_fails_the_step(self):
        session = self.narrowed("alpha::only")
        (self.root / FILES.tests).mkdir()
        self.assert_fails_the_step(lambda: session.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild), FILES.tests)

    def test_no_open_document_builds_what_was_left_out(self):
        session = self.narrowed("alpha::only")
        self.write(FILES.tests, "{}")
        self.assert_built_after_all(lambda: session.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild))
        self.assertEqual([call.name for call in self.stand_in.calls()], ["begin"])


class TestStepEnv(InProcess):
    """(7) Of a pass's steps its run alone is handed the session, and what the runner needs beside it."""

    def test_a_run_step_and_no_other_of_its_pass_is_handed_the_session(self):
        config = self.config('[profile.default]\nslow-timeout = { period = "60s", terminate-after = 2 }\n')
        runner = recording_runner(config=NextestConfig(config, ConfigOrigin.OVERRIDE))
        session = self.opened()
        for index, step in enumerate(nextest.emit_steps(debug_spec(), runner)):
            with self.subTest(command=type(step.command).__name__), self.lines(0):
                given = session.step_env(index, step, STEP_ENV)
                if not isinstance(pass_body(step.command), NextestRun):
                    self.assertIs(given, STEP_ENV)
                    continue
                self.assertEqual(
                    given,
                    {
                        **STEP_ENV, **self.stand_in.env, "REIFY_TEST_UNITS_PASS": "debug",
                        "REIFY_TEST_UNITS_POLICY": str(self.root / "verify-units.toml"),
                        "REIFY_TEST_UNITS_LIMIT_SECS": "120",
                    },
                )

    def test_a_config_whose_limits_cannot_be_read_gives_no_limit_and_says_so_once(self):
        config = self.config('[profile.default]\nslow-timeout = { period = "a while", terminate-after = 2 }\n')
        run = run_step(config_file=config)
        session = self.opened()
        with self.lines(1, config, "a while"):
            for _ in range(2):
                self.assertNotIn("REIFY_TEST_UNITS_LIMIT_SECS", session.step_env(0, run, STEP_ENV))

    def test_a_config_without_a_limit_gives_none_and_says_nothing(self):
        run = run_step(config_file=self.config("[profile.default]\nretries = 0\n"))
        with self.lines(0):
            self.assertNotIn("REIFY_TEST_UNITS_LIMIT_SECS", self.opened().step_env(0, run, STEP_ENV))


class TestInfraStepEnv(InProcess):
    """(11) A step that starts infra scripts is handed the session, once a call of verify's own has opened it: the
    client's collector ends with the session of the process that made the first call, and a step is one of its own."""

    def handed(self, session: testunits.TestUnits, phase: Phase = Phase.INFRA_STATIC) -> Mapping[str, str]:
        """What `session` adds to the env of the infra step of `phase`; none when it gives the env back as it was."""
        given = session.step_env(0, infra_step(phase), STEP_ENV)
        if given is STEP_ENV:
            return {}
        self.assertEqual({name: given[name] for name in STEP_ENV}, STEP_ENV)
        return {name: value for name, value in given.items() if name not in STEP_ENV}

    def assert_hands_the_session(self, session: testunits.TestUnits) -> None:
        for phase in INFRA_PHASES:
            self.assertEqual(
                self.handed(session, phase),
                {**self.stand_in.env, "REIFY_TEST_UNITS_POLICY": str(self.root / "verify-units.toml")},
            )

    def call_names(self) -> list[str]:
        return [call.name for call in self.stand_in.calls()]

    def test_every_infra_step_is_handed_the_session_and_the_policy_after_one_opening_call(self):
        session = self.opened()
        with self.lines(0):
            self.assert_hands_the_session(session)
        self.assertEqual(set(testunits.INFRA_HAND_OVER), set(self.handed(session)))
        (call,) = self.stand_in.calls()
        opening = Path(call.value("--programs"))
        self.assertEqual(
            call.argv, ("begin", "--programs", str(opening), "--policy", str(self.root / "verify-units.toml"))
        )
        self.assertEqual(
            json.loads(opening.read_text(encoding="utf-8")),
            {"schema": "df.verify-programs/1", "class": "rust", "launch": {"files": [], "facts": {}}, "programs": []},
        )
        self.assertEqual((call.sid, call.env["LD_LIBRARY_PATH"]), (os.getsid(0), "/ambient"))
        self.assertEqual(self.pass_files(), self.named_files, "the opening call's files are no pass's")

    def test_no_other_step_opens_the_session(self):
        session = self.opened()
        for command in (TestUnitsOpen(FILES), Script("scripts/x.sh"), Guarded("-f", "a.sh", Script("a.sh"))):
            kind = StepKind.SENTINEL if isinstance(command, TestUnitsOpen) else StepKind.TOOL
            with self.subTest(command=command), self.lines(0):
                step = Step(kind, Phase.BOOKKEEPING, command, None, None)
                self.assertIs(session.step_env(0, step, STEP_ENV), STEP_ENV)
        self.assertEqual(self.stand_in.calls(), ())

    def test_a_passs_own_call_opens_the_session_too(self):
        for made, failing in (("begin", "open"), ("open", "begin")):
            with self.subTest(call=made):
                self.stand_in = StandIn(self.root.parent / f"units-{made}")
                self.stand_in.answers(failing, status=1)
                session = self.opened()
                with self.lines(1 if failing == "begin" else 0):
                    self.begin(session)
                if made == "open":
                    self.open(session)
                before = self.call_names()
                with self.lines(0):
                    self.assert_hands_the_session(session)
                self.assertEqual(self.call_names(), before)

    def test_a_passs_begin_that_made_no_call_opens_nothing(self):
        (self.root / FILES.begin_document).unlink()
        session = self.opened()
        self.begin(session)
        self.assert_hands_the_session(session)
        self.assertEqual(self.call_names(), ["begin"])

    def assert_runs_without_the_cache(self, session: testunits.TestUnits, calls: int, *parts: str) -> None:
        with self.lines(1, "infra", *parts):
            for phase in INFRA_PHASES:
                self.assertEqual(self.handed(session, phase), {})
        self.assertEqual(self.call_names(), ["begin"] * calls)

    def test_a_failed_opening_call_is_one_line_and_the_scripts_run_without_the_cache(self):
        for label, canned, part in (
            ("exit 1", {"status": 1, "stderr": "no journal\n"}, "exited 1 (no journal)"),
            ("a hang", {"hang": True}, f"took longer than {SHORT} s"),
            ("no answer", {"stdout": "{"}, "cannot be read"),
        ):
            with self.subTest(label):
                self.stand_in = StandIn(self.root.parent / f"units-{label}")
                self.stand_in.answers("begin", **canned)
                self.assert_runs_without_the_cache(self.opened(**deadlines(canned)), 1, part)

    def test_an_opening_document_it_cannot_write_makes_no_call(self):
        session = self.opened()
        with self.disk_full(lambda number, path: True):
            self.assert_runs_without_the_cache(session, 0, os.strerror(errno.ENOSPC))

    def test_a_later_begin_that_succeeds_opens_it_after_all(self):
        self.stand_in.answers("begin", status=1)
        session = self.opened()
        self.assert_runs_without_the_cache(session, 1)
        (self.stand_in.session / "begin.json").unlink()
        with self.lines(0):
            self.begin(session)
            self.assert_hands_the_session(session)


class TestSmallestTestLimit(unittest.TestCase):
    """(8) nextest.smallest_test_limit: the shortest time the configuration gives any test."""

    def test_reifys_own_configuration(self):
        decoded = tomllib.loads((REPO_ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8"))
        default = decoded["profile"]["default"]
        entries = [default["slow-timeout"], *(o["slow-timeout"] for o in default["overrides"] if "slow-timeout" in o)]
        self.assertGreater(len(entries), 1, "premise: an override has a limit of its own")
        self.assertTrue(all(entry["period"].endswith("s") for entry in entries), "premise: every period is in seconds")
        expected = min(int(entry["period"].removesuffix("s")) * entry["terminate-after"] for entry in entries)
        self.assertEqual(nextest.smallest_test_limit(decoded), expected)

    def limit(self, *slow_timeouts):
        first, *rest = slow_timeouts
        return nextest.smallest_test_limit(
            {"profile": {"default": {"slow-timeout": first, "overrides": [{"slow-timeout": each} for each in rest]}}}
        )

    def test_an_entry_that_never_ends_a_test_is_passed_over(self):
        ends = {"period": "2m", "terminate-after": 3}
        for never in ("30s", {"period": "30s"}):
            with self.subTest(never=never):
                self.assertEqual(self.limit(never, ends), 360)
                self.assertEqual(self.limit(ends, never), 360)
                self.assertIsNone(self.limit(never))

    def test_no_entry_gives_none(self):
        for decoded in ({}, {"profile": {}}, {"profile": {"default": {}}}, {"profile": {"default": {"overrides": [{}]}}}):
            with self.subTest(decoded=decoded):
                self.assertIsNone(nextest.smallest_test_limit(decoded))

    def test_the_periods_nextest_takes(self):
        for period, seconds in (("90s", 90), ("2m", 120), ("1h 30m", 5400), ("1m30s", 90), ("1500ms", 1.5)):
            with self.subTest(period=period):
                self.assertEqual(self.limit({"period": period, "terminate-after": 1}), seconds)

    def test_a_period_it_cannot_read_is_refused_by_name(self):
        for period in ("a while", "", "60", 60):
            with self.subTest(period=period), self.assertRaisesRegex(ValueError, "period"):
                self.limit({"period": period, "terminate-after": 1})


class TestClose(InProcess):
    """(9) close is made once, and its report is a file; nothing about it changes the run."""

    REPORT = "target/reify-verify/test-units.txt"

    def test_the_report_is_kept_and_one_line_names_it_and_the_sessions(self):
        self.stand_in.answers("close", stdout="alpha@debug$t: would_replay held\n")
        session = self.opened()
        with self.lines(1, self.REPORT, str(self.stand_in.session / "report.json")):
            session.close()
        (call,) = self.stand_in.calls()
        self.assertEqual((call.argv, call.cwd, call.sid), (("close",), str(self.root), os.getsid(0)))
        self.assertEqual(self.read(self.REPORT), "alpha@debug$t: would_replay held\n")

    def test_a_second_close_makes_no_second_call(self):
        session = self.opened()
        with self.lines(1):
            session.close()
            session.close()
        self.assertEqual(len(self.stand_in.calls("close")), 1)

    def test_a_close_that_fails_prints_one_line_and_raises_nothing(self):
        cases = (
            ("exit 1", {"status": 1, "stderr": "a fault\nanother\n", "stdout": "alpha@debug$t: run\n"}, "a fault"),
            ("a hang", {"hang": True}, f"{SHORT} s"),
            ("exit 1 naming no UTF-8 (review:12929:fb113b5510b0)",
             {"status": 1, "stderr": f"a fault at /x/{RAW}\n", "stdout": f"alpha@debug${RAW}: run\n"}, f"/x/{RAW_SHOWN}"),
        )
        for label, canned, part in cases:
            with self.subTest(label):
                self.stand_in.answers("close", **canned)
                with self.lines(1, "close", part):
                    self.opened(**deadlines(canned)).close()
        session = self.opened()
        self.stand_in.client.unlink()
        with self.lines(1, "close"):
            session.close()

    def test_a_report_that_is_no_utf_8_is_kept(self):
        """A report names the paths its tests read, and a path may hold any byte (review:12929:fb113b5510b0)."""
        self.stand_in.answers("close", stdout=f"alpha@debug$t: run not_held, no longer answers: tracked x/{RAW}\n")
        with self.lines(1, self.REPORT):
            self.opened().close()
        self.assertEqual(
            self.read(self.REPORT), f"alpha@debug$t: run not_held, no longer answers: tracked x/{RAW_SHOWN}\n"
        )

    def test_a_session_directory_that_is_no_utf_8_is_named_all_the_same(self):
        self.stand_in = StandIn(self.root.parent / f"units-{RAW}")
        with self.lines(1, self.REPORT, printable(str(self.stand_in.session / "report.json"))):
            self.opened().close()

    def test_a_report_it_cannot_write_prints_one_line(self):
        session = self.opened()
        (self.root / self.REPORT).mkdir()
        with self.lines(1, self.REPORT):
            session.close()


class TestSessionCounts(InProcess):
    """(10) A closed session's report says what ran, was replayed or would have been: on the closing lines, per step
    for the ledger, and per pass for the attestation (task 12930)."""

    # Two passes: 2 replays, 2 would-be replays and 5 others; with the one test of alpha::only left out, 3 replays.
    DECIDED = {
        "alpha@debug$a": "replay", "alpha@debug$b": "replay", "alpha@debug$c": "would_replay", "alpha@debug$d": "run",
        "beta@debug+gui$a": "would_replay", **{f"beta@debug+gui${test}": "run" for test in "bcde"},
    }
    LEFT = {"alpha::only@debug": ("t",)}
    OF_DEBUG = UnitCounts(UnitClass.RUST, replayed=3, would_replay=1, ran=1, programs_left_out=1, tests_left_out=1)

    INFRA_STEPS = dict(enumerate(INFRA_PHASES))
    SCRIPTS = {
        STATIC_CHECK: "would_replay", "tests/infra/test_leaf_a.sh": "replay", "tests/infra/test_leaf_b.sh": "run",
        "tests/infra/test_other.sh": "run",
    }

    def ran_infra(self, session: testunits.TestUnits) -> testunits.TestUnits:
        """`session`, which has been asked for the env of each of INFRA_STEPS too."""
        for index, phase in self.INFRA_STEPS.items():
            session.step_env(index, infra_step(phase), STEP_ENV)
        return session

    def left_out(self, *binary_ids, **extra) -> testunits.TestUnits:
        """A session that has run its debug pass without `binary_ids`, each holding the one test `t`."""
        session = self.narrowed(*binary_ids, **extra)
        with self.lines(0):
            self.assertEqual(self.open(session), 0)
        return self.ran(session)

    def closed(self, session: testunits.TestUnits) -> list[str]:
        """What closing `session` prints."""
        with tempfile.TemporaryFile() as captured:
            with stderr_to(captured.fileno()):
                session.close()
            captured.seek(0)
            return captured.read().decode("utf-8").splitlines()

    def assert_uncounted(self, session: testunits.TestUnits, *parts: str) -> None:
        """Every query answers that there are no counts, and why."""
        counts = session.counts_by_step()
        self.assertEqual(set(counts), {self.RUN})
        self.assertIsInstance(counts[self.RUN], Uncounted)
        for part in parts:
            self.assertIn(part, counts[self.RUN].reason)

    def test_one_line_per_class_follows_the_line_naming_the_outcomes(self):
        session = self.left_out("alpha::only")
        self.stand_in.reports(session_report(self.DECIDED, self.LEFT))
        outcomes, *rest = self.closed(session)
        self.assertIn(testunits.REPORT, outcomes)
        self.assertEqual(rest, [class_line("rust", 3, 2, 5, 1)])

    def test_each_class_of_the_report_has_its_line(self):
        document = session_report({"alpha@debug$a": "run"})
        document["units"] += session_report({"test_a.sh": "replay", "test_b.sh": "run"}, unit_class="infra")["units"]
        self.stand_in.reports(document)
        self.assertEqual(
            self.closed(self.opened())[1:], [class_line("rust", 0, 0, 1, 0), class_line("infra", 1, 0, 1, 0)]
        )

    def test_what_close_printed_need_not_be_kept_to_be_counted(self):
        (self.root / testunits.REPORT).mkdir()
        self.stand_in.reports(session_report(self.DECIDED))
        session = self.ran(self.opened())
        kept, *rest = self.closed(session)
        self.assertIn("cannot be kept", kept)
        self.assertEqual(rest, [class_line("rust", 2, 2, 5, 0)])
        self.assertIsInstance(session.counts_by_step()[self.RUN], UnitCounts)

    def test_the_run_step_has_its_own_passs_counts(self):
        session = self.left_out("alpha::only")
        self.stand_in.reports(session_report(self.DECIDED, self.LEFT))
        self.assert_uncounted(session, "not closed")
        self.closed(session)
        self.assertEqual(session.counts_by_step(), {self.RUN: self.OF_DEBUG})

    def test_each_infra_step_has_the_counts_of_the_scripts_it_starts(self):
        """Two steps that start one script both count it."""
        session = self.ran_infra(self.left_out("alpha::only"))
        document = session_report(self.DECIDED, self.LEFT)
        document["units"] += session_report(self.SCRIPTS, unit_class="infra")["units"]
        self.stand_in.reports(document)
        self.closed(session)
        static, leaves, pool = (
            UnitCounts(UnitClass.INFRA, **counts)
            for counts in ({"would_replay": 1}, {"replayed": 1, "ran": 1}, {"replayed": 1, "ran": 2})
        )
        self.assertEqual(session.counts_by_step(), {0: static, 1: leaves, 2: pool, self.RUN: self.OF_DEBUG})
        self.assertEqual(session.left_out_tests(), {PassName.DEBUG: 1})

    def test_an_infra_step_is_uncounted_until_a_close_has_ended_well(self):
        self.stand_in.answers("close", status=1, stderr="a fault\n")
        session = self.ran_infra(self.opened())
        for reason in ("not closed", "close exited 1"):
            counts = session.counts_by_step()
            self.assertEqual(set(counts), set(self.INFRA_STEPS))
            for uncounted in counts.values():
                self.assertIsInstance(uncounted, Uncounted)
                self.assertIn(reason, uncounted.reason)
            self.closed(session)

    def test_an_infra_step_that_was_not_handed_the_session_has_no_counts(self):
        self.stand_in.answers("begin", status=1)
        with self.lines(1):
            session = self.ran_infra(self.opened())
        self.closed(session)
        self.assertEqual(session.counts_by_step(), {})

    def test_a_second_close_says_nothing_more_and_keeps_the_answers(self):
        session = self.left_out("alpha::only")
        self.stand_in.reports(session_report(self.DECIDED, self.LEFT))
        self.closed(session)
        self.stand_in.reports(None)
        self.assertEqual(self.closed(session), [])
        self.assertEqual(session.counts_by_step(), {self.RUN: self.OF_DEBUG})
        self.assertEqual(session.left_out_tests(), {PassName.DEBUG: 1})

    def test_a_close_that_fails_counts_nothing_and_says_only_so(self):
        for label, canned, part in (
            ("exit 1", {"status": 1, "stderr": "a fault\n"}, "close exited 1 (a fault)"),
            ("a hang", {"hang": True}, f"close took longer than {SHORT} s"),
        ):
            with self.subTest(label):
                self.stand_in.answers("close", **canned)
                session = self.ran(self.opened(**deadlines(canned)))
                (line,) = self.closed(session)
                self.assertIn(part, line)
                self.assert_uncounted(session, part)

    def test_a_report_it_cannot_count_is_one_line(self):
        report = str(self.stand_in.session / "report.json")
        for label, document, part in (
            ("missing", None, os.strerror(errno.ENOENT)),
            ("incomplete", session_report(self.DECIDED, complete=False), "complete"),
            ("no JSON", "{", "JSON"),
        ):
            with self.subTest(label):
                (self.stand_in.session / "report.json").unlink(missing_ok=True)
                self.stand_in.reports(document)
                session = self.ran(self.opened())
                outcomes, line = self.closed(session)
                self.assertIn(testunits.REPORT, outcomes)
                self.assertTrue(line.startswith(testunits.SAYS), line)
                for said in (report, part):
                    self.assertIn(said, line)
                self.assert_uncounted(session, report, part)
                self.assertEqual(session.left_out_tests(), {}, "every program was built")

    def test_a_pass_that_went_without_programs_says_how_many_tests_they_hold(self):
        session = self.narrowed("alpha::only", tests=("t", "u"))
        with self.lines(0):
            self.assertEqual(self.open(session), 0)
        self.assertIsInstance(session.left_out_tests()[PassName.DEBUG], Uncounted)
        self.closed(session)
        self.assertEqual(session.left_out_tests(), {PassName.DEBUG: 2})

    def test_a_failed_close_leaves_the_tests_left_out_uncounted(self):
        self.stand_in.answers("close", status=1, stderr="a fault\n")
        session = self.left_out("alpha::only")
        self.closed(session)
        self.assertEqual(session.left_out_tests(), {PassName.DEBUG: session.counts_by_step()[self.RUN]})
        self.assert_uncounted(session, "close exited 1")

    def test_a_pass_built_after_all_went_without_nothing(self):
        session = self.narrowed("alpha::only")
        self.stand_in.answers("open", status=1, stderr="gone\n")
        with self.lines(1, "open"):
            self.open(session)
        self.ran(session)
        self.closed(session)
        self.assertEqual((self.rebuilds, session.left_out_tests()), (1, {}))
        self.assertEqual(session.counts_by_step(), {self.RUN: UnitCounts(UnitClass.RUST)})

    def test_a_library_built_with_another_is_not_left_out(self):
        """`--lib` builds beta's and with it alpha's, which begin left out (TestBegin)."""
        session = self.left_out("alpha", "alpha::only")
        self.closed(session)
        self.assertEqual(session.left_out_tests(), {PassName.DEBUG: 1})

    def test_a_report_that_disagrees_with_open_about_what_was_left_out_is_not_counted(self):
        for label, left_out, named in (
            ("a program missing", {}, "alpha::only@debug"),
            ("a program too many", {**self.LEFT, "beta@debug": ("t",)}, "beta@debug"),
            ("other tests", {"alpha::only@debug": ("u",)}, "alpha::only@debug"),
        ):
            with self.subTest(label):
                self.name_pass()
                session = self.left_out("alpha::only")
                self.stand_in.reports(session_report(self.DECIDED, left_out))
                _, line = self.closed(session)
                self.assertIn(named, line)
                self.assert_uncounted(session, named)
                self.assertIsInstance(session.left_out_tests()[PassName.DEBUG], Uncounted)


class TestCleanUp(InProcess):
    """(11) The run's records and its temporary files do not depend on how its close call goes."""

    FINISHES = ("verdict", "detect", "journal", "tally", "config")

    def ended(self) -> tuple[execute.RunState, dict[str, int]]:
        """A run's state in an open session, its records and temporary files stood in for; and, by FINISHES name,
        how many close calls the client had got when the cleanup finished each."""
        closes_before: dict[str, int] = {}

        def finishes(name: str) -> Callable[..., None]:
            return lambda *_: closes_before.update({name: len(self.stand_in.calls("close"))})

        state = execute.RunState()
        state.units = self.ran(self.opened())
        state.verdict = mock.Mock(spec=BackgroundVerdict, **{"record.side_effect": finishes("verdict")})
        state.detect = mock.Mock(spec=Recorder, **{"record.side_effect": finishes("detect")})
        state.journal = mock.Mock(spec=Journal, **{"finalize.side_effect": finishes("journal")})
        state.tally = mock.Mock(spec=TestTally, **{"close.side_effect": finishes("tally")})
        state.config = mock.Mock(spec=NextestConfig, **{"discard.side_effect": finishes("config")})
        return state, closes_before

    def test_a_run_that_ended_by_itself_closes_before_its_records(self):
        """What the session replayed is known only once close has ended, and the record says it (task 12930)."""
        self.stand_in.reports(session_report({"alpha@debug$a": "would_replay", "alpha@debug$b": "run"}))
        state, closes_before = self.ended()
        with self.lines(2, "test-units.txt"):
            state.clean_up(100, "")
        self.assertEqual(closes_before, dict.fromkeys(self.FINISHES, 1))
        counted = {self.RUN: UnitCounts(UnitClass.RUST, would_replay=1, ran=1)}
        self.assertEqual(state.journal.mock_calls, [mock.call.units_counted(counted), mock.call.finalize(100, "")])

    def test_a_signalled_run_closes_after_its_records(self):
        """close may take minutes, and whoever sent the signal may send KILL seconds later."""
        state, closes_before = self.ended()
        with self.lines(1, "test-units.txt"):
            state.clean_up(143, "TERM")
        self.assertEqual(closes_before, dict.fromkeys(self.FINISHES, 0))
        uncounted = {self.RUN: Uncounted("the session was not closed when the run was recorded")}
        self.assertEqual(state.journal.mock_calls, [mock.call.units_counted(uncounted), mock.call.finalize(143, "TERM")])
        self.assertEqual(len(self.stand_in.calls("close")), 1)

    def test_nothing_the_close_raises_skips_a_record_or_leaves_a_file(self):
        """Its line on fd 2 raises once nobody reads that any more: the dispatcher died, or ssh dropped."""
        for status, signal_name in ((1, ""), (143, "TERM")):
            with self.subTest(status=status):
                self.stand_in = StandIn(self.root.parent / f"units-{status}")
                state, closes_before = self.ended()
                reader, writer = os.pipe()
                os.close(reader)
                self.addCleanup(os.close, writer)
                with contextlib.suppress(BrokenPipeError), stderr_to(writer):
                    state.clean_up(status, signal_name)
                self.assertEqual(set(closes_before), set(self.FINISHES))
                self.assertEqual(len(self.stand_in.calls("close")), 1)

    def test_a_record_that_raises_does_not_skip_a_signalled_runs_close(self):
        state, _ = self.ended()
        state.journal.finalize.side_effect = OSError(errno.ENOSPC, "full")
        with self.lines(1, "test-units.txt"), self.assertRaisesRegex(OSError, "full"):
            state.clean_up(143, "TERM")
        self.assertEqual(len(self.stand_in.calls("close")), 1)


# What a naming, describe or build stub execs in a whole run: it writes the pass files the real script writes, over
# the programs of NAMED in every pass. A build appends `built <pass> <programs>` to the stub log and exits with the
# status STUB_BUILD_STATUSES lists for this pass's nth build (0 beyond its end).
PASS_STEPS = f"""\
import json, os, sys
NAMED, UNCOVERED = {NAMED!r}, {UNCOVERED!r}
argv = sys.argv[1:]

def value(option):
    return argv[argv.index(option) + 1]

def lines(path):
    with open(path, encoding="utf-8") as handle:
        return handle.read().splitlines()

def write(path, text):
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)

def document(ids, pass_name):
    entries = [{{"program": f"{{i}}@{{pass_name}}", "selection": "s", "facts": {{"packages": "p"}}}} for i in ids]
    return json.dumps({{"schema": "df.verify-programs/1", "class": "rust",
                       "launch": {{"files": [], "facts": {{}}}}, "programs": entries}})

if argv[0] == "begin":
    write(value("--document"), document(lines(value("--programs")), value("--pass")))
elif argv[0] == "open":
    directory = os.path.dirname(value("--document"))
    write(value("--tests"), "{{}}")
    write(value("--document"), document(lines(os.path.join(directory, "programs.txt")), os.path.basename(directory)))
elif "--left-out" in argv:
    write(value("--programs"), "".join(f"{{i}}\\n" for i in NAMED))
    write(value("--left-out"), "".join(f"{{i}}\\n" for i in UNCOVERED))
else:
    pass_name = os.path.basename(os.path.dirname(value("--programs")))
    earlier = sum(line.startswith(f"built {{pass_name}} ") for line in lines(os.environ["STUB_LOG"]))
    with open(os.environ["STUB_LOG"], "a", encoding="utf-8") as handle:
        handle.write(f"built {{pass_name}} {{','.join(lines(value('--programs')))}}\\n")
    statuses = os.environ.get("STUB_BUILD_STATUSES", "").split()
    sys.exit(int(statuses[earlier]) if earlier < len(statuses) else 0)
"""
WATCHED = (*SESSION_VARIABLES, *HAND_OVER)
MERGE_TEST = ("test", "--scope", "all")
MERGE_EVERYTHING = ("all", "--scope", "all", "--profile", "both", "--include-infra")
DEBUG_TEST = ("test", "--scope", "all", "--profile", "debug")
MERGE, TASK, OFFLINE = ({"DF_VERIFY_ROLE": role} for role in ("merge", "task", "offline"))
CONFIRM = ("test", "--profile", "debug", "--confirm-failed")
MERGE_PASSES = ("debug", "release", "debug+gui")
# The static checks of a merge gate, in the order it runs them: `test`'s, then those a lint runs alone.
TEST_CHECKS = ("tests/sync_comments_test.sh",)
LINT_CHECKS = (
    "scripts/test_pm_standardization.sh", "scripts/check_event_inventory.sh", "scripts/check-nan-safe-ordering.sh",
    "scripts/check-compute-trampoline-registration.sh",
)
UNITS_LINE = "units "
# The steps of a pass as the stub log shows them, in the order they run: what each line opens with.
PASS_LINES = (
    ("naming", f"{NAMING_SCRIPT} "),
    ("describe begin", f"{DESCRIBE_SCRIPT} begin "),
    ("begin", f"{UNITS_LINE}begin "),
    ("build", NEXTEST_BUILD_CALL),
    ("listing", NEXTEST_LIST_CALL),
    ("describe open", f"{DESCRIBE_SCRIPT} open "),
    ("open", f"{UNITS_LINE}open "),
    ("run", NEXTEST_CALL),
)


def session(can=None, *setups, watched: bool = True):
    """A scenario setup: the pass-writing stubs, then, when `watched`, a stand-in session as this verify's own.

    `can` is called with the stand-in before the run. The client verify starts is a wrapper that also logs its call
    to the stub log, so the calls and the steps stand in one order.
    """

    def setup(inputs: Path) -> dict[str, str]:
        steps = inputs / "pass-steps"
        steps.write_text(f"#!{sys.executable} -IB\n{PASS_STEPS}", encoding="utf-8")
        steps.chmod(0o755)
        overrides = {tool_knob(script, "EXEC"): str(steps) for script in (NAMING_SCRIPT, DESCRIBE_SCRIPT, BUILD_SCRIPT)}
        overrides |= {"STUB_ENV_NAMES": " ".join(WATCHED), **deadlines({})}
        overrides |= nextest_reports(ALL_PASS_JUNIT, 0)(inputs)
        overrides["REIFY_VERIFY_ATTEMPT_SIDECAR"] = str(inputs / "attempt.json")
        if watched:
            stand_in = StandIn(inputs / "units")
            if can is not None:
                can(stand_in)
            client = inputs / "logged-client"
            client.write_text(
                f'#!/bin/sh\nprintf "{UNITS_LINE}%s\\n" "$*" >> "$STUB_LOG"\n'
                f'exec {shlex.quote(str(stand_in.client))} "$@"\n',
                encoding="utf-8",
            )
            client.chmod(0o755)
            overrides |= {**stand_in.env, CLIENT_VARIABLE: str(client)}
        return overrides | (combined(*setups)(inputs) if setups else {})

    return setup


ATTESTATION = "test-counts.json"


def attesting(inputs: Path) -> dict[str, str]:
    """A setup of a run that attests its test counts, at ATTESTATION. Each of its vitest steps, the gui project's and
    the sidecar's, counts no test, so what a one-pass run attests is its Rust pass's."""
    vitest = inputs / "vitest-of-no-test"
    counted = """printf '%s\\n' '{"v":1,"modules":[]}'"""
    write_stub(vitest, f'[ -z "${{REIFY_VITEST_TEST_COUNTS:-}}" ] || {counted} >> "$REIFY_VITEST_TEST_COUNTS"\n')
    runners = (tool_knob(NODE_RUNNER, "EXEC"), program_knob("npm", "EXEC"))
    return {attestation.TEST_COUNTS_ENV: str(inputs / ATTESTATION), **dict.fromkeys(runners, str(vitest))}


def attested_under(inputs: Path) -> dict | None:
    """The attestation a run set up in `inputs` left; None when it left none."""
    path = inputs / ATTESTATION
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else None


def record_under(root: Path) -> dict | None:
    """The one record a run under the scratch root `root` left in its ledger; None when it kept none."""
    path = root / LEDGER_DIR / "verify-runs.jsonl"
    if not path.exists():
        return None
    (record,) = map(json.loads, path.read_text(encoding="utf-8").splitlines())
    return record


def recorded_units(record: dict) -> dict[str, dict]:
    """What a run's record says of its test units, by the phase of each step that says so; of the steps of one phase,
    the last's."""
    return {step["phase"]: step["test_units"] for step in record["steps"] if "test_units" in step}


def static_units(record: dict) -> list[dict | None]:
    """What a run's record says of each static check's script, in the order they ran."""
    return [step.get("test_units") for step in record["steps"] if step["phase"] == "infra_static"]


def unit_block(replayed: int = 0, would_replay: int = 0, ran: int = 0, unit_class: str = "rust") -> dict:
    """The block of a step that started tests of `unit_class` and left no program out."""
    return {
        "class": unit_class, "replayed": replayed, "would_replay": would_replay, "ran": ran, "programs_left_out": 0,
        "tests_left_out": 0,
    }


def calls_under(inputs: Path) -> tuple[Call, ...]:
    """The calls the stand-in of a scenario set up in `inputs` got."""
    stand_in = object.__new__(StandIn)
    stand_in.session = inputs / "units" / "session"
    return stand_in.calls()


def pass_of(line: str) -> str:
    """The pass whose target/reify-verify/<pass>/ files `line` names."""
    return line.split("target/reify-verify/", 1)[1].split("/", 1)[0]


@dataclass(frozen=True)
class Seen:
    """A whole run: its outcome, the stub log, the client's calls, each stub call's watched variables, and the
    attestation and the ledger record it left."""

    outcome: Outcome
    log: tuple[str, ...]
    calls: tuple[Call, ...]
    env: tuple[tuple[str, Mapping[str, str]], ...]
    attested: dict | None
    record: dict | None

    @classmethod
    def read(cls, outcome: Outcome, root: Path, inputs: Path) -> "Seen":
        def lines(name):
            path = root / name
            return tuple(path.read_text(encoding="utf-8").splitlines()) if path.exists() else ()

        rows = lines("stub-env.log")
        groups = [rows[at : at + len(WATCHED)] for at in range(0, len(rows), len(WATCHED))]
        env = []
        for group in groups:
            label = group[0].split(" ", 1)[0]
            pairs = dict(row.split(" ", 1)[1].split("=", 1) for row in group if not row.endswith(" unset"))
            env.append((label, pairs))
        left = attested_under(inputs), record_under(root)
        return cls(outcome, lines("stub.log"), calls_under(inputs), tuple(env), *left)

    @property
    def call_names(self) -> list[str]:
        return [call.name for call in self.calls]

    def of_pass(self, name: str) -> list[str]:
        """The PASS_LINES names of `name`'s lines, in log order."""
        return [
            kind for line in self.log for kind, opening in PASS_LINES if line.startswith(opening) and pass_of(line) == name
        ]

    def built(self, name: str) -> list[str]:
        """The programs each build of pass `name` was given, comma-joined."""
        return [line.removeprefix(f"built {name} ") for line in self.log if line.startswith(f"built {name} ")]


def tearDownModule():
    discard_clone()
    discard_farm()


class TestStubEnvironmentRecord(unittest.TestCase):
    """The node lane runs beside the main steps, so two stubs record at once; Seen.read takes each record whole."""

    def test_another_stubs_row_never_lands_inside_a_record(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            record = root / "env"
            printenv = f'printf "other row\\n" >> {shlex.quote(str(record))}\nexec {shutil.which("printenv")} "$@"\n'
            write_stub(root / "printenv", printenv)
            subprocess.run(
                [the_farm().bin / "cargo", "build"], check=True,
                env={
                    "PATH": f"{root}:/usr/bin:/bin", "ONE": "1",
                    "STUB_ENV_FILE": str(record), "STUB_ENV_NAMES": "ONE TWO",
                },
            )
            rows = record.read_text(encoding="utf-8").splitlines()
        self.assertEqual(rows, ["other row", "other row", "cargo ONE=1", "cargo TWO unset"])


class WholeRuns(unittest.TestCase):
    """verify.py run to its end in the shared clone, one run at a time."""

    OVERLAY = (
        stubbed("the merge gate", *MERGE_EVERYTHING, **MERGE),
        stubbed("a task's debug pass", *DEBUG_TEST, **TASK),
        stubbed("the offline debug pass", *DEBUG_TEST, **OFFLINE),
        stubbed("the merge lint", "lint", "--scope", "all", **MERGE),
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay(cls.OVERLAY)

    @staticmethod
    def ran(scenario: Scenario) -> Seen:
        seen = []
        run_py(scenario, keep=lambda side: seen.append(Seen.read(side.outcome, side.root, side.inputs)))
        return seen[0]

    @staticmethod
    def units_lines(seen: Seen) -> list[str]:
        return [line for line in seen.outcome.stderr.splitlines() if "test-unit cache" in line]

    def assert_attests(self, seen: Seen, tests: int) -> None:
        self.assertEqual(seen.outcome.returncode, 0, seen.outcome.stderr)
        self.assertEqual(
            seen.attested, {"schema": attestation.SCHEMA, "selected": tests, "reported": tests}, seen.outcome.stderr
        )


class TestWholeRuns(WholeRuns):
    """(1)-(3) The calls of a merge gate, which of its steps see the session, and what its record says of it."""

    DECIDED = {
        "alpha@debug$a": "would_replay", "alpha@debug$b": "run",
        "alpha@release$a": "would_replay", "alpha@release$b": "would_replay", "alpha@release$c": "replay",
        "alpha@debug+gui$a": "run", "alpha@debug+gui$b": "run",
    }
    SCRIPTS = {
        TEST_CHECKS[0]: "replay", **dict.fromkeys(LINT_CHECKS, "run"),
        "tests/infra/test_a.sh": "replay", "tests/infra/test_b.sh": "would_replay", "tests/infra/test_c.sh": "would_replay",
    }

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        report = session_report(cls.DECIDED)
        report["units"] += session_report(cls.SCRIPTS, unit_class="infra")["units"]
        cls.unset = cls.ran(stubbed("no session", *MERGE_EVERYTHING, **MERGE, setup=session(watched=False)))
        cls.set = cls.ran(stubbed(
            "a session", *MERGE_EVERYTHING, **MERGE,
            setup=session(lambda stand_in: stand_in.reports(report)),
        ))

    def test_without_a_session_no_step_sees_a_new_variable(self):
        self.assertEqual(self.unset.outcome.returncode, 0, self.unset.outcome.stderr)
        self.assertEqual((self.unset.calls, self.units_lines(self.unset)), ((), []))
        self.assertTrue(self.unset.env, "premise: the stubs recorded their environments")
        self.assertEqual([entry for entry in self.unset.env if entry[1]], [])
        runs = [line for line in self.unset.log if line.startswith(NEXTEST_CALL)]
        self.assertEqual([pass_of(line) for line in runs], list(MERGE_PASSES))
        for line in runs:
            self.assertRegex(line, r" --config-file \S+$", "the empty run-args file adds no word")

    def test_each_pass_asks_before_its_build_and_tells_before_its_run(self):
        self.assertEqual(self.set.outcome.returncode, 0, self.set.outcome.stderr)
        for name in MERGE_PASSES:
            with self.subTest(pass_name=name):
                self.assertEqual(self.set.of_pass(name), [kind for kind, _ in PASS_LINES])
        passes = self.set.calls[1 + len(TEST_CHECKS + LINT_CHECKS):-1]
        self.assertEqual([call.name for call in passes], ["begin", "open"] * len(MERGE_PASSES))
        self.assertEqual(
            [pass_of(call.value("--programs")) for call in passes], [name for name in MERGE_PASSES for _ in range(2)]
        )
        self.assertEqual(self.set.log[-1], f"{UNITS_LINE}close", "close comes after every step")
        self.assertEqual(self.set.call_names.count("close"), 1)

    def test_verify_opens_the_session_before_the_static_checks_run_through_it(self):
        opening, *checks = self.set.calls[:1 + len(TEST_CHECKS + LINT_CHECKS)]
        self.assertEqual(opening.name, "begin")
        self.assertEqual([call.name for call in checks], ["run"] * len(checks))
        self.assertEqual([call.value("--unit") for call in checks], [*TEST_CHECKS, *LINT_CHECKS])
        self.assertEqual({(call.value("--class"), call.value("--attempt")) for call in checks}, {("infra", "1")})
        self.assertEqual(
            [call.argv[call.argv.index("--") + 1:] for call in checks],
            [("bash", path) for path in (*TEST_CHECKS, *LINT_CHECKS)],
        )
        self.assertEqual(self.set.call_names.count("run"), len(checks), "run_all.sh is a stub, and no cargo runs")

    def test_every_call_but_a_scripts_run_is_made_in_verifys_own_session(self):
        for call in self.set.calls:
            with self.subTest(call=call.name):
                (self.assertNotEqual if call.name == "run" else self.assertEqual)(call.sid, os.getsid(0))

    def test_only_the_runs_and_the_infra_steps_see_the_session_and_the_hand_over(self):
        cargo_lines = [line for line in self.set.log if line.startswith("cargo ")]
        cargo_env = [pairs for label, pairs in self.set.env if label == "cargo"]
        self.assertEqual(len(cargo_lines), len(cargo_env), "premise: one environment per cargo call")
        policy = str(the_clone().root.resolve() / "verify-units.toml")
        for line, pairs in zip(cargo_lines, cargo_env):
            with self.subTest(line=line[:60]):
                if not line.startswith(NEXTEST_CALL):
                    self.assertEqual(pairs, {})
                    continue
                self.assertEqual(set(pairs), set(WATCHED))
                self.assertEqual((pairs[HAND_OVER[0]], pairs[HAND_OVER[2]]), (pass_of(line), policy))
        others = [(label, pairs) for label, pairs in self.set.env if label != "cargo"]
        self.assertEqual(
            [(label, pairs.get(HAND_OVER[0])) for label, pairs in others if pairs],
            [(RUN_ALL.path, None), (GUI_CRATE_GUARD.setup.path, "debug+gui")],
            "a guarded run step starts its crate's setup script too; no other step sees the session, and the static "
            "checks were kept from it by what started them",
        )
        pool = dict(others)[RUN_ALL.path]
        self.assertEqual((set(pool), pool[HAND_OVER[2]]), ({*SESSION_VARIABLES, HAND_OVER[2]}, policy))
        seen = {label for label, _ in others}
        for script in (NAMING_SCRIPT, DESCRIBE_SCRIPT, BUILD_SCRIPT, "npm", *TEST_CHECKS, *LINT_CHECKS):
            self.assertIn(script, seen, "premise: a step of each family recorded its environment")

    def test_the_report_is_named_once_and_its_classes_counted(self):
        outcomes, *counted = self.units_lines(self.set)
        self.assertIn("target/reify-verify/test-units.txt", outcomes)
        self.assertEqual(counted, [class_line("rust", 1, 3, 3, 0), class_line("infra", 2, 2, 4, 0)])

    def test_each_step_that_runs_tests_records_what_became_of_them(self):
        ran, replayed = unit_block(ran=1, unit_class="infra"), unit_block(replayed=1, unit_class="infra")
        self.assertEqual(static_units(self.set.record), [replayed, *[ran] * len(LINT_CHECKS)])
        self.assertEqual(
            recorded_units(self.set.record),
            {
                "infra_static": ran,
                "infra_pool": unit_block(replayed=1, would_replay=2, unit_class="infra"),
                "debug_nextest": unit_block(would_replay=1, ran=1),
                "release_nextest": unit_block(replayed=1, would_replay=2),
                "gui_feature_nextest": unit_block(ran=2),
            },
        )

    def test_without_a_session_no_step_records_any(self):
        self.assertIsNotNone(self.unset.record, "premise: the run kept its record")
        self.assertEqual(recorded_units(self.unset.record), {})


class TestEveryWayOut(WholeRuns):
    """(4), (5) close is made exactly once whichever way the run ends, and nothing follows a signal but it."""

    def test_a_run_without_a_rust_pass_makes_close_alone(self):
        seen = self.ran(stubbed("lint", "lint", "--scope", "all", **MERGE, setup=session()))
        self.assertEqual((seen.outcome.returncode, seen.call_names), (0, ["close"]), seen.outcome.stderr)
        self.assertIsNotNone(seen.record, "premise: the run kept its record")
        self.assertEqual(recorded_units(seen.record), {}, "no step was handed the session")

    def test_a_run_of_infra_checks_alone_opens_runs_and_closes(self):
        seen = self.ran(stubbed(
            "lint with its checks", "lint", "--scope", "all", "--include-infra", **MERGE, setup=session()
        ))
        self.assertEqual(seen.outcome.returncode, 0, seen.outcome.stderr)
        self.assertEqual(seen.call_names, ["begin", *["run"] * len(LINT_CHECKS), "close"])
        self.assertEqual([call.value("--unit") for call in seen.calls if call.name == "run"], [*LINT_CHECKS])
        self.assertEqual(static_units(seen.record), [unit_block(ran=1, unit_class="infra")] * len(LINT_CHECKS))

    def test_a_failed_run(self):
        for label, role in (("one that stops there", TASK), ("one that defers it", OFFLINE)):
            with self.subTest(label):
                setup = session(
                    lambda stand_in: stand_in.reports(session_report({"alpha@debug$a": "run"})),
                    nextest_reports(ALL_PASS_JUNIT, 100),
                )
                seen = self.ran(stubbed(label, *DEBUG_TEST, **role, setup=setup))
                self.assertEqual(seen.outcome.returncode, 100, seen.outcome.stderr)
                self.assertEqual(seen.call_names, ["begin", "open", "close"])
                self.assertEqual(recorded_units(seen.record), {"debug_nextest": unit_block(ran=1)})

    def test_a_refused_and_an_empty_plan(self):
        threads = {"REIFY_NEXTEST_TEST_THREADS": "2"}
        cases = (
            ("refused", stubbed("refused", *DEBUG_TEST, "--test-threads=3", **TASK, **threads, setup=session()), False),
            ("empty", stubbed("empty", "test", "--scope", "staged", **TASK, setup=session()), True),
        )
        for label, scenario, green in cases:
            with self.subTest(label):
                seen = self.ran(scenario)
                self.assertEqual((seen.outcome.returncode == 0, seen.call_names), (green, ["close"]), seen.outcome.stderr)

    def launched(self, scenario: Scenario):
        scratch = tempfile.TemporaryDirectory(prefix="verify-test-units-signal-")
        self.addCleanup(scratch.cleanup)
        started = launch(scenario, Path(scratch.name))
        self.addCleanup(started.close)
        return started

    def assert_recorded_unclosed(self, started) -> None:
        """Its record says TERM ended the run, and that its debug pass's tests were not counted."""
        record = record_under(started.root)
        self.assertEqual(record["signal"], "TERM")
        uncounted = {"available": False, "reason": "the session was not closed when the run was recorded"}
        self.assertEqual(recorded_units(record), {"debug_nextest": uncounted})

    def terminated(self, started) -> tuple[int, list[str]]:
        started.proc.send_signal(signal.SIGTERM)
        outcome = started.finish()
        return outcome.returncode, [call.name for call in calls_under(started.inputs)]

    def fifo(self) -> tuple[Path, int]:
        """A FIFO for a stub's or the stand-in's handshake, and its read end."""
        fifo = Path(tempfile.mkdtemp(prefix="verify-test-units-fifo-")) / "handshake.fifo"
        self.addCleanup(fifo.parent.rmdir)
        self.addCleanup(fifo.unlink)
        reader = open_fifo(fifo)
        self.addCleanup(os.close, reader)
        return fifo, reader

    def test_term_in_the_run_step(self):
        fifo, reader = self.fifo()
        started = self.launched(stubbed(
            "TERM in the run step", *DEBUG_TEST, **TASK, REIFY_REAPER_GRACE_SECS="1",
            setup=session(None, lambda _: {cargo_knob("nextest", "EXEC"): "", cargo_knob("nextest", "FIFO"): str(fifo)}),
        ))
        await_handshake(reader, started, "the run step's handshake")
        self.assertEqual(self.terminated(started), (143, ["begin", "open", "close"]))
        self.assert_recorded_unclosed(started)

    def test_term_during_begin(self):
        fifo, reader = self.fifo()
        started = self.launched(stubbed(
            "TERM during begin", *DEBUG_TEST, **TASK, REIFY_REAPER_GRACE_SECS="1",
            setup=session(lambda stand_in: stand_in.answers("begin", hang=True, fifo=fifo)),
        ))
        await_handshake(reader, started, "the begin call's handshake")
        self.assertEqual(self.terminated(started), (143, ["begin", "close"]))

    def test_term_during_close(self):
        """The close of a green run may take minutes, and its records do not wait for it (task 12930)."""
        fifo, reader = self.fifo()
        started = self.launched(stubbed(
            "TERM during close", *DEBUG_TEST, **OFFLINE, REIFY_REAPER_GRACE_SECS="1",
            setup=session(lambda stand_in: stand_in.answers("close", hang=True, fifo=fifo), attesting),
        ))
        await_handshake(reader, started, "the close call's handshake")
        self.assertEqual(self.terminated(started), (143, ["begin", "open", "close"]))
        self.assertIsNone(attested_under(started.inputs))
        self.assert_recorded_unclosed(started)


class TestFailOpenInAWholeRun(WholeRuns):
    """(6), (7) A call that fails costs time, never a test. The offline role's debug run is one pass; a task's adds
    the gui-feature pass."""

    LEFT = "alpha::only"
    ALL = ",".join(NAMED)

    def leaves_one_out(self, stand_in: StandIn) -> None:
        stand_in.leaves_out({f"{self.LEFT}@debug": ["t"]})

    def open_fails(self, stand_in: StandIn) -> None:
        self.leaves_one_out(stand_in)
        stand_in.answers("open", status=1, stderr="no journal\n")

    def test_a_begin_that_hangs_is_given_up_and_everything_is_built(self):
        seen = self.ran(stubbed(
            "begin hangs", *DEBUG_TEST, **OFFLINE,
            setup=session(lambda stand_in: stand_in.answers("begin", hang=True), lambda _: {CALL_SECS: SHORT}),
        ))
        self.assertEqual(seen.outcome.returncode, 0, seen.outcome.stderr)
        self.assertEqual((seen.call_names, seen.built("debug")), (["begin", "open", "close"], [self.ALL]))
        self.assertIn(f"begin (debug) took longer than {SHORT} s", self.units_lines(seen)[0])

    def test_text_that_is_no_utf_8_from_a_failing_begin_and_from_close_ends_nothing(self):
        """review:12929:fb113b5510b0"""

        def can(stand_in: StandIn) -> None:
            stand_in.answers("begin", status=1, stderr=f"no journal at /x/{RAW}\n")
            stand_in.answers("close", stdout=f"alpha@debug${RAW}: run no_recording\n")

        seen = self.ran(stubbed("no UTF-8", *DEBUG_TEST, **OFFLINE, setup=session(can)))
        self.assertEqual(seen.outcome.returncode, 0, seen.outcome.stderr)
        self.assertEqual((seen.call_names, seen.built("debug")), (["begin", "open", "close"], [self.ALL]))

    def test_a_program_left_out_is_not_built_and_the_run_may_be_empty(self):
        seen = self.ran(stubbed("one left out", *DEBUG_TEST, **OFFLINE, setup=session(self.leaves_one_out, attesting)))
        self.assert_attests(seen, 1 + 1)
        self.assertEqual(seen.built("debug"), [",".join(name for name in NAMED if name != self.LEFT)])
        (run,) = [line for line in seen.log if line.startswith(NEXTEST_CALL)]
        self.assertTrue(run.endswith(" --no-tests=pass"), run)

    def test_a_pass_of_which_nothing_was_built_attests_what_it_left_out(self):
        tests = {f"{name}@debug": [f"t{n}" for n in range(at)] for at, name in enumerate(NAMED)}
        seen = self.ran(stubbed(
            "all left out", *DEBUG_TEST, **OFFLINE,
            setup=session(lambda stand_in: stand_in.leaves_out(tests), nextest_reports(junit_of(0), 0), attesting),
        ))
        self.assertEqual(seen.built("debug"), [""], "premise: no program was built")
        self.assert_attests(seen, sum(map(len, tests.values())))

    def test_a_close_that_fails_after_a_program_was_left_out_withholds_the_attestation(self):
        def can(stand_in: StandIn) -> None:
            self.leaves_one_out(stand_in)
            stand_in.answers("close", status=1, stderr="a fault\n")

        seen = self.ran(stubbed("close fails", *DEBUG_TEST, **OFFLINE, setup=session(can, attesting)))
        self.assertEqual((seen.outcome.returncode, seen.attested), (0, None), seen.outcome.stderr)
        (withheld,) = [line for line in seen.outcome.stderr.splitlines() if "no test-count attestation" in line]
        for part in ("debug_nextest", "close exited 1"):
            self.assertIn(part, withheld)
        uncounted = {"available": False, "reason": "close exited 1 (a fault)"}
        self.assertEqual(recorded_units(seen.record), {"debug_nextest": uncounted})

    def test_an_open_that_fails_builds_the_whole_pass_again_before_its_run(self):
        seen = self.ran(stubbed("open fails", *DEBUG_TEST, **OFFLINE, setup=session(self.open_fails, attesting)))
        self.assert_attests(seen, 1)
        self.assertEqual(seen.of_pass("debug"), [*[kind for kind, _ in PASS_LINES[:-1]], "build", "run"])
        self.assertEqual(len(seen.built("debug")), 2)
        self.assertEqual(seen.built("debug")[-1], self.ALL)
        echoes = [line for line in seen.outcome.stderr.splitlines() if line.startswith("verify.sh: + ") and BUILD_SCRIPT in line]
        self.assertEqual((len(echoes), len(set(echoes))), (2, 1), "the rebuild is the pass's own build line")
        (run,) = [line for line in seen.log if line.startswith(NEXTEST_CALL)]
        self.assertNotIn("--no-tests", run)

    def test_a_rebuild_that_fails_is_the_steps_failure(self):
        for label, role, runs in (("one that stops there", TASK, 0), ("one that defers it", OFFLINE, 1)):
            with self.subTest(label):
                seen = self.ran(stubbed(
                    label, *DEBUG_TEST, **role, STUB_BUILD_STATUSES="0 101", setup=session(self.open_fails),
                ))
                self.assertEqual(seen.outcome.returncode, 101, seen.outcome.stderr)
                (failed,) = failed_lines(seen.outcome)
                self.assertIn(BUILD_SCRIPT, failed)
                self.assertEqual(seen.of_pass("debug").count("run"), runs)
                self.assertEqual(seen.call_names, ["begin", "open", "close"])


class TestRetryAndConfirm(WholeRuns):
    """(8) dark-factory's session says a run is a retry, so a retry makes its calls; a confirm makes none."""

    def test_a_failed_only_retry_makes_the_calls_of_any_run(self):
        def eligible(inputs: Path) -> dict[str, str]:
            (inputs / "attempt.json").write_text('{"tree_oid":"some-tree"}\n', encoding="utf-8")
            (inputs / "retry-filter.txt").write_text("alpha::t\n", encoding="utf-8")
            return {
                "REIFY_VERIFY_RETRY_SCOPE": "failed_only", "REIFY_VERIFY_RETRY_TREE_OID": "some-tree",
                "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE": str(inputs / "retry-filter.txt"),
            }

        seen = self.ran(stubbed("a retry", *MERGE_TEST, **MERGE, setup=session(None, eligible)))
        self.assertEqual(seen.outcome.returncode, 0, seen.outcome.stderr)
        self.assertIn("@@REIFY_RETRY_SCOPE=failed_only@@", seen.outcome.stdout, "premise: the retry narrowed")
        opening = "begin"  # before run_all.sh, which a merge's test run starts whether or not it names --include-infra
        self.assertEqual(seen.call_names, [opening, *["begin", "open"] * len(MERGE_PASSES), "close"])

    def test_a_confirm_makes_no_call_and_its_steps_see_no_session(self):
        seen = self.ran(stubbed("a confirm", *CONFIRM, **OFFLINE, setup=session(None, confirm_state())))
        self.assertEqual(seen.outcome.returncode, 100, seen.outcome.stderr)
        self.assertEqual(seen.calls, ())
        self.assertIn("run", seen.of_pass("debug"), "premise: the confirm ran its pass")
        self.assertEqual([entry for entry in seen.env if entry[1]], [])


class TestQueries(WholeRuns):
    """(9) A query plans or reports; it runs nothing, so it has no session to end."""

    def test_no_query_makes_a_call(self):
        for query in ("--print-plan", "--print-plan=json", "--print-scope"):
            with self.subTest(query=query):
                seen = self.ran(stubbed(query, *MERGE_TEST, query, **MERGE, setup=session()))
                self.assertEqual((seen.outcome.returncode, seen.calls), (0, ()), seen.outcome.stderr)
        for query in ("--print-knobs", "--print-role-policy"):
            with self.subTest(query=query):
                seen = self.ran(stubbed(query, query, setup=session()))
                self.assertEqual((seen.outcome.returncode, seen.calls), (0, ()), seen.outcome.stderr)


if __name__ == "__main__":
    unittest.main()
