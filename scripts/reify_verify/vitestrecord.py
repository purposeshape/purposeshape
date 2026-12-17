"""vitestrecord — the gui vitest step's confirm record: its writer and its reader (task 12227).

In a run that records for --confirm-failed (the offline role), the gui vitest
reporter gui/vitest-confirm-failed-reporter.ts appends one JSON event line per
hook to an event stream (that file's docblock is the event-line schema's
home). After the step, scripts/vitest-confirm-record.py reduces the stream,
with the step's exit status, to this record and writes it at the
REIFY_VERIFY_CONFIRM_RECORD_GUI path. The confirm (confirm.py) reads it back
(read), reruns its modules (rerun_specs), matches the rerun's own record
against it on (module, test) pairs (still_failing), and prints what still
fails (wire_id).

The record is one JSON object; this docstring is its schema's home:

    {"v": 1,
     "tree_oid": <HEAD's tree when recorded, or "" when git could not say>,
     "timestamp": <UTC ISO-8601>,
     "step_exit": <the gui step's exit status>,
     "run_ended": <whether the last vitest run in the stream reached its end>,
     "failed": [{"module": <module>, "test": <full name> | null}, ...],
     "unfinished": [{"module": <module>, "test": <full name> | null}, ...]}

<module> is relative to the gui root, as the reporter writes it; a null test
names the module as a whole. Entries are sorted. They come from the LAST run
in the stream, because scripts/gui-vitest-run.sh may re-run after a
classified RPC flake:

- step_exit 0: no entries, whatever the stream says, so a retried-and-passed
  flake is never recorded;
- otherwise `failed` holds every test that ended 'failed', and every module
  that ended 'failed' with no failed test of its own (an import or hook
  failure), at module level;
- `unfinished` is filled only when that run has no run_end (a wall kill ended
  vitest): every test started and not ended, and every module started and not
  ended that has no entry already, at module level.

A non-zero step_exit with no entries (npm ci or typecheck failed, or a kill
before vitest started a module) is still a named failure, never "nothing
failed": the confirm refuses it, naming the step and its exit.

A kill mid-append leaves an unparseable final line, which the reduction
ignores; a malformed line anywhere before it is an error, and the recorder
then writes the record of `unreduced`: the step's exit with no entries, the
same named failure.
"""

import dataclasses
import json
import os
import tempfile
from collections.abc import Mapping
from datetime import datetime, timezone
from pathlib import Path

from reify_verify import gitcall

VERSION = 1


@dataclasses.dataclass(frozen=True)
class Entry:
    """One recorded failure: a test of a module, or the module as a whole (test None)."""

    module: str
    test: str | None

    def sort_key(self) -> tuple[str, bool, str]:
        return (self.module, self.test is not None, self.test or "")


@dataclasses.dataclass(frozen=True)
class GuiRecord:
    """The record; reduce leaves tree_oid and timestamp empty, pin fills them."""

    tree_oid: str
    timestamp: str
    step_exit: int
    run_ended: bool
    failed: tuple[Entry, ...]
    unfinished: tuple[Entry, ...]

    @property
    def entries(self) -> tuple[Entry, ...]:
        return self.failed + self.unfinished


# Each event's required fields and their types; a field may carry more than one.
_STR = (str,)
_INT = (int,)
EVENT_FIELDS: Mapping[str, Mapping[str, tuple[type, ...]]] = {
    "run_start": {},
    "module_start": {"module": _STR},
    "test_start": {"module": _STR, "test": _STR},
    "test_end": {"module": _STR, "test": _STR, "state": _STR},
    "module_end": {"module": _STR, "state": _STR, "errors": _INT},
    "run_end": {"reason": (str, type(None)), "unhandled_errors": _INT},
}


def _typed(value, types: tuple[type, ...]) -> bool:
    # bool is an int to isinstance; no field of the stream or record is both.
    return any(type(value) is kind for kind in types)


def _event_problem(event) -> str:
    """Why `event` is not a confirm event, or '' when it is one."""
    if not isinstance(event, dict):
        return "not a JSON object"
    if event.get("v") != VERSION:
        return f"version {event.get('v')!r}, not {VERSION}"
    fields = EVENT_FIELDS.get(event.get("event"))
    if fields is None:
        return f"unknown event {event.get('event')!r}"
    for name, types in fields.items():
        if name not in event or not _typed(event[name], types):
            return f"field {name!r} missing or of the wrong type"
    return ""


def parse_events(events_text: str) -> list[dict]:
    """The stream's events in order; an unparseable FINAL line is dropped, any other bad line raises ValueError."""
    lines = events_text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    events = []
    for number, line in enumerate(lines, start=1):
        try:
            event = json.loads(line)
        except ValueError as err:
            if number == len(lines):
                break
            raise ValueError(f"line {number} is not JSON: {line!r} ({err})") from None
        problem = _event_problem(event)
        if problem:
            raise ValueError(f"line {number} is not a confirm event: {line!r} ({problem})")
        events.append(event)
    return events


def _sorted(entries) -> tuple[Entry, ...]:
    return tuple(sorted(set(entries), key=Entry.sort_key))


def reduce(events_text: str, step_exit: int) -> GuiRecord:
    """The unpinned record of the stream's last run and the step's exit status (rules: the module docstring)."""
    events = parse_events(events_text)
    starts = [index for index, event in enumerate(events) if event["event"] == "run_start"]
    run = events[starts[-1]:] if starts else events
    run_ended = any(event["event"] == "run_end" for event in run)
    if step_exit == 0:
        return GuiRecord("", "", step_exit, run_ended, (), ())

    def of(kind: str, **match) -> list[dict]:
        return [e for e in run if e["event"] == kind and all(e[k] == v for k, v in match.items())]

    failed_tests = [Entry(e["module"], e["test"]) for e in of("test_end", state="failed")]
    with_failed_test = {entry.module for entry in failed_tests}
    failed_modules = [
        Entry(e["module"], None) for e in of("module_end", state="failed")
        if e["module"] not in with_failed_test
    ]
    failed = _sorted(failed_tests + failed_modules)

    unfinished: tuple[Entry, ...] = ()
    if not run_ended:
        ended = {(e["module"], e["test"]) for e in of("test_end")}
        in_flight = [
            Entry(e["module"], e["test"]) for e in of("test_start")
            if (e["module"], e["test"]) not in ended
        ]
        ended_modules = {e["module"] for e in of("module_end")}
        named = {entry.module for entry in failed + tuple(in_flight)}
        unstarted = [
            Entry(e["module"], None) for e in of("module_start")
            if e["module"] not in ended_modules and e["module"] not in named
        ]
        unfinished = _sorted(in_flight + unstarted)
    return GuiRecord("", "", step_exit, run_ended, failed, unfinished)


def unreduced(step_exit: int) -> GuiRecord:
    """The unpinned record of a stream that could not be reduced: the step's exit and no entries.

    A failed step stays a named failure the confirm refuses, never "nothing failed".
    """
    return GuiRecord("", "", step_exit, False, (), ())


def read_events(path: Path) -> str:
    """The stream's text, or '' when the reporter never wrote one (the step died before vitest)."""
    try:
        return path.read_text(encoding="utf-8", errors="surrogateescape")
    except FileNotFoundError:
        return ""


def pin(record: GuiRecord, repo_root: Path, env: Mapping[str, str]) -> GuiRecord:
    """The record pinned to HEAD's tree at repo_root ('' when git cannot say, which no tree matches) and now."""
    found = gitcall.run(repo_root, env, "rev-parse", "HEAD:")
    tree_oid = found.stdout.strip() if found.returncode == 0 else ""
    timestamp = datetime.now(timezone.utc).isoformat(timespec="seconds")
    return dataclasses.replace(record, tree_oid=tree_oid, timestamp=timestamp)


def _entry_data(entry: Entry) -> dict:
    return {"module": entry.module, "test": entry.test}


def to_data(record: GuiRecord) -> dict:
    return {
        "v": VERSION,
        "tree_oid": record.tree_oid,
        "timestamp": record.timestamp,
        "step_exit": record.step_exit,
        "run_ended": record.run_ended,
        "failed": [_entry_data(entry) for entry in record.failed],
        "unfinished": [_entry_data(entry) for entry in record.unfinished],
    }


def write(record: GuiRecord, path: Path) -> None:
    """Write the record at `path` whole, creating its directory: a reader sees the old file or the new one."""
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(to_data(record), indent=1) + "\n"
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise


def _entries_of(data: dict, field: str, path: Path) -> tuple[Entry, ...]:
    items = data[field]
    if not isinstance(items, list):
        raise ValueError(f"{path}: field {field!r} is not a list")
    entries = []
    for item in items:
        if (
            not isinstance(item, dict)
            or not _typed(item.get("module"), _STR)
            or not _typed(item.get("test"), (str, type(None)))
        ):
            raise ValueError(f"{path}: field {field!r} holds an entry that is not {{module, test}}: {item!r}")
        entries.append(Entry(item["module"], item["test"]))
    return tuple(entries)


RECORD_FIELDS: Mapping[str, tuple[type, ...]] = {
    "tree_oid": _STR,
    "timestamp": _STR,
    "step_exit": _INT,
    "run_ended": (bool,),
    "failed": (list,),
    "unfinished": (list,),
}


def read(path: Path) -> GuiRecord | None:
    """The record at `path`, or None when there is none; ValueError naming the path and field when malformed."""
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return None
    except (OSError, UnicodeDecodeError) as err:
        raise ValueError(f"{path}: cannot read the gui confirm record ({err})") from None
    try:
        data = json.loads(text)
    except ValueError as err:
        raise ValueError(f"{path}: the gui confirm record is not JSON ({err})") from None
    if not isinstance(data, dict):
        raise ValueError(f"{path}: the gui confirm record is not a JSON object")
    if data.get("v") != VERSION:
        raise ValueError(f"{path}: field 'v' is {data.get('v')!r}, not {VERSION}")
    for name, types in RECORD_FIELDS.items():
        if name not in data or not _typed(data[name], types):
            raise ValueError(f"{path}: field {name!r} missing or of the wrong type")
    return GuiRecord(
        tree_oid=data["tree_oid"],
        timestamp=data["timestamp"],
        step_exit=data["step_exit"],
        run_ended=data["run_ended"],
        failed=_entries_of(data, "failed", path),
        unfinished=_entries_of(data, "unfinished", path),
    )


def wire_id(entry: Entry) -> str:
    """The entry as the confirm prints it: `gui/<module> > <test>`, or `gui/<module>` for a module-level entry.

    CR and LF fold to a space, since the caller reads every line as one id.
    """
    text = f"gui/{entry.module}" if entry.test is None else f"gui/{entry.module} > {entry.test}"
    return text.replace("\r", " ").replace("\n", " ")


def rerun_specs(record: GuiRecord) -> tuple[str, ...]:
    """The modules a confirm reruns: those of every failed and unfinished entry, sorted and unique."""
    return tuple(sorted({entry.module for entry in record.entries}))


def still_failing(recorded: GuiRecord, rerun: GuiRecord) -> tuple[Entry, ...]:
    """The recorded entries the rerun still fails, matched on (module, test), never on wire text.

    A test entry still fails when the rerun's failed or unfinished entries hold the same pair, or
    name its module at module level; a module-level entry still fails when the rerun names anything
    in that module.
    """
    pairs = set(rerun.entries)
    named = {entry.module for entry in rerun.entries}
    whole = {entry.module for entry in rerun.entries if entry.test is None}
    return _sorted(
        entry
        for entry in recorded.entries
        if (entry.module in named if entry.test is None else entry in pairs or entry.module in whole)
    )
