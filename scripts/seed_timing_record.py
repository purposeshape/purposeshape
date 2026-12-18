#!/usr/bin/env python3
"""
seed_timing_record.py — the REIFY_SEED_TIMING record: one line per successful
warm-lane seed, giving when the seed and its clone started, how long each took,
the lane, the base gen it was cloned from and the seed mode.

Writer: scripts/seed-warm-lane.sh runs `emit` at the end of every successful
seed and sends the line to its own stderr (task 11508).
Reader: `extract` finds every record anywhere in log text (syslog, journalctl,
a repr'd stderr block) and prints one JSON object per record; how to use it is
in docs/notes/pruned-warm-base-seed-time-2026-12.md §11.

This module is the one home of the record's grammar.
"""

import argparse
import dataclasses
import json
import math
import os
import re
import sys

PREFIX = "REIFY_SEED_TIMING "
SCHEMA = "reify.seed-timing/1"
MODES = ("fresh-checkout", "reset-in-place")
DURATION_DECIMALS = 6
ROUNDING_TOLERANCE_SECS = 1e-6
GEN_BASENAME = re.compile(r".*\.gen\.(\d+)")


class SeedTimingError(ValueError):
    """A record, or the instants it would be built from, breaks the grammar."""


@dataclasses.dataclass(frozen=True)
class SeedTiming:
    started_at: float
    clone_started_at: float
    clone_secs: float
    seed_secs: float
    lane: str
    base: str
    base_gen: int | None
    mode: str

    def __post_init__(self):
        violations = list(_violations(self))
        if violations:
            raise SeedTimingError("seed timing refused: " + "; ".join(violations))

    @classmethod
    def from_instants(cls, started_at, clone_started_at, clone_ended_at, ended_at, lane, base, mode):
        """The record of a seed timed by four instants, with lane and base
        realpath'd as the lane seed stamp records its lane_dir."""
        base = os.path.realpath(base)
        gen = GEN_BASENAME.fullmatch(os.path.basename(base))
        return cls(
            started_at=started_at,
            clone_started_at=clone_started_at,
            clone_secs=round(clone_ended_at - clone_started_at, DURATION_DECIMALS),
            seed_secs=round(ended_at - started_at, DURATION_DECIMALS),
            lane=os.path.realpath(lane),
            base=base,
            base_gen=int(gen.group(1)) if gen else None,
            mode=mode,
        )

    @classmethod
    def from_json(cls, obj):
        if not isinstance(obj, dict):
            raise SeedTimingError(f"record is a JSON {type(obj).__name__}, not an object")
        if obj.get("schema") != SCHEMA:
            raise SeedTimingError(f"schema is {obj.get('schema')!r}, not {SCHEMA!r}")
        expected = {"schema", *FIELDS}
        if set(obj) != expected:
            raise SeedTimingError(f"record keys differ from {SCHEMA}: missing {sorted(expected - set(obj))}, "
                                  f"unexpected {sorted(set(obj) - expected)}")
        return cls(**{name: obj[name] for name in FIELDS})

    def as_json(self):
        return {"schema": SCHEMA, **dataclasses.asdict(self)}

    def render(self):
        return PREFIX + json.dumps(self.as_json())


FIELDS = tuple(field.name for field in dataclasses.fields(SeedTiming))


def _is_finite_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def _violations(record):
    numbers = {name: getattr(record, name) for name in ("started_at", "clone_started_at", "clone_secs", "seed_secs")}
    not_finite = [f"{name}={value!r}" for name, value in numbers.items() if not _is_finite_number(value)]
    if not_finite:
        yield "every instant and duration is a finite number: " + ", ".join(not_finite)
        return
    if record.mode not in MODES:
        yield f"mode is one of {MODES}: mode={record.mode!r}"
    for name in ("clone_secs", "seed_secs"):
        if numbers[name] < 0:
            yield f"{name} >= 0: {name}={numbers[name]!r}"
    if record.clone_started_at < record.started_at:
        yield (f"clone_started_at >= started_at: clone_started_at={record.clone_started_at!r}, "
               f"started_at={record.started_at!r}")
    clone_end = record.clone_started_at + record.clone_secs
    seed_end = record.started_at + record.seed_secs
    if clone_end > seed_end + ROUNDING_TOLERANCE_SECS:
        yield (f"clone_started_at + clone_secs <= started_at + seed_secs (within {ROUNDING_TOLERANCE_SECS} s): "
               f"the clone ends at {clone_end!r}, the seed at {seed_end!r}")
    for name in ("lane", "base"):
        value = getattr(record, name)
        if not (isinstance(value, str) and os.path.isabs(value)):
            yield f"{name} is an absolute path: {name}={value!r}"
    gen = record.base_gen
    if gen is not None and not (isinstance(gen, int) and not isinstance(gen, bool) and gen >= 0):
        yield f"base_gen is null or a non-negative integer: base_gen={gen!r}"


def records_in_line(line):
    """Yield a SeedTiming, or the SeedTimingError refusing it, for every
    occurrence of PREFIX anywhere in `line`; text after a record's JSON
    object is not part of it."""
    decoder = json.JSONDecoder()
    start = line.find(PREFIX)
    while start != -1:
        body = start + len(PREFIX)
        end = body
        try:
            obj, end = decoder.raw_decode(line, body)
            yield SeedTiming.from_json(obj)
        except json.JSONDecodeError as error:
            yield SeedTimingError(f"record JSON does not decode: {error}")
        except SeedTimingError as error:
            yield error
        start = line.find(PREFIX, end)


def _emit(args):
    try:
        record = SeedTiming.from_instants(args.started_at, args.clone_started_at, args.clone_ended_at,
                                          args.ended_at, args.lane, args.base, args.mode)
    except SeedTimingError as error:
        print(f"seed_timing_record.py emit: {error}", file=sys.stderr)
        return 1
    print(record.render())
    return 0


def _sources(paths):
    if not paths:
        yield "<stdin>", sys.stdin.buffer
        return
    for path in paths:
        with open(path, "rb") as stream:
            yield path, stream


def _extract(paths):
    malformed = False
    try:
        for source, stream in _sources(paths):
            for lineno, raw in enumerate(stream, 1):
                for found in records_in_line(raw.decode("utf-8", errors="replace")):
                    if isinstance(found, SeedTimingError):
                        print(f"{source}:{lineno}: {found}", file=sys.stderr)
                        malformed = True
                    else:
                        print(json.dumps(found.as_json()))
    except OSError as error:
        print(f"seed_timing_record.py extract: {error}", file=sys.stderr)
        return 2
    return 1 if malformed else 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="seed_timing_record.py", description=__doc__.split("\n\n")[0].strip())
    commands = parser.add_subparsers(dest="command", required=True)
    emit = commands.add_parser("emit", help="print the record of one seed, timed by four epoch instants")
    for flag in ("--started-at", "--clone-started-at", "--clone-ended-at", "--ended-at"):
        emit.add_argument(flag, type=float, required=True)
    emit.add_argument("--lane", required=True)
    emit.add_argument("--base", required=True)
    emit.add_argument("--mode", choices=MODES, required=True)
    extract = commands.add_parser("extract", help="print every record found in log text as one JSON object per line")
    extract.add_argument("files", nargs="*", metavar="FILE", help="read in order; stdin when none")
    args = parser.parse_args(argv)
    return _emit(args) if args.command == "emit" else _extract(args.files)


if __name__ == "__main__":
    sys.exit(main())
