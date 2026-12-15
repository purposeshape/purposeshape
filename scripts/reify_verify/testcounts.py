"""testcounts — how many tests a verify run selected and reported, for the test-count attestation.

One reader per plan.CountedBy, each a function of files and the step's exit
status that returns attestation.TestCounts, or Unknown naming why it cannot
count; no reader raises:

- NEXTEST_JUNIT: the <testcase> elements of the pass's own JUnit report,
  vouched for as the whole selection by the pass's exit 0 (nextest_counts).
- VITEST_REPORT: the lines the gui reporter (gui/vitest-test-counts-reporter.ts,
  the line schema's home) appends, one per vitest run (vitest_counts).
- RUN_ALL_EVENTS: run_all.sh's own C2 event records (run_all_counts).
- INFRA_LEAF_GLOB: the regular files a selective leaf's glob matches
  (infra_leaf_counts).
- INFRA_SCRIPT: the static test check, one member when its guard file exists
  (infra_script_counts).

Why each counts as it does: docs/notes/verify-pipeline-design.md, "Test-count
attestation".
"""

import glob
import json
import xml.etree.ElementTree as ElementTree
from dataclasses import dataclass
from pathlib import Path

from verify_events_lib import first_run, read_events

from reify_verify.attestation import TestCounts


@dataclass(frozen=True)
class Unknown:
    """A step's tests cannot be counted, and why."""

    reason: str


Reading = TestCounts | Unknown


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
        return Unknown(f"the JUnit report {report} cannot be read: {err}")
    return TestCounts(cases, cases)


def run_all_counts(events: Path) -> Reading:
    """The run_all.sh pool: its first run's discovered members, and the distinct members that finished.

    A member-subset SKIP is a finish too.
    """
    run = first_run(list(read_events(events).records))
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
    """The gui vitest runs: each module's latest entry, summed; Unknown when any module was last left uncollected."""
    try:
        lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    except (OSError, UnicodeDecodeError) as err:
        return Unknown(f"the vitest counts file {path} cannot be read: {err}")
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
        return Unknown(f"the selective leaf {pattern} cannot be expanded: {err}")
    return _green(members, status, f"the selective leaf {pattern}")


def infra_script_counts(guard: Path, status: int) -> Reading:
    """The static test check: one member when its guard file is a regular file, else none."""
    try:
        members = int(guard.is_file())
    except OSError as err:
        return Unknown(f"the guard {guard} cannot be read: {err}")
    return _green(members, status, f"the check {guard}")
