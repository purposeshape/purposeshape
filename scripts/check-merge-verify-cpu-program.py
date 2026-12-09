#!/usr/bin/env python3
"""
check-merge-verify-cpu-program.py — the read-only before_done predicate of
reify task 5254: is the merge-verify CPU program still paying for itself?

Over a trailing window of reify's own orchestrator events (runs.db), it
measures the median wall-clock minutes of passing merge_verify gates and the
number of gates per landed merge (merge_finalized, state done). Each must stay
at or under its threshold. The thresholds are required arguments with no
defaults: their one home is the gate's before_done.args, and their basis is
recorded in docs/notes/human-gates-x8a-conversions.md §"#5254: predicate".

Exit codes: 0 every check holds; 1 a check failed or had no sample to judge;
2 unreadable input or a usage error. Detail lines go to stderr; the final
stdout line is one compact JSON verdict of at most 400 chars.
"""

import argparse
import contextlib
import json
import sqlite3
import statistics
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path

EXIT_PASS = 0
EXIT_REGRESSION = 1
EXIT_UNREADABLE = 2

RUNS_DB = Path("data/orchestrator/runs.db")
GATE_EVENT = "merge_verify"
LANDING_EVENT = "merge_finalized"
LANDED_STATE = "done"

PASSING_GATE_MEDIAN = "passing_gate_median"
GATES_PER_LANDED = "gates_per_landed"

INSUFFICIENT_SAMPLE = "insufficient_sample"
OVER_LIMIT = "over_limit"

WINDOW_QUERY = (
    "SELECT id, event_type, data FROM events"
    " WHERE timestamp >= ? AND timestamp <= ? AND event_type IN (?, ?)"
)


class UnreadableInput(Exception):
    """An input store is missing, unreadable, or holds a malformed event."""


@dataclass(frozen=True)
class GateRun:
    passed: bool
    duration_min: float


@dataclass(frozen=True)
class WindowEvents:
    gates: tuple[GateRun, ...]
    landings: int


@dataclass(frozen=True)
class Check:
    name: str
    ok: bool
    value: float | None
    limit: float
    reason: str | None


def _aware_datetime(text: str) -> datetime:
    try:
        moment = datetime.fromisoformat(text)
    except ValueError as err:
        raise argparse.ArgumentTypeError(f"not an ISO-8601 datetime: {text!r}") from err
    if moment.tzinfo is None:
        raise argparse.ArgumentTypeError(f"datetime needs a UTC offset: {text!r}")
    return moment.astimezone(timezone.utc)


def _positive(convert):
    def parse(text: str):
        value = convert(text)
        if value <= 0:
            raise argparse.ArgumentTypeError(f"must be positive: {text!r}")
        return value
    parse.__name__ = convert.__name__
    return parse


def parse_args(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.strip().splitlines()[0])
    parser.add_argument("--project-root", type=Path, default=Path("."))
    parser.add_argument("--runs-db", type=Path,
                        help=f"default: <project-root>/{RUNS_DB}")
    parser.add_argument("--now", type=_aware_datetime,
                        default=datetime.now(timezone.utc))
    parser.add_argument("--window-days", type=_positive(int), required=True)
    parser.add_argument("--max-passing-median-min", type=_positive(float),
                        required=True)
    parser.add_argument("--max-gates-per-landed", type=_positive(float),
                        required=True)
    args = parser.parse_args(argv)
    if args.runs_db is None:
        args.runs_db = args.project_root / RUNS_DB
    return args


def _event_data(event_id: int, raw: str) -> dict:
    try:
        data = json.loads(raw)
    except (TypeError, json.JSONDecodeError) as err:
        raise UnreadableInput(f"event {event_id}: data is not JSON") from err
    if not isinstance(data, dict):
        raise UnreadableInput(f"event {event_id}: data is not a JSON object")
    return data


def _gate_run(event_id: int, data: dict) -> GateRun:
    passed = data.get("passed")
    duration_ms = data.get("duration_ms")
    if not isinstance(passed, bool):
        raise UnreadableInput(f"event {event_id}: {GATE_EVENT} lacks a boolean 'passed'")
    if isinstance(duration_ms, bool) or not isinstance(duration_ms, (int, float)):
        raise UnreadableInput(f"event {event_id}: {GATE_EVENT} lacks a numeric 'duration_ms'")
    return GateRun(passed=passed, duration_min=duration_ms / 60_000)


def _landed(event_id: int, data: dict) -> bool:
    state = data.get("state")
    if not isinstance(state, str):
        raise UnreadableInput(f"event {event_id}: {LANDING_EVENT} lacks a string 'state'")
    return state == LANDED_STATE


def read_window(runs_db: Path, since: datetime, until: datetime) -> WindowEvents:
    if not runs_db.is_file():
        raise UnreadableInput(f"{runs_db}: no such file")
    uri = f"{runs_db.resolve().as_uri()}?mode=ro"
    params = (since.isoformat(), until.isoformat(), GATE_EVENT, LANDING_EVENT)
    try:
        with contextlib.closing(sqlite3.connect(uri, uri=True)) as conn:
            rows = conn.execute(WINDOW_QUERY, params).fetchall()
    except sqlite3.Error as err:
        raise UnreadableInput(f"{runs_db}: {err}") from err
    gates = []
    landings = 0
    for event_id, event_type, raw in rows:
        data = _event_data(event_id, raw)
        if event_type == GATE_EVENT:
            gates.append(_gate_run(event_id, data))
        elif _landed(event_id, data):
            landings += 1
    return WindowEvents(gates=tuple(gates), landings=landings)


def ceiling_check(name: str, value: float | None, limit: float) -> Check:
    if value is None:
        return Check(name, False, None, limit, INSUFFICIENT_SAMPLE)
    ok = value <= limit
    return Check(name, ok, value, limit, None if ok else OVER_LIMIT)


def passing_median_check(events: WindowEvents, limit: float) -> Check:
    minutes = [gate.duration_min for gate in events.gates if gate.passed]
    median = round(statistics.median(minutes), 1) if minutes else None
    return ceiling_check(PASSING_GATE_MEDIAN, median, limit)


def gates_per_landed_check(events: WindowEvents, limit: float) -> Check:
    ratio = round(len(events.gates) / events.landings, 2) if events.landings else None
    return ceiling_check(GATES_PER_LANDED, ratio, limit)


def report(checks: list[Check]) -> None:
    for check in checks:
        status = "ok" if check.ok else f"FAIL ({check.reason})"
        print(f"{check.name}: {status} value={check.value} limit={check.limit}",
              file=sys.stderr)
    sys.stderr.flush()


def emit(verdict: dict) -> None:
    print(json.dumps(verdict, separators=(",", ":")))


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    since = args.now - timedelta(days=args.window_days)
    try:
        events = read_window(args.runs_db, since, args.now)
    except UnreadableInput as err:
        print(f"unreadable input: {err}", file=sys.stderr)
        sys.stderr.flush()
        emit({"verdict": "unreadable", "window_days": args.window_days})
        return EXIT_UNREADABLE
    print(f"window {since.isoformat()} .. {args.now.isoformat()}: "
          f"{len(events.gates)} gates, {events.landings} landings", file=sys.stderr)
    median = passing_median_check(events, args.max_passing_median_min)
    ratio = gates_per_landed_check(events, args.max_gates_per_landed)
    checks = [median, ratio]
    report(checks)
    failed = [check.name for check in checks if not check.ok]
    emit({
        "verdict": "regression" if failed else "pass",
        "window_days": args.window_days,
        "passing_median_min": median.value,
        "gates_per_landed": ratio.value,
        "failed": failed,
    })
    return EXIT_REGRESSION if failed else EXIT_PASS


if __name__ == "__main__":
    sys.exit(main())
