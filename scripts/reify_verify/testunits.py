"""testunits — verify's calls to dark-factory's test-unit cache around its Rust test passes (task 12929), and the
session it hands to the steps that run tests.

The cache, its rules and its contract are dark-factory's
(plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4); reify's side is
docs/prds/v0_6/skip-unchanged-tests.md. When verify's own env names the
client in DF_VERIFY_UNITS, open_units gives a TestUnits, shaped like the
journal and the tally; else a NoTestUnits, whose every method does nothing.
Per pass:

- begin asks which of the pass's programs to build, before its build. The
  programs left out move from the pass's programs file, the build's targets,
  to its left-out file; one that the build makes anyway (built_together) stays;
- open says, before the pass's run, what was built, and hears which programs
  stay left out. A program begin left out that open does not name is built
  after all: open puts both files back and calls the rebuild it is given.
  That one rule covers an open that fails, is late or was never made. A
  pass whose left-out programs hold a test may then run none, so its
  run-args file says --no-tests=pass; otherwise it stays as naming left it,
  empty, and a run of nothing fails;
- step_env hands the session to the pass's run step, with its pass, its
  tests' shortest limit and the policy's path, which only
  .cargo/run-with-occt.sh reads, and drops before it starts anything.

step_env hands the session and the policy's path to each step that starts
infra scripts too (task 12931): a static check, a selected leaf loop and
run_all.sh, whose scripts scripts/run-test-unit.sh starts, and keeps both from
them. No other step gets the session: environment.STEP_DROPPED_ENV keeps it
from all of them, since a verify nested in one would close this run's session.

close ends the session, once, and keeps what it prints in REPORT. It reads
the report the session then leaves, SESSION_REPORT (unitdocuments), and
prints one closing line for each class the report names. Two queries answer
from those counts: counts_by_step gives the ledger those of each step that
was handed the session: of its Rust pass, or of the infra scripts it starts,
so two leaf loops that start one script both count it. left_out_tests gives
the attestation the tests of the programs each pass went without, which
nextest's own report cannot hold. Until a close has ended, after one that failed, and when its report
cannot be counted or names other programs as left out than open vouched for,
both answer Uncounted, with the reason; a program built after all is none of
them.

No call can fail the run (A8 R1): a call that fails, is late or answers what
this module does not know prints one line, and everything is built and run.
One fault beside a call can: when open has to have a program built after all
and the pass's files cannot be put back for that, its step fails, because the
run would go without tests nobody vouched for.
The policy's path is the checkout's real one everywhere, since the tests may
run at the canonical build path and the client's collector never does.

The first call has to be verify's own: the collector it starts ends once no
process of the caller's POSIX session is left, and each step has a session of
its own (stepproc), so one that a step's `run` started would be gone before the
next step, and the client's session with it. Infra steps can come before every
Rust pass, or without one. So unless a pass's begin or open has succeeded,
step_env opens the session before the first of them, with a begin whose
document names no program. While that has failed, infra steps are not handed
the session and their scripts run without the cache.

Importing this module starts nothing.
"""

import os
import subprocess
import tempfile
import tomllib
from collections import Counter
from collections.abc import Callable, Mapping
from contextlib import AbstractContextManager
from dataclasses import dataclass
from enum import Enum
from pathlib import Path

from reify_verify import atomicfile, knobs, nextest, programs
from reify_verify.childproc import CallResult
from reify_verify.diagnostics import WARNING, emit
from reify_verify.gatepaths import RUN_ALL, RUN_ALL_MEMBERS
from reify_verify.plan import (
    Guarded,
    InfraCheck,
    InfraLeafLoop,
    NextestRun,
    Script,
    Step,
    TestUnitsBegin,
    TestUnitsOpen,
    pass_body,
)
from reify_verify.programs import PassFiles, PassName, Program
from reify_verify.unitdocuments import BuildAnswer, SessionCounts, Uncounted, UnitCounts, read_session_counts

CLIENT_ENV = "DF_VERIFY_UNITS"
SESSION_DIR_ENV = "DF_VERIFY_UNITS_SESSION"
SESSION_ENV = (CLIENT_ENV, SESSION_DIR_ENV, "DF_VERIFY_UNITS_ON")
PASS_ENV = "REIFY_TEST_UNITS_PASS"
LIMIT_ENV = "REIFY_TEST_UNITS_LIMIT_SECS"
POLICY_ENV = "REIFY_TEST_UNITS_POLICY"
INFRA_HAND_OVER = (*SESSION_ENV, POLICY_ENV)
POLICY_FILE = "verify-units.toml"
OPENING_DOCUMENT = f"{PassFiles.ROOT}/no-programs.json"
REPORT = f"{PassFiles.ROOT}/test-units.txt"
SESSION_REPORT = "report.json"
NO_TESTS_ALLOWED = "--no-tests=pass"
SAYS = f"{WARNING}test-unit cache: "
NOT_PUT_BACK = 1
FAILED = f"verify.sh: FAILED (exit {NOT_PUT_BACK}): test-unit cache: "


@dataclass(frozen=True)
class InfraScripts:
    """The infra scripts one step starts: an fnmatch pattern of their repo paths, which are their unit ids."""

    pattern: str


def infra_scripts(step: Step) -> InfraScripts | None:
    """The infra scripts `step` starts; None for a step that starts none."""
    match step.command:
        case InfraLeafLoop(glob=glob):
            return InfraScripts(glob)
        case Guarded(body=InfraCheck(script=Script(path=path))):
            return InfraScripts(path)
        case Guarded(body=Script(path=RUN_ALL.path)):
            return InfraScripts(RUN_ALL_MEMBERS)
    return None


class Opening(Enum):
    """Whether a call of verify's own has opened the session: none has been asked to, one has, or the one that was
    asked to for the infra steps failed."""

    NOT_ASKED = "not asked"
    OPEN = "open"
    REFUSED = "refused"


@dataclass(frozen=True)
class LeftOut:
    """A pass begin left programs out of: their names, and the two files as its naming wrote them."""

    names: tuple[str, ...]
    programs: tuple[Program, ...]
    left_out: tuple[Program, ...]


class NoTestUnits:
    """The calls of a run with no session: each does nothing."""

    def begin(self, command: TestUnitsBegin, env: Mapping[str, str]) -> None:
        pass

    def open(self, command: TestUnitsOpen, env: Mapping[str, str], rebuild: Callable[[], int]) -> int:
        return 0

    def step_env(self, _index: int, _step: Step, env: Mapping[str, str]) -> Mapping[str, str]:
        return env

    def close(self) -> None:
        pass

    def counts_by_step(self) -> Mapping[int, UnitCounts | Uncounted]:
        return {}

    def left_out_tests(self) -> Mapping[PassName, int | Uncounted]:
        return {}


def open_units(
    env: Mapping[str, str], repo_root: Path, spawning: AbstractContextManager
) -> "TestUnits | NoTestUnits":
    """The run's calls under `env`, verify's own; `spawning` is what every call's process is started inside."""
    client = env.get(CLIENT_ENV)
    if not client:
        return NoTestUnits()
    if not (os.path.isfile(client) and os.access(client, os.X_OK)):
        emit((f"{SAYS}{CLIENT_ENV}={client} is no executable file; every program is built and every test runs",))
        return NoTestUnits()
    return TestUnits(env, repo_root, spawning)


class TestUnits:
    """The calls of one run's session, and whether one has opened it; between a pass's begin and its open, what begin
    left out; and, for the two queries, the pass or the infra scripts each step was handed the session for, what each
    pass went without, and the session's counts."""

    def __init__(self, env: Mapping[str, str], repo_root: Path, spawning: AbstractContextManager):
        self._env = env
        self._root = Path(os.path.realpath(repo_root))
        self._spawning = spawning
        self._session = {name: env[name] for name in SESSION_ENV if name in env}
        self._policy = str(self._root / POLICY_FILE)
        self._opening = Opening.NOT_ASKED
        self._left_out: dict[PassName, LeftOut] = {}
        self._vouched: dict[PassName, Mapping[str, frozenset[str]]] = {}
        self._handed: dict[int, PassName | InfraScripts] = {}
        self._limits: dict[str, str | None] = {}
        self._closed = False
        self._counts: SessionCounts | Uncounted = Uncounted("the session was not closed when the run was recorded")
        call, close = (knobs.resolve(knob, env) for knob in (knobs.TEST_UNITS_CALL_SECS, knobs.TEST_UNITS_CLOSE_SECS))
        emit(tuple(filter(None, (call.warning, close.warning))))
        self._call_secs, self._close_secs = knobs.duration_secs(call.value), knobs.duration_secs(close.value)

    def begin(self, command: TestUnitsBegin, env: Mapping[str, str]) -> None:
        """Leave the programs begin's answer leaves out, and no build makes anyway, out of the pass's build."""
        files = command.files
        self._left_out.pop(files.pass_name, None)
        if not (self._root / files.begin_document).is_file():
            return
        answer = self._ask("begin", files.begin_document, env)
        try:
            if isinstance(answer, str):
                raise ValueError(answer)
            self._narrow(files, answer)
        except (OSError, ValueError) as error:
            emit((f"{SAYS}begin ({files.pass_name.value}) {error}; every program is built",))

    def _narrow(self, files: PassFiles, answer: BuildAnswer) -> None:
        named = programs.read_programs(self._root / files.programs)
        by_name = {f"{program.binary_id}@{files.pass_name.value}": program for program in named}
        answered = Counter((*answer.build, *answer.left_out))
        unknown = sorted(set(answered) - set(by_name))
        if unknown:
            raise ValueError(f"names {unknown[0]!r}, which is no program of the pass")
        for name in by_name:
            if answered[name] != 1:
                raise ValueError(f"names {name!r} {answered[name]} times among what to build and what is left out")
        built = programs.built_together([by_name[name] for name in answer.build], named)
        gone = {name: program for name, program in by_name.items() if program not in built}
        if not gone:
            return
        before = LeftOut(tuple(gone), named, programs.read_programs(self._root / files.left_out))
        self._write(files, built, (*before.left_out, *gone.values()))
        self._left_out[files.pass_name] = before

    def open(self, command: TestUnitsOpen, env: Mapping[str, str], rebuild: Callable[[], int]) -> int:
        """Tell the cache what the pass built; 0, or `rebuild`'s status when a program left out had to be built.

        1 when the pass's files cannot be put back for that build: its run would go without tests nobody
        vouched for."""
        files = command.files
        left = self._left_out.pop(files.pass_name, None)
        described = (self._root / files.open_document).is_file()
        if left is None and not described:
            return 0
        answer = self._ask("open", files.open_document, env) if described else "has no document to read"
        call = f"open ({files.pass_name.value})"
        if left is None:
            if isinstance(answer, str):
                emit((f"{SAYS}{call} {answer}; every test runs",))
            return 0
        why = self._unvouched(files, left, answer)
        if why is None:
            self._vouched[files.pass_name] = {name: frozenset(answer.left_out[name]) for name in left.names}
            return 0
        after_all = f"{call} {why}; what begin left out ({len(left.names)})"
        try:
            self._put_back(files, left)
        except OSError as error:
            emit((f"{FAILED}{after_all} cannot be built after all: {error}",))
            return NOT_PUT_BACK
        emit((f"{SAYS}{after_all} is built after all",))
        return rebuild()

    def _unvouched(self, files: PassFiles, left: LeftOut, answer: BuildAnswer | str) -> str | None:
        """Why what begin left out has to be built after all; None once `answer` vouches for all of it and the run
        has been told that it may be empty, if it may."""
        if isinstance(answer, str):
            return answer
        unnamed = [name for name in left.names if name not in answer.left_out]
        if unnamed:
            return f"does not name {unnamed[0]!r} as left out ({len(unnamed)} of {len(left.names)} such)"
        if any(answer.left_out[name] for name in left.names):
            try:
                atomicfile.write_text(self._root / files.run_args, f"{NO_TESTS_ALLOWED}\n")
            except OSError as error:
                return f"vouches for it, but the run cannot be told that it may be empty: {error}"
        return None

    def _put_back(self, files: PassFiles, left: LeftOut) -> None:
        """The pass's files as its naming wrote them, without what the narrowed build's listing and describe left."""
        self._write(files, left.programs, left.left_out)
        for stale in (files.tests, files.open_document):
            (self._root / stale).unlink(missing_ok=True)

    def _write(self, files: PassFiles, built: tuple[Program, ...], left_out: tuple[Program, ...]) -> None:
        # The build's targets last: each write is whole or not at all, so whichever of the two fails, the targets
        # are still what they were, and a begin that fails here has left nothing out.
        programs.write_programs(self._root / files.left_out, left_out)
        programs.write_programs(self._root / files.programs, built)

    def step_env(self, index: int, step: Step, env: Mapping[str, str]) -> Mapping[str, str]:
        """`env`, with the session and what the runner needs beside it when `step`, the plan's `index`th, runs a
        pass's tests or starts infra scripts."""
        scripts = infra_scripts(step)
        if scripts is not None and self._opened(env):
            self._handed[index] = scripts
            return {**env, **self._session, POLICY_ENV: self._policy}
        run = pass_body(step.command)
        if not isinstance(run, NextestRun):
            return env
        self._handed[index] = run.files.pass_name
        limit = self._limit(run.config_file)
        return {
            **env,
            **self._session,
            PASS_ENV: run.files.pass_name.value,
            POLICY_ENV: self._policy,
            **({} if limit is None else {LIMIT_ENV: limit}),
        }

    def _opened(self, env: Mapping[str, str]) -> bool:
        """Whether a call of verify's own has opened the session; the first time none has, ask for it, and print one
        line when it fails. A pass's later begin or open can still open it."""
        if self._opening is Opening.NOT_ASKED:
            self._opening = Opening.REFUSED
            try:
                programs.write_document(
                    self._root / OPENING_DOCUMENT, programs.ProgramsDocument(programs.Launch((), {}), ())
                )
                answer = self._ask("begin", OPENING_DOCUMENT, env)
            except OSError as error:
                answer = f"cannot be made: {error}"
            if isinstance(answer, str):
                emit((f"{SAYS}begin (the infra scripts) {answer}; they run without the cache",))
        return self._opening is Opening.OPEN

    def _limit(self, config: str) -> str | None:
        """The shortest limit `config` gives any test, read once; None, after one line, when it cannot be read."""
        if config not in self._limits:
            try:
                decoded = tomllib.loads((self._root / config).read_text(encoding="utf-8"))
                limit = nextest.smallest_test_limit(decoded)
            except (OSError, ValueError) as error:
                emit((f"{SAYS}no test's limit is known: {config}: {error}",))
                limit = None
            self._limits[config] = None if limit is None else f"{limit:g}"
        return self._limits[config]

    def close(self) -> None:
        """End the session, count what its report says and print that; a second call does nothing.

        The run makes it after its last step, and the cleanup on every way out, for a run that stopped before."""
        if self._closed:
            return
        self._closed = True
        self._counts = self._ended()

    def _ended(self) -> SessionCounts | Uncounted:
        """Make the close call, keep what it printed and say how it went; the session's counts."""
        result = self._call(("close",), self._env, self._close_secs)
        if isinstance(result, str):
            emit((f"{SAYS}close {result}",))
            return Uncounted(f"close {result}")
        kept = self._keep(result)
        if result.returncode != 0:
            why = f"close {_failure(result)}"
            if kept:
                emit((f"{SAYS}{why}; what it printed: {REPORT}",))
            return Uncounted(why)
        report = os.path.join(self._session.get(SESSION_DIR_ENV, ""), SESSION_REPORT)
        if kept:
            emit((f"verify.sh: test-unit cache: each test's outcome: {REPORT}, {report}",))
        try:
            counts = self._read(Path(report))
        except (OSError, ValueError) as error:
            why = f"{report} cannot be counted: {error}"
            emit((f"{SAYS}{why}",))
            return Uncounted(why)
        emit(tuple(map(_closing_line, counts.by_class)))
        return counts

    def _keep(self, result: CallResult) -> bool:
        """Keep what close printed at REPORT; False, after one line, when it cannot be written."""
        report = self._root / REPORT
        try:
            report.parent.mkdir(parents=True, exist_ok=True)
            atomicfile.write_text(report, result.stdout + (result.stderr if result.returncode else ""))
        except OSError as error:
            emit((f"{SAYS}close: its report cannot be kept at {REPORT}: {error}",))
            return False
        return True

    def _read(self, report: Path) -> SessionCounts:
        """The report's counts; a ValueError when what it says was left out is not what the run went without."""
        counts = read_session_counts(report)
        vouched = {name: tests for of_pass in self._vouched.values() for name, tests in of_pass.items()}
        for name in sorted({*vouched, *counts.left_out}):
            if vouched.get(name) != counts.left_out.get(name):
                raise ValueError(f"its 'left_out' and open's answer disagree about {name!r}")
        return counts

    def counts_by_step(self) -> Mapping[int, UnitCounts | Uncounted]:
        """What the session's report counts of each step that was handed the session, by the step's index."""
        counts = self._counts
        if isinstance(counts, Uncounted):
            return dict.fromkeys(self._handed, counts)
        return {
            index: counts.of_infra(handed.pattern) if isinstance(handed, InfraScripts) else counts.by_pass[handed]
            for index, handed in self._handed.items()
        }

    def left_out_tests(self) -> Mapping[PassName, int | Uncounted]:
        """How many tests the programs each pass went without hold, for the passes that went without any."""
        if isinstance(self._counts, Uncounted):
            return dict.fromkeys(self._vouched, self._counts)
        return {name: self._counts.by_pass[name].tests_left_out for name in self._vouched}

    def _ask(self, call: str, document: str, env: Mapping[str, str]) -> BuildAnswer | str:
        """The answer of begin or open to `document`, which has then opened the session, or why there is none.

        The client runs under the ambient loader path, as a TOOL step does: it is no program of reify's."""
        env = {**env, **self._session, "LD_LIBRARY_PATH": env.get("REIFY_AMBIENT_LD_LIBRARY_PATH", "")}
        words = (call, "--programs", str(self._root / document), "--policy", self._policy)
        result = self._call(words, env, self._call_secs)
        if isinstance(result, str):
            return result
        if result.returncode != 0:
            return _failure(result)
        try:
            answer = BuildAnswer.from_json(result.stdout)
        except ValueError as error:
            return f"answered what cannot be read: {error}"
        self._opening = Opening.OPEN
        return answer

    def _call(self, words: tuple[str, ...], env: Mapping[str, str], secs: int) -> CallResult | str:
        """The client's finished call, or why it did not finish.

        Its output goes to files, not pipes, so a child it leaves behind cannot
        hold this read open; a byte of it that is no UTF-8 is read as its escape,
        so whatever the client said can be printed and kept; and however this is
        left, the call is over."""
        call = None
        try:
            with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
                with self._spawning:
                    call = subprocess.Popen(
                        [self._session[CLIENT_ENV], *words], env=dict(env), cwd=self._root,
                        stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr,
                    )
                call.wait(timeout=secs)
                stdout.seek(0)
                stderr.seek(0)
                said = [output.read().decode("utf-8", "backslashreplace") for output in (stdout, stderr)]
                return CallResult(call.returncode, *said)
        except OSError as error:
            return f"cannot be made: {error}"
        except subprocess.TimeoutExpired:
            return f"took longer than {secs} s"
        finally:
            if call is not None and call.poll() is None:
                call.kill()
                call.wait()


def _failure(result: CallResult) -> str:
    """A failed call on one line: its status and what it said first."""
    first, *more = result.stderr_lines or ("no stderr",)
    return f"exited {result.returncode} ({first}{f'; {len(more)} more lines' if more else ''})"


def _closing_line(counts: UnitCounts) -> str:
    """What the session did with one class's tests; the first three numbers add up to all of them."""
    return (
        f"verify.sh: test-unit cache: {counts.unit_class.value}: {counts.replayed} tests replayed, "
        f"{counts.would_replay} would have replayed but ran, {counts.ran} others ran, "
        f"{counts.programs_left_out} programs not built"
    )
