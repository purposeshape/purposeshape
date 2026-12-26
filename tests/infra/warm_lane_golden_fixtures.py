#!/usr/bin/env python3
"""Golden-derived warm-lane records for tests/infra/test_warm_lane_audit.sh (task 8709).

tests/infra/fixtures/warm_lane_golden/ holds dark-factory's golden records,
vendored byte for byte (see PROVENANCE.md there). Where the audit suite uses
those bytes unmodified, it copies them and never passes them through this
builder. Every other plan or lane-state fixture it needs is DERIVED here: the
golden is loaded, only field VALUES are substituted, and the record is
rendered in a named shape with the json module. Substituting values keeps the
derived key set the producer's, including keys the audit never reads. The
rendered layout is this builder's, not the producer's, and no consumer may
depend on it.

    python3 -I tests/infra/warm_lane_golden_fixtures.py plan \\
        <golden-plan.json> <shape> <task_id> [<array>:<id>:<status>:<commit>]...

  The golden plan with the top-level task_id substituted. `prerequisites` and
  `steps` are rebuilt with one entry per SPEC, in SPEC order. Each entry is a
  copy of the FIRST golden entry of its array with id, status and commit
  substituted. <array> is `prereq` or `step`. An empty <commit> becomes null.
  An array that no SPEC names is []. <shape> is one of:
      indented      json.dumps(indent=2)
      compact       json.dumps(separators=(',', ':')), no whitespace at all
      commit-first  indented, with each entry's commit key moved first
      steps-first   indented, with the top-level steps key moved first

    python3 -I tests/infra/warm_lane_golden_fixtures.py lane-state \\
        <golden-lane-state.json> <shape> <state> [task_id] [branch]

  The golden lane-state record with state, task_id and branch substituted. An
  omitted or empty task_id or branch becomes null. <shape> is indented or
  compact.

    python3 -I tests/infra/warm_lane_golden_fixtures.py lane-states <golden-lane-states.json>

  The golden's LaneState values, one per line, in file order. An empty list
  prints nothing. The suite splits each value into an L_CASES row on `:`, so
  a top level that is not a list, a value that is not a non-empty string, a
  value holding `:` or a character below U+0020, and a duplicate value each
  exit 1, naming the file and the value.

The plan and lane-state modes write the record to stdout, with no trailing
newline.

THE INVARIANT: substitute only keys the golden already carries. A golden that
lacks a substituted key, an empty template array, an unknown shape, or a
malformed SPEC each exits 1. The message names the golden path and the
offending key or value, and points at PROVENANCE.md. So a field that
dark-factory renames turns the suite red when the fixture is built, instead of
being re-added here under its old name. A usage error exits 2. The suite calls
this builder as a plain command, so a failure aborts it under `set -e`.
tests/infra/test_warm_lane_golden_fixtures.py drives each refusal.

Stdlib only. The file is not named test_*, so no runner discovers it as a test.
"""

import copy
import json
import sys

PROG = "warm_lane_golden_fixtures.py"
PROVENANCE = "tests/infra/fixtures/warm_lane_golden/PROVENANCE.md"
EXIT_FIXTURE = 1
EXIT_USAGE = 2

ARRAYS = {"prereq": "prerequisites", "step": "steps"}
PLAN_SHAPES = ("indented", "compact", "commit-first", "steps-first")
LANE_STATE_SHAPES = ("indented", "compact")


class FixtureError(Exception):
    """The fixture cannot be derived from the golden; the calling suite must fail."""


def _load(path):
    try:
        with open(path, "rb") as handle:
            doc = json.loads(handle.read())
    except OSError as exc:
        raise FixtureError(f"cannot read the golden: {exc.strerror or exc}") from exc
    except ValueError as exc:
        raise FixtureError(f"the golden is not JSON: {exc}") from exc
    return doc


def _require(obj, key, where):
    if not isinstance(obj, dict) or key not in obj:
        raise FixtureError(f"{where} carries no {key!r} key to substitute")


def _check_shape(shape, allowed):
    if shape not in allowed:
        raise FixtureError(f"unknown shape {shape!r} (one of: {', '.join(allowed)})")


def _render(doc, shape):
    if shape == "compact":
        return json.dumps(doc, separators=(",", ":"))
    return json.dumps(doc, indent=2)


def _spec(spec):
    parts = spec.split(":", 3)
    if len(parts) != 4:
        raise FixtureError(f"malformed SPEC {spec!r}: want <array>:<id>:<status>:<commit>")
    array, entry_id, status, commit = parts
    if array not in ARRAYS:
        raise FixtureError(f"malformed SPEC {spec!r}: <array> {array!r} is not one of {sorted(ARRAYS)}")
    if not entry_id or not status:
        raise FixtureError(f"malformed SPEC {spec!r}: <id> and <status> must be non-empty")
    return ARRAYS[array], entry_id, status, commit or None


def plan(golden_path, shape, task_id, specs):
    doc = _load(golden_path)
    if not isinstance(doc, dict):
        raise FixtureError("the golden plan's top level is not an object")
    _check_shape(shape, PLAN_SHAPES)
    _require(doc, "task_id", "the golden plan")
    templates = {}
    for key in ARRAYS.values():
        _require(doc, key, "the golden plan")
        entries = doc[key]
        if not isinstance(entries, list) or not entries:
            raise FixtureError(f"the golden plan's {key!r} is not a non-empty list to take a template from")
        template = entries[0]
        for field in ("id", "status", "commit"):
            _require(template, field, f"the golden plan's first {key!r} entry")
        templates[key] = template
    parsed = [_spec(spec) for spec in specs]

    doc["task_id"] = task_id
    for key, template in templates.items():
        rebuilt = []
        for array, entry_id, status, commit in parsed:
            if array != key:
                continue
            entry = copy.deepcopy(template)
            entry["id"], entry["status"], entry["commit"] = entry_id, status, commit
            if shape == "commit-first":
                entry = {"commit": entry["commit"], **{k: v for k, v in entry.items() if k != "commit"}}
            rebuilt.append(entry)
        doc[key] = rebuilt
    if shape == "steps-first":
        doc = {"steps": doc["steps"], **{k: v for k, v in doc.items() if k != "steps"}}
    return _render(doc, shape)


def lane_state(golden_path, shape, state, task_id="", branch=""):
    doc = _load(golden_path)
    if not isinstance(doc, dict):
        raise FixtureError("the golden lane-state record's top level is not an object")
    _check_shape(shape, LANE_STATE_SHAPES)
    for field in ("state", "task_id", "branch"):
        _require(doc, field, "the golden lane-state record")
    if not state:
        raise FixtureError("the <state> value is empty")
    doc["state"] = state
    doc["task_id"] = task_id or None
    doc["branch"] = branch or None
    return _render(doc, shape)


def lane_states(golden_path):
    doc = _load(golden_path)
    if not isinstance(doc, list):
        raise FixtureError("the golden LaneState list's top level is not a list")
    seen = set()
    for value in doc:
        if not isinstance(value, str) or not value:
            raise FixtureError(f"LaneState value {value!r} is not a non-empty string")
        if ":" in value or any(ord(ch) < 0x20 for ch in value):
            raise FixtureError(f"LaneState value {value!r} holds ':' or a control character")
        if value in seen:
            raise FixtureError(f"LaneState value {value!r} is listed twice")
        seen.add(value)
    return "".join(value + "\n" for value in doc)


def _usage():
    print(
        f"usage: {PROG} plan <golden-plan.json> <shape> <task_id> [<array>:<id>:<status>:<commit>]...\n"
        f"       {PROG} lane-state <golden-lane-state.json> <shape> <state> [task_id] [branch]\n"
        f"       {PROG} lane-states <golden-lane-states.json>",
        file=sys.stderr,
    )
    return EXIT_USAGE


def main(argv):
    if len(argv) < 2:
        return _usage()
    mode, args = argv[1], argv[2:]
    if mode == "plan" and len(args) >= 3:
        golden = args[0]
        build = lambda: plan(args[0], args[1], args[2], args[3:])
    elif mode == "lane-state" and 3 <= len(args) <= 5:
        golden = args[0]
        build = lambda: lane_state(*args)
    elif mode == "lane-states" and len(args) == 1:
        golden = args[0]
        build = lambda: lane_states(args[0])
    else:
        return _usage()
    try:
        out = build()
    except FixtureError as exc:
        print(f"{PROG}: {golden}: {exc} (see {PROVENANCE})", file=sys.stderr)
        return EXIT_FIXTURE
    sys.stdout.write(out)
    sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
