#!/usr/bin/env python3
"""
check-merge-verify-cpu-program.py — the read-only before_done predicate of
reify task 5254: is the merge-verify CPU program still paying for itself?

Over a trailing window of reify's own orchestrator events (runs.db), it
measures the median wall-clock minutes of passing merge_verify gates, taken
separately for each named runner and never pooled, and the number of gates
per landed merge (merge_finalized, state done) over every runner. Every runner
in the window is reported; only the named ones decide, and a named runner with
fewer passing gates than the sample floor is an insufficient sample. It also
checks that each offline-lane coverage leg has a recently completed pass. Each
value must stay at or under its threshold. The runners, the sample floor and
the thresholds are required arguments with no defaults: their one home is the
gate's before_done.args, and their basis and the lane mapping are recorded in
docs/notes/human-gates-x8a-conversions.md §"#5254: predicate".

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
OFFLINE_LANE_DIR = Path("data/orchestrator/offline-lane")
GATE_EVENT = "merge_verify"
LANDING_EVENT = "merge_finalized"
LANDED_STATE = "done"

PASSING_GATE_MEDIAN = "passing_gate_median"
GATES_PER_LANDED = "gates_per_landed"

COVERAGE_LANES = (
    ("heavy_and_ignored", "legacy_numeric"),
    ("host_infra", "legacy_infra"),
)
COMPLETED_BY = "exit"

MINUTE_DIGITS = 1
RATIO_DIGITS = 2
HOUR_DIGITS = 1

INSUFFICIENT_SAMPLE = "insufficient_sample"
OVER_LIMIT = "over_limit"
NEVER_RAN = "never_ran"
STALE = "stale"

WINDOW_QUERY = (
    "SELECT id, event_type, data FROM events"
    " WHERE timestamp >= ? AND timestamp <= ? AND event_type IN (?, ?)"
)


class UnreadableInput(Exception):
    """An input store is missing, unreadable, or holds a malformed event."""


@dataclass(frozen=True)
class GateRun:
    runner: str
    passed: bool
    duration_min: float


@dataclass(frozen=True)
class WindowEvents:
    gates: tuple[GateRun, ...]
    landings: int


def _shown(value: float | None, digits: int) -> float | None:
    return None if value is None else round(value, digits)


@dataclass(frozen=True)
class RunnerSample:
    runner: str
    passing: int
    median_min: float | None

    @property
    def shown_median(self) -> float | None:
        return _shown(self.median_min, MINUTE_DIGITS)


@dataclass(frozen=True)
class Check:
    name: str
    ok: bool
    value: float | None
    limit: float
    reason: str | None
    shown_digits: int

    @property
    def shown(self) -> float | None:
        return _shown(self.value, self.shown_digits)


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
    parser = argparse.ArgumentParser(description=__doc__.strip().split("\n\n")[0])
    parser.add_argument("--project-root", type=Path, default=Path("."))
    parser.add_argument("--runs-db", type=Path,
                        help=f"default: <project-root>/{RUNS_DB}")
    parser.add_argument("--now", type=_aware_datetime,
                        default=datetime.now(timezone.utc))
    parser.add_argument("--window-days", type=_positive(int), required=True)
    parser.add_argument("--runner", action="append", required=True, metavar="RUNNER",
                        help="a merge_verify runner comparable to the baseline;"
                             " repeat to name several, each judged on its own")
    parser.add_argument("--min-runner-sample", type=_positive(int), required=True,
                        help="passing gates each named runner needs in the window")
    parser.add_argument("--max-passing-median-min", type=_positive(float),
                        required=True)
    parser.add_argument("--max-gates-per-landed", type=_positive(float),
                        required=True)
    parser.add_argument("--offline-lane-dir", type=Path,
                        help=f"default: <project-root>/{OFFLINE_LANE_DIR}")
    parser.add_argument("--max-coverage-age-days", type=_positive(float),
                        required=True)
    args = parser.parse_args(argv)
    if args.runs_db is None:
        args.runs_db = args.project_root / RUNS_DB
    if args.offline_lane_dir is None:
        args.offline_lane_dir = args.project_root / OFFLINE_LANE_DIR
    args.runner = tuple(dict.fromkeys(args.runner))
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
    runner = data.get("runner")
    passed = data.get("passed")
    duration_ms = data.get("duration_ms")
    if not isinstance(runner, str) or not runner:
        raise UnreadableInput(f"event {event_id}: {GATE_EVENT} lacks a non-empty string 'runner'")
    if not isinstance(passed, bool):
        raise UnreadableInput(f"event {event_id}: {GATE_EVENT} lacks a boolean 'passed'")
    if isinstance(duration_ms, bool) or not isinstance(duration_ms, (int, float)):
        raise UnreadableInput(f"event {event_id}: {GATE_EVENT} lacks a numeric 'duration_ms'")
    return GateRun(runner=runner, passed=passed, duration_min=duration_ms / 60_000)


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


def _completed_at(record_path: Path) -> datetime | None:
    try:
        record = json.loads(record_path.read_text())
    except (OSError, ValueError):
        return None
    detect = record.get("detect") if isinstance(record, dict) else None
    if not isinstance(detect, dict) or detect.get("ended_by") != COMPLETED_BY:
        return None
    try:
        ended_at = datetime.fromisoformat(detect.get("ended_at"))
    except (TypeError, ValueError):
        return None
    return ended_at if ended_at.tzinfo is not None else None


def newest_completed_pass(leg_dir: Path) -> datetime | None:
    ends = [_completed_at(record) for record in leg_dir.glob("*/record.json")]
    return max((end for end in ends if end is not None), default=None)


def ceiling_check(name: str, value: float | None, limit: float, shown_digits: int, *,
                  absent: str = INSUFFICIENT_SAMPLE, over: str = OVER_LIMIT) -> Check:
    if value is None:
        return Check(name, False, None, limit, absent, shown_digits)
    ok = value <= limit
    return Check(name, ok, value, limit, None if ok else over, shown_digits)


def runner_samples(events: WindowEvents, runners: tuple[str, ...]) -> tuple[RunnerSample, ...]:
    samples = []
    for runner in runners:
        minutes = [gate.duration_min for gate in events.gates
                   if gate.passed and gate.runner == runner]
        median = statistics.median(minutes) if minutes else None
        samples.append(RunnerSample(runner, len(minutes), median))
    return tuple(samples)


def passing_median_check(samples: tuple[RunnerSample, ...], floor: int, limit: float) -> Check:
    if any(sample.passing < floor for sample in samples):
        return Check(PASSING_GATE_MEDIAN, False, None, limit, INSUFFICIENT_SAMPLE, MINUTE_DIGITS)
    return ceiling_check(PASSING_GATE_MEDIAN, max(s.median_min for s in samples), limit,
                         MINUTE_DIGITS)


def gates_per_landed_check(events: WindowEvents, limit: float) -> Check:
    ratio = len(events.gates) / events.landings if events.landings else None
    return ceiling_check(GATES_PER_LANDED, ratio, limit, RATIO_DIGITS)


def coverage_checks(lane_root: Path, now: datetime, max_age_days: float) -> list[Check]:
    checks = []
    for name, leg in COVERAGE_LANES:
        newest = newest_completed_pass(lane_root / leg)
        age_h = None if newest is None else (now - newest).total_seconds() / 3600
        checks.append(ceiling_check(name, age_h, max_age_days * 24, HOUR_DIGITS,
                                    absent=NEVER_RAN, over=STALE))
    return checks


def unnamed_runners(events: WindowEvents, named: tuple[str, ...]) -> tuple[str, ...]:
    return tuple(sorted({gate.runner for gate in events.gates} - set(named)))


def report_runners(judged: tuple[RunnerSample, ...], unjudged: tuple[RunnerSample, ...]) -> None:
    for role, samples in (("judged", judged), ("reported only", unjudged)):
        for sample in samples:
            print(f"runner {sample.runner}: {sample.passing} passing gates,"
                  f" median {sample.shown_median} min ({role})", file=sys.stderr)


def report(checks: list[Check]) -> None:
    for check in checks:
        status = "ok" if check.ok else f"FAIL ({check.reason})"
        print(f"{check.name}: {status} value={check.shown} limit={check.limit}",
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
    named = runner_samples(events, args.runner)
    report_runners(named, runner_samples(events, unnamed_runners(events, args.runner)))
    median = passing_median_check(named, args.min_runner_sample, args.max_passing_median_min)
    ratio = gates_per_landed_check(events, args.max_gates_per_landed)
    coverage = coverage_checks(args.offline_lane_dir, args.now, args.max_coverage_age_days)
    checks = [median, ratio, *coverage]
    report(checks)
    failed = [check.name for check in checks if not check.ok]
    emit({
        "verdict": "regression" if failed else "pass",
        "window_days": args.window_days,
        "passing_median_min": {sample.runner: sample.shown_median for sample in named},
        "passing_gates": {sample.runner: sample.passing for sample in named},
        "gates_per_landed": ratio.shown,
        "coverage_age_h": {check.name: check.shown for check in coverage},
        "failed": failed,
    })
    return EXIT_REGRESSION if failed else EXIT_PASS


if __name__ == "__main__":
    sys.exit(main())
