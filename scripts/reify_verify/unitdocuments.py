"""unitdocuments — the typed loaders of the documents dark-factory's test-unit cache hands back (task 12930).

The documents are dark-factory's (plans/verify-result-cache-prd-a8-recorded-runs.md, A8.4); testunits makes the
calls that give them:

- BuildAnswer is begin's and open's answer, df.verify-build/1. It decides what is built, so it refuses a key it does
  not know.
- read_session_counts reads the report a session's close leaves, df.verify-report/1, as SessionCounts: how many tests
  were replayed, would have been, or ran, by class, by Rust pass and by the infra scripts a pattern selects, and the
  tests of each program left out. It feeds counts and decides nothing, so it checks the fields it reads and ignores
  every other: dark-factory changes those without changing the schema's name.

A document that cannot be used is a ValueError naming the field, never another exception, since no fault of the cache
may end a verify. Uncounted stands for the counts where there are none, and says why.
"""

import json
from collections import Counter
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from enum import StrEnum
from fnmatch import fnmatchcase
from pathlib import Path
from types import MappingProxyType

from reify_verify.programs import PassName

BUILD_SCHEMA = "df.verify-build/1"
REPORT_SCHEMA = "df.verify-report/1"
_ANSWER_KEYS = frozenset({"schema", "build", "left_out", "would_leave_out"})


@dataclass(frozen=True)
class BuildAnswer:
    """begin's or open's answer (df.verify-build/1): the programs to build, and those left out with their tests."""

    build: tuple[str, ...]
    left_out: Mapping[str, tuple[str, ...]]

    @classmethod
    def from_json(cls, text: str) -> "BuildAnswer":
        """The answer `text` holds; a ValueError naming the field for anything it does not know."""
        wire = _document(text, "answer", BUILD_SCHEMA)
        odd = sorted(_ANSWER_KEYS ^ set(wire))
        if odd:
            raise ValueError(f"the answer's {odd[0]!r} is {'unknown' if odd[0] in wire else 'missing'}")
        _program_tests(wire, "would_leave_out", "answer")
        return cls(_names(wire["build"], "the answer's 'build'"), _program_tests(wire, "left_out", "answer"))


class UnitClass(StrEnum):
    """What a test unit is: a Rust test, a run_all.sh member or a vitest spec."""

    RUST = "rust"
    INFRA = "infra"
    GUI = "gui"


class Decision(StrEnum):
    """What the cache decided of a unit: replay its recording, run it though that held, or just run it."""

    REPLAY = "replay"
    WOULD_REPLAY = "would_replay"
    RUN = "run"


@dataclass(frozen=True)
class UnitCounts:
    """The tests of one class, of one Rust pass or of some infra scripts: `replayed`, `would_replay` and `ran` add up
    to all of them.

    `replayed` holds every test of a program left out too; `tests_left_out` says how many those are, which no runner
    reported."""

    unit_class: UnitClass
    replayed: int = 0
    would_replay: int = 0
    ran: int = 0
    programs_left_out: int = 0
    tests_left_out: int = 0


@dataclass(frozen=True)
class SessionCounts:
    """What one session's report counts: the classes it names, in UnitClass's order; every Rust pass, zeros for one it
    names nothing of; what was decided of each infra script, by its id; and the tests of each program left out."""

    by_class: tuple[UnitCounts, ...]
    by_pass: Mapping[PassName, UnitCounts]
    infra: Mapping[str, Decision]
    left_out: Mapping[str, frozenset[str]]

    def of_infra(self, pattern: str) -> UnitCounts:
        """The counts of the infra scripts whose ids the fnmatch `pattern` matches; zeros when none does."""
        decisions = (decision for unit, decision in self.infra.items() if fnmatchcase(unit, pattern))
        return _unit_counts(UnitClass.INFRA, decisions, ())


@dataclass(frozen=True)
class Uncounted:
    """A session, or one of its passes, has no counts, and why."""

    reason: str


def read_session_counts(path: Path) -> SessionCounts:
    """The counts of the session report at `path`; an OSError when it cannot be read, a ValueError naming the field
    when it is not complete or cannot be counted."""
    wire = _document(path.read_text(encoding="utf-8"), "report", REPORT_SCHEMA)
    if wire.get("complete") is not True:
        raise ValueError(f"the report is not complete: its 'complete' is {wire.get('complete')!r}")
    left_out = {name: frozenset(tests) for name, tests in _program_tests(wire, "left_out", "report").items()}
    decided = _decisions(wire.get("units"), left_out)
    rust = decided[UnitClass.RUST]
    by_pass = {
        name: _unit_counts(
            UnitClass.RUST,
            (decision for unit, decision in rust.items() if _pass_of(_program_of(unit)) is name),
            (tests for program, tests in left_out.items() if _pass_of(program) is name),
        )
        for name in PassName
    }
    # Only a Rust program is ever left out.
    gone = {each: left_out.values() if each is UnitClass.RUST else () for each in UnitClass}
    named = (each for each in UnitClass if decided[each] or gone[each])
    by_class = tuple(_unit_counts(each, decided[each].values(), gone[each]) for each in named)
    return SessionCounts(by_class, by_pass, MappingProxyType(decided[UnitClass.INFRA]), left_out)


def _decisions(units: object, left_out: Mapping[str, frozenset[str]]) -> dict[UnitClass, dict[str, Decision]]:
    """Each class's units by id, those of the programs left out among them, which are replays whether or not the
    report lists them: so every unit has one decision, and counts once."""
    if not isinstance(units, list):
        raise ValueError("the report's 'units' is no list")
    decided: dict[UnitClass, dict[str, Decision]] = {each: {} for each in UnitClass}
    for entry in units:
        if not isinstance(entry, dict):
            raise ValueError(f"the report's 'units' holds {entry!r}, not a unit")
        name = entry.get("test_unit")
        if not isinstance(name, str) or not name:
            raise ValueError(f"a unit's 'test_unit' is {name!r}, not a name")
        of_class = decided[_member(UnitClass, entry, "class", name)]
        if name in of_class:
            raise ValueError(f"the report's 'units' names {name!r} twice")
        of_class[name] = _member(Decision, entry, "decision", name)
    for program, tests in left_out.items():
        for test in tests:
            name = f"{program}${test}"
            if decided[UnitClass.RUST].setdefault(name, Decision.REPLAY) is not Decision.REPLAY:
                raise ValueError(f"the report's 'units' says {name!r} ran, and its 'left_out' that it was not built")
    return decided


def _unit_counts(
    unit_class: UnitClass, decisions: Iterable[Decision], left_out: Iterable[frozenset[str]]
) -> UnitCounts:
    made, left = Counter(decisions), tuple(left_out)
    return UnitCounts(
        unit_class,
        replayed=made[Decision.REPLAY],
        would_replay=made[Decision.WOULD_REPLAY],
        ran=made[Decision.RUN],
        programs_left_out=len(left),
        tests_left_out=sum(map(len, left)),
    )


def _program_of(unit: str) -> str:
    """The program of a Rust unit, `<program>$<test>`."""
    program, _, test = unit.partition("$")
    if not test:
        raise ValueError(f"the report's 'units' names {unit!r}, which is no test of a program")
    return program


def _pass_of(program: str) -> PassName:
    """The pass of a program, `<binary id>@<pass>`."""
    try:
        return PassName(program.rpartition("@")[2])
    except ValueError:
        raise ValueError(f"the report names {program!r}, which is of no Rust pass") from None


def _document(text: str, document: str, schema: str) -> dict:
    """The object `text` holds, of this `schema`; `document` is what the messages call it."""
    try:
        wire = json.loads(text)
    except ValueError as error:
        raise ValueError(f"the {document} is no JSON: {error}") from None
    if not isinstance(wire, dict):
        raise ValueError(f"the {document} is no JSON object")
    if wire.get("schema") != schema:
        raise ValueError(f"the {document}'s schema is {wire.get('schema')!r}, not {schema!r}")
    return wire


def _member(kind: type[StrEnum], entry: Mapping, field: str, unit: str):
    try:
        return kind(entry.get(field))
    except ValueError:
        raise ValueError(f"unit {unit!r} has the {field} {entry.get(field)!r}, none of {', '.join(kind)}") from None


def _names(value: object, field: str) -> tuple[str, ...]:
    if not isinstance(value, list) or not all(isinstance(name, str) and name for name in value):
        raise ValueError(f"{field} is no list of names")
    return tuple(value)


def _program_tests(wire: Mapping, field: str, document: str) -> dict[str, tuple[str, ...]]:
    """The programs `wire`'s `field` names, each with its tests."""
    where, entries = f"the {document}'s {field!r}", wire.get(field)
    if not isinstance(entries, list):
        raise ValueError(f"{where} is no list")
    found = {}
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != {"program", "tests"} or not isinstance(entry["program"], str):
            raise ValueError(f"{where} holds {entry!r}, not a program with its tests")
        found[entry["program"]] = _names(entry["tests"], where)
    return found
