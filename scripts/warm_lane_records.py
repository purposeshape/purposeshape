#!/usr/bin/env python3
"""
warm_lane_records.py — dark-factory's per-lane records as positional fields,
for scripts/warm-lane-audit.sh.

    python3 -I scripts/warm_lane_records.py <kind> <file>

<kind> names the record:

    lane-state  <worktrees>/.lane-state/<lane>.json  (LaneRecord.to_json)
    plan        <lane>/.task/plan.json               (Plan.to_json)

Output contract (stdout): ONE FIELD PER LINE, read BY POSITION. An empty
field is an empty line, never dropped, so every field keeps its position.

    lane-state  1 state          the raw LaneState value
                2 task_id        '' when null or absent
    plan        1 task_id        '' when null or absent
                2 anchor_id      the anchor entry's id ('' with no anchor)
                3 anchor_commit  the anchor entry's commit ('' with no anchor)

The anchor is the LAST entry whose status is "done" and whose commit is a
non-empty string, walking `prerequisites` and then `steps` by key, never in
document order. A null or empty commit is never an anchor and never an
error, on a done entry too: dark-factory's update_step_status can record
done with commit None.

Type rule: task_id, and every plan entry's id, status and commit, is a
string, null or absent, and null and absent read as ''. Lane-state `state`
is a string. `prerequisites` and `steps` may be absent; present, each is a
list of objects. No emitted field may hold a character below U+0020 or one
UTF-8 cannot encode, so no field can span or split a line.

Exit contract: 0 with the fields. 3 (unparseable) with nothing on stdout
when the file is readable but is not JSON text, is not an object, or breaks
the type rule or the field rule. 4 (unreadable) with nothing on stdout when
the file cannot be opened or read. 2 on a usage error. 3 and 4 also write
one `warm_lane_records.py: <path>: <message>` line on stderr. Any other exit
means the record was never judged: scripts/warm-lane-audit.sh's _read_record
maps it to `reader-unavailable`.

The file is read ONCE, as bytes, so every field describes one snapshot of a
record dark-factory rewrites mid-run. Reading and writing bytes keeps the
host locale out of the result.

Stdlib only: the gate reaches /usr/bin/python3, which has no third-party
packages. So it also runs under -S, as the audit runs it.
"""

from __future__ import annotations

import json
import sys

PROG = "warm_lane_records.py"
EXIT_USAGE = 2
EXIT_UNPARSEABLE = 3
EXIT_UNREADABLE = 4


class Unparseable(Exception):
    """The record was read but does not hold the fields this reader emits."""


def optional_str(obj: dict, key: str) -> str:
    """The one type predicate: a str, or null/absent read as ''."""
    value = obj.get(key)
    if value is None:
        return ""
    if not isinstance(value, str):
        raise Unparseable(f"{key!r} is a {type(value).__name__}, not a string or null")
    return value


def lane_state_fields(doc: dict) -> list[str]:
    state = doc.get("state")
    if not isinstance(state, str):
        raise Unparseable("'state' is not a string")
    return [state, optional_str(doc, "task_id")]


def plan_fields(doc: dict) -> list[str]:
    task_id = optional_str(doc, "task_id")
    anchor_id = anchor_commit = ""
    for key in ("prerequisites", "steps"):
        entries = doc.get(key, [])
        if not isinstance(entries, list):
            raise Unparseable(f"{key!r} is not a list")
        for entry in entries:
            if not isinstance(entry, dict):
                raise Unparseable(f"an entry of {key!r} is not an object")
            entry_id = optional_str(entry, "id")
            status = optional_str(entry, "status")
            commit = optional_str(entry, "commit")
            if status == "done" and commit:
                anchor_id, anchor_commit = entry_id, commit
    return [task_id, anchor_id, anchor_commit]


KINDS = {"lane-state": lane_state_fields, "plan": plan_fields}


def render(fields: list[str]) -> bytes:
    """One field per line, UTF-8; refuses a field that could break a line."""
    for field in fields:
        if any(ord(ch) < 0x20 for ch in field):
            raise Unparseable("a field holds a control character")
    try:
        return ("\n".join(fields) + "\n").encode("utf-8")
    except UnicodeEncodeError as exc:
        raise Unparseable("a field is not encodable as UTF-8") from exc


def _refuse(path: str, message: str, code: int) -> int:
    print(f"{PROG}: {path}: {message}", file=sys.stderr)
    return code


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[1] not in KINDS:
        print(f"usage: {PROG} {{{'|'.join(KINDS)}}} <file>", file=sys.stderr)
        return EXIT_USAGE
    kind, path = argv[1], argv[2]
    try:
        with open(path, "rb") as handle:
            data = handle.read()
    except OSError as exc:
        return _refuse(path, exc.strerror or str(exc), EXIT_UNREADABLE)
    try:
        doc = json.loads(data)
        if not isinstance(doc, dict):
            raise Unparseable("the top level is not a JSON object")
        out = render(KINDS[kind](doc))
    except (ValueError, RecursionError, Unparseable) as exc:
        return _refuse(path, str(exc) or type(exc).__name__, EXIT_UNPARSEABLE)
    sys.stdout.buffer.write(out)
    sys.stdout.buffer.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
