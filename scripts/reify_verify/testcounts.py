"""testcounts — how many tests a verify run selected and reported, for the test-count attestation.

One reader per plan.CountedBy, each a function of files and the step's exit
status that returns attestation.TestCounts, or Unknown naming why it cannot
count; no reader raises:

- NEXTEST_JUNIT: the <testcase> elements of the pass's own JUnit report,
  vouched for as the whole selection by the pass's exit 0 (nextest_counts).
  It holds every test that ran or that the test-unit cache replayed. The
  tests of a program the cache left out of the pass are in no report, so
  attest adds them from the session's own (testunits.left_out_tests).
- VITEST_REPORT: the lines the reporter both vitest suites register
  (gui/vitest-test-counts-reporter.ts, the line schema's home) appends, one
  per vitest run (vitest_counts).
- RUN_ALL_EVENTS: run_all.sh's own C2 event records (run_all_counts).
- INFRA_LEAF_GLOB: the regular files a selective leaf's glob matches
  (infra_leaf_counts).
- INFRA_SCRIPT: the static test check, one member when its guard file exists
  (infra_script_counts).

The executor drives a run-scoped tally (open_tally), shaped like the journal:
a TestTally when verify's own env names DF_VERIFY_TEST_COUNTS, else a NoTally
that does nothing. It adds to a counted step's env where its counts go (a
run_all step's event file only when the run keeps no journal, since a
journal gives each step a fresh one), clears the shared JUnit report before a
nextest pass, records each counted step's reading, and attest writes the
summed counts, or, when any count is unknown, nothing and one line naming the
step and why. The tests a pass left out count as unknown only when it left
some out: with every program built, its report is the whole selection, whatever
became of the session's. Nothing it does raises or changes a status: a counted step it
has no reader for is an Unknown too.

Why each counts as it does: docs/notes/verify-pipeline-design.md, "Test-count
attestation".
"""

import glob
import json
import shutil
import tempfile
import xml.etree.ElementTree as ElementTree
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path

from verify_events_lib import first_run, read_events

from reify_verify import attestation
from reify_verify.attestation import TestCounts
from reify_verify.diagnostics import WARNING, emit
from reify_verify.journal import TIMING_OUT
from reify_verify.nextest import confirm_report
from reify_verify.plan import (
    CountedBy,
    Guarded,
    InfraLeafLoop,
    NextestRun,
    NodeLaneStart,
    NodeProject,
    SlotFdClosed,
    Step,
    VitestRecorded,
    pass_body,
)
from reify_verify.programs import PassName
from reify_verify.unitdocuments import Uncounted

VITEST_COUNTS_ENV = "REIFY_VITEST_TEST_COUNTS"
SCRATCH_PREFIX = "reify-verify-counts."
WITHHELD = f"{WARNING}no test-count attestation: "


@dataclass(frozen=True)
class Unknown:
    """A step's tests cannot be counted, and why."""

    reason: str


Reading = TestCounts | Unknown


def _why(err: Exception) -> str:
    """An error's own words, without the path an OSError repeats."""
    return (err.strerror or str(err)) if isinstance(err, OSError) else str(err)


def _green(counts: int, status: int, what: str) -> Reading:
    """`counts` tests selected; all of them reported only when the step exited 0."""
    if status != 0:
        return Unknown(f"{what} exited {status}, so how many of its tests ran is unknown")
    return TestCounts(counts, counts)


def nextest_counts(report: Path, status: int) -> Reading:
    """A nextest pass: its report's testcases, all of them, when the pass exited 0.

    The report holds only the tests that ran; nextest's exit 0 is its own
    statement that every test it selected finished.
    """
    if status != 0:
        return Unknown(f"the nextest pass exited {status}, so its report need not hold every selected test")
    try:
        cases = sum(1 for _, element in ElementTree.iterparse(report) if element.tag == "testcase")
    except (OSError, ElementTree.ParseError) as err:
        return Unknown(f"the JUnit report {report} cannot be read: {_why(err)}")
    return TestCounts(cases, cases)


def run_all_counts(events: Path) -> Reading:
    """The run_all.sh pool: its first run's discovered members, and the distinct members that finished.

    A member-subset SKIP is a finish too.
    """
    try:
        records = list(read_events(events).records)
    except OSError as err:
        return Unknown(f"the run_all event file {events} cannot be read: {_why(err)}")
    run = first_run(records)
    start = next((record for record in run if record.get("event") == "run_start"), None)
    if start is None:
        return Unknown(f"the run_all event file {events} holds no run_start")
    discovered = start.get("discovered")
    if type(discovered) is not int:
        return Unknown(f"the run_all run_start in {events} has discovered={discovered!r}, not an int")
    finished = {
        record.get("member")
        for record in run
        if record.get("event") == "member_finish" and isinstance(record.get("member"), str)
    }
    try:
        return TestCounts(discovered, len(finished))
    except ValueError as err:
        return Unknown(f"the run_all events in {events} do not count: {err}")


_VITEST_FIELDS = {"project": str, "module": str, "collected": bool, "selected": int, "reported": int}


def _vitest_entry(entry) -> tuple[tuple[str, str], bool, TestCounts]:
    """One module's entry; ValueError when it is not the reporter's shape."""
    if not isinstance(entry, dict) or set(entry) != set(_VITEST_FIELDS):
        raise ValueError(f"a module entry is not {sorted(_VITEST_FIELDS)}: {entry!r}")
    for field, kind in _VITEST_FIELDS.items():
        if type(entry[field]) is not kind:
            raise ValueError(f"a module entry's {field} is not a {kind.__name__}: {entry!r}")
    counts = TestCounts(entry["selected"], entry["reported"])
    return (entry["project"], entry["module"]), entry["collected"], counts


def vitest_counts(path: Path) -> Reading:
    """The step's vitest runs: each module's latest entry, summed; Unknown when any module was last left uncollected."""
    try:
        lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    except (OSError, UnicodeDecodeError) as err:
        return Unknown(f"the vitest counts file {path} cannot be read: {_why(err)}")
    if not lines:
        return Unknown(f"the vitest counts file {path} records no vitest run")
    latest: dict[tuple[str, str], tuple[bool, TestCounts]] = {}
    try:
        for number, line in enumerate(lines, 1):
            run = json.loads(line)
            if not (isinstance(run, dict) and type(run.get("v")) is int and run["v"] == 1):
                raise ValueError(f"line {number} is not a v1 record")
            if not isinstance(run.get("modules"), list):
                raise ValueError(f"line {number}'s modules is not a list")
            for entry in run["modules"]:
                key, collected, counts = _vitest_entry(entry)
                latest[key] = (collected, counts)
    except ValueError as err:
        return Unknown(f"the vitest counts file {path} cannot be read: {err}")
    uncollected = sorted(f"{project}:{module}" for (project, module), (collected, _) in latest.items() if not collected)
    if uncollected:
        return Unknown(f"vitest never collected {', '.join(uncollected)}")
    return sum((counts for _, counts in latest.values()), TestCounts(0, 0))


def infra_leaf_counts(pattern: str, repo_root: Path, status: int) -> Reading:
    """A selective leaf: the regular files its glob matches, the loop's own `[ -f ]` filter."""
    try:
        members = sum(1 for name in glob.glob(pattern, root_dir=repo_root) if (repo_root / name).is_file())
    except OSError as err:
        return Unknown(f"the selective leaf {pattern} cannot be expanded: {_why(err)}")
    return _green(members, status, f"the selective leaf {pattern}")


def infra_script_counts(guard: Path, status: int) -> Reading:
    """The static test check: one member when its guard file is a regular file, else none."""
    try:
        members = int(guard.is_file())
    except OSError as err:
        return Unknown(f"the guard {guard} cannot be read: {_why(err)}")
    return _green(members, status, f"the check {guard}")


def _with_left_out(reading: Reading, step: Step, left_out: Mapping[PassName, int | Uncounted]) -> Reading:
    """`reading` plus the tests of the programs its step's pass went without: replays, so selected and reported."""
    run = pass_body(step.command)
    left = left_out.get(run.files.pass_name) if isinstance(run, NextestRun) else None
    if left is None or isinstance(reading, Unknown):
        return reading
    if isinstance(left, Uncounted):
        return Unknown(f"the pass went without programs, and how many tests they hold is unknown: {left.reason}")
    return reading + TestCounts(left, left)


class NoTally:
    """A run dark-factory asked for no attestation: its steps run under the env given, and nothing is counted."""

    def step_env(self, _index: int, _step: Step, env: Mapping[str, str]) -> Mapping[str, str]:
        return env

    def step_began(self, _index: int, _step: Step, _env: Mapping[str, str]) -> None:
        return None

    def step_ended(self, _index: int, _step: Step, _env: Mapping[str, str], _status: int) -> None:
        return None

    def attest(self, _left_out: Mapping[PassName, int | Uncounted]) -> None:
        return None

    def close(self) -> None:
        return None


class TestTally:
    """An attesting run's tally: the attestation's path, its scratch dir for the counts files, whether
    the run keeps a journal, and each counted step's reading, taken when that step ends or deferred to
    attest."""

    def __init__(self, path: Path, scratch: Path, repo_root: Path, journaled: bool):
        self._path = path
        self._scratch = scratch
        self._repo_root = repo_root
        self._journaled = journaled
        self._readings: list[tuple[int, Step, Callable[[], Reading]]] = []

    def step_env(self, index: int, step: Step, env: Mapping[str, str]) -> Mapping[str, str]:
        """`env`, plus where a vitest step's reporter writes, and, when the run keeps no journal, a
        run_all step's own event file.

        A journal's env gives each step a fresh event file of its own, so the
        tally reads that one; without a journal, a REIFY_RUN_ALL_TIMING_OUT in
        `env` was inherited from verify's caller and may already hold another
        run's records, so the tally replaces it.
        """
        match step.counted_by:
            case CountedBy.VITEST_REPORT:
                return {**env, VITEST_COUNTS_ENV: str(self._scratch / f"step-{index}.vitest.jsonl")}
            case CountedBy.RUN_ALL_EVENTS if not self._journaled:
                return {**env, TIMING_OUT: str(self._scratch / f"step-{index}.run-all.jsonl")}
        return env

    def step_began(self, _index: int, step: Step, env: Mapping[str, str]) -> None:
        """Before a nextest pass, remove the report every pass shares, so no earlier report is read as its own."""
        if step.counted_by is not CountedBy.NEXTEST_JUNIT:
            return
        try:
            self._junit(env).unlink(missing_ok=True)
        except OSError:
            return

    def step_ended(self, index: int, step: Step, env: Mapping[str, str], status: int) -> None:
        if step.counted_by is not None:
            self._readings.append((index, step, self._reading(step, env, status)))

    def attest(self, left_out: Mapping[PassName, int | Uncounted]) -> None:
        """Write the sum of every counted step's reading and of the tests each pass left out (`left_out`, as
        testunits.left_out_tests gives them); when one is unknown, write nothing and say which."""
        total = TestCounts(0, 0)
        for index, step, read in self._readings:
            reading = _with_left_out(read(), step, left_out)
            if isinstance(reading, Unknown):
                emit((f"{WITHHELD}step {index} ({step.phase.value}) cannot be counted: {reading.reason}",))
                return
            total += reading
        try:
            attestation.write(self._path, total)
        except OSError as err:
            emit((f"{WARNING}the test-count attestation {self._path} cannot be written: {err}",))

    def close(self) -> None:
        shutil.rmtree(self._scratch, ignore_errors=True)

    def _reading(self, step: Step, env: Mapping[str, str], status: int) -> Callable[[], Reading]:
        """The step's reading: a nextest pass's now, since the next pass overwrites its report; every
        other step's when attest asks, after the node lane's join has run.

        Each case names the command record its reader reads (plan.COUNTED_COMMANDS);
        a step matching none is an Unknown naming its way of counting and its record.
        """
        match (step.counted_by, step.command):
            case (CountedBy.NEXTEST_JUNIT, SlotFdClosed()):
                taken = nextest_counts(self._junit(env), status)
                return lambda: taken
            case (CountedBy.VITEST_REPORT, NodeProject() | VitestRecorded() | NodeLaneStart()):
                return lambda: vitest_counts(Path(env[VITEST_COUNTS_ENV]))
            case (CountedBy.RUN_ALL_EVENTS, Guarded()):
                return lambda: run_all_counts(Path(env[TIMING_OUT]))
            case (CountedBy.INFRA_LEAF_GLOB, InfraLeafLoop(glob=pattern)):
                return lambda: infra_leaf_counts(pattern, self._repo_root, status)
            case (CountedBy.INFRA_SCRIPT, Guarded(path=guard)):
                return lambda: infra_script_counts(self._repo_root / guard, status)
        missing = Unknown(
            f"testcounts has no reader for a step counted by {step.counted_by!r} "
            f"holding a {type(step.command).__name__}"
        )
        return lambda: missing

    def _junit(self, env: Mapping[str, str]) -> Path:
        """The report every nextest pass writes, as nextest.confirm_report names it under the step's env."""
        return self._repo_root / confirm_report(env)


def open_tally(env: Mapping[str, str], repo_root: Path, journaled: bool) -> TestTally | NoTally:
    """The run's tally when verify's own `env` names the attestation, else a NoTally; `journaled`
    says the run keeps a journal, whose env gives each step its own run_all event file.

    Its counts files go in a fresh `reify-verify-counts.*` dir under TMPDIR;
    when that cannot be made, the run attests nothing, and says so.
    """
    path = env.get(attestation.TEST_COUNTS_ENV)
    if not path:
        return NoTally()
    try:
        scratch = Path(tempfile.mkdtemp(prefix=SCRATCH_PREFIX, dir=env.get("TMPDIR") or "/tmp"))
    except OSError as err:
        emit((f"{WITHHELD}its scratch dir cannot be made: {err}",))
        return NoTally()
    return TestTally(Path(path), scratch, repo_root, journaled)
