#!/usr/bin/env python3
"""
test_verify_test_units.py — the calls verify makes to dark-factory's test-unit
cache around its Rust test passes (task 12929, skip-unchanged-tests β2; PRD
docs/prds/v0_6/skip-unchanged-tests.md; the contract is dark-factory's
plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4).

Every client here is the stand-in of units_client_stand_in.py.

- TestOpenUnits to TestClose drive reify_verify.testunits in process, over a
  temporary repo root and pass files written by hand as the naming and
  describe steps write them.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_test_units.sh.
"""

import contextlib
import json
import os
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from units_client_stand_in import CLIENT_VARIABLE, SESSION_VARIABLES, StandIn, build_answer  # noqa: E402
from verify_plan_builders import debug_spec, nextest_run, recording_runner  # noqa: E402

from reify_verify import nextest, programs, testunits  # noqa: E402
from reify_verify.nextest import ConfigOrigin, NextestConfig  # noqa: E402
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import (  # noqa: E402
    NextestRun,
    SlotFdClosed,
    Step,
    StepKind,
    TestUnitsBegin,
    TestUnitsOpen,
    pass_body,
)
from reify_verify.programs import PassFiles, PassName, Program  # noqa: E402

FILES = PassFiles(PassName.DEBUG)
# A pass over a workspace of two packages that share the test name `common`, less gamma, which it does not cover.
NAMED = ("alpha", "alpha::bin/tool", "alpha::common", "alpha::only", "beta", "beta::common")
UNCOVERED = ("gamma",)
CALL_SECS, CLOSE_SECS = "REIFY_TEST_UNITS_CALL_SECS", "REIFY_TEST_UNITS_CLOSE_SECS"
# Long enough for a stand-in to start on a loaded host; only a client that hangs ever waits it out.
SHORT = "3"
HAND_OVER = ("REIFY_TEST_UNITS_PASS", "REIFY_TEST_UNITS_LIMIT_SECS", "REIFY_TEST_UNITS_POLICY")
STEP_ENV = {"PATH": os.environ["PATH"], "LD_LIBRARY_PATH": "/plan/loader", "REIFY_AMBIENT_LD_LIBRARY_PATH": "/ambient"}


def run_step(**fields) -> Step:
    """The debug pass's run step."""
    return Step(StepKind.CARGO, Phase.DEBUG_NEXTEST, SlotFdClosed(nextest_run(**fields)), None, None)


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

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="verify-test-units-")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve() / "repo"
        self.stand_in = StandIn(self.root.parent / "units")
        self.rebuilds = 0
        self.rebuild_status = 0
        (self.root / FILES.directory).mkdir(parents=True)
        self.write(FILES.programs, "".join(f"{name}\n" for name in NAMED))
        self.write(FILES.left_out, "".join(f"{name}\n" for name in UNCOVERED))
        self.write(FILES.run_args, "")
        self.write(FILES.begin_document, document(NAMED))
        self.named_files = self.pass_files()

    def write(self, relative: str, text: str) -> None:
        (self.root / relative).write_text(text, encoding="utf-8")

    def read(self, relative: str) -> str:
        return (self.root / relative).read_text(encoding="utf-8")

    def pass_files(self) -> tuple[str, str]:
        return self.read(FILES.programs), self.read(FILES.left_out)

    def env(self, **extra) -> dict[str, str]:
        return {"PATH": os.environ["PATH"], CALL_SECS: SHORT, CLOSE_SECS: SHORT, **self.stand_in.env, **extra}

    @contextlib.contextmanager
    def lines(self, count: int, *parts: str):
        """The block prints exactly `count` lines on fd 2, the first holding every one of `parts`."""
        with tempfile.TemporaryFile() as captured:
            sys.stderr.flush()
            saved = os.dup(2)
            os.dup2(captured.fileno(), 2)
            try:
                yield
            finally:
                os.dup2(saved, 2)
                os.close(saved)
            captured.seek(0)
            printed = captured.read().decode("utf-8").splitlines()
        self.assertEqual(len(printed), count, printed)
        for part in parts:
            self.assertIn(part, printed[0])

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


class TestOpenUnits(InProcess):
    """(1) Whether this verify makes calls at all is $DF_VERIFY_UNITS's to say."""

    def assert_does_nothing(self, found) -> None:
        self.assertIsInstance(found, testunits.NoTestUnits)
        with self.lines(0):
            found.begin(TestUnitsBegin(FILES), STEP_ENV)
            self.assertEqual(found.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild), 0)
            self.assertIs(found.step_env(run_step(), STEP_ENV), STEP_ENV)
            found.close()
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

    def assert_builds_everything(self, *parts: str) -> None:
        with self.lines(1, "begin", "debug", *parts):
            self.begin(self.opened())
        self.assertEqual(self.pass_files(), self.named_files)

    def test_a_failed_or_late_call(self):
        cases = (
            ("exit 1", {"status": 1, "stderr": "no journal\n"}, ("1", "no journal")),
            ("a hang", {"hang": True}, (f"{SHORT} s",)),
        )
        for label, canned, parts in cases:
            with self.subTest(label):
                self.stand_in.answers("begin", **canned)
                self.assert_builds_everything(*parts)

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
    )

    def narrowed(self, *binary_ids, tests=("t",)) -> testunits.TestUnits:
        """A session whose begin left `binary_ids` out."""
        self.stand_in.leaves_out(dict.fromkeys(units(*binary_ids), tests))
        session = self.opened()
        with self.lines(0):
            self.begin(session)
        return session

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
                session = self.opened()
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
                # What the next run's naming step writes.
                self.write(FILES.programs, self.named_files[0])
                self.write(FILES.left_out, self.named_files[1])
                self.write(FILES.run_args, "")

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
        for (label, canned, part), status in zip(self.BAD_OPENS, (0, 101, 0), strict=True):
            with self.subTest(label, rebuild=status):
                self.rebuilds, self.rebuild_status = 0, status
                session = self.narrowed("alpha::only")
                self.stand_in.answers("open", **canned)
                self.assert_built_after_all(lambda: self.open(session), part)

    def test_an_open_that_does_not_name_a_program_left_out_builds_it(self):
        session = self.narrowed("alpha::only", "alpha::bin/tool")
        built = units("alpha", "alpha::common", "beta", "beta::common")
        self.stand_in.answers("open", stdout=build_answer(built, {"alpha::only@debug": ["t"]}))
        self.assert_built_after_all(lambda: self.open(session), "alpha::bin/tool@debug")

    def test_no_open_document_builds_what_was_left_out(self):
        session = self.narrowed("alpha::only")
        self.write(FILES.tests, "{}")
        self.assert_built_after_all(lambda: session.open(TestUnitsOpen(FILES), STEP_ENV, self.rebuild))
        self.assertEqual([call.name for call in self.stand_in.calls()], ["begin"])


class TestStepEnv(InProcess):
    """(7) Only a pass's run is handed the session, and what the runner needs beside it."""

    def config(self, text: str) -> str:
        path = self.root / "nextest.toml"
        path.write_text(text, encoding="utf-8")
        return str(path)

    def test_a_run_step_and_no_other_is_handed_the_session(self):
        config = self.config('[profile.default]\nslow-timeout = { period = "60s", terminate-after = 2 }\n')
        runner = recording_runner(config=NextestConfig(config, ConfigOrigin.OVERRIDE))
        session = self.opened()
        for step in nextest.emit_steps(debug_spec(), runner):
            with self.subTest(command=type(step.command).__name__), self.lines(0):
                given = session.step_env(step, STEP_ENV)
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
                self.assertNotIn("REIFY_TEST_UNITS_LIMIT_SECS", session.step_env(run, STEP_ENV))

    def test_a_config_without_a_limit_gives_none_and_says_nothing(self):
        run = run_step(config_file=self.config("[profile.default]\nretries = 0\n"))
        with self.lines(0):
            self.assertNotIn("REIFY_TEST_UNITS_LIMIT_SECS", self.opened().step_env(run, STEP_ENV))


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
        )
        for label, canned, part in cases:
            with self.subTest(label):
                self.stand_in.answers("close", **canned)
                with self.lines(1, "close", part):
                    self.opened().close()
        session = self.opened()
        self.stand_in.client.unlink()
        with self.lines(1, "close"):
            session.close()

    def test_a_report_it_cannot_write_prints_one_line(self):
        session = self.opened()
        (self.root / self.REPORT).mkdir()
        with self.lines(1, self.REPORT):
            session.close()


if __name__ == "__main__":
    unittest.main()
