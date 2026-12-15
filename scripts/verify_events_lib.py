"""
verify_events_lib.py — decode a C2 verify-event JSON-lines file into its v1
records, counting every other non-empty line (C3 rule 1).

The contract is PRD docs/prds/v0_6/run-all-runner-infra-harness.md §4; the
schema table is tests/infra/README.md "Verify event channel". Stdlib only and
safe under `python3 -I`. Its readers are scripts/verify-ledger.py,
scripts/reify_verify/testcounts.py and tests/infra/verify_events.py, so it
imports nothing from tests/infra. first_run is the one rule for which records
of a step file belong to the run that file was given to.
"""

import json
from dataclasses import dataclass
from pathlib import Path

SCHEMA_VERSION = 1


@dataclass(frozen=True)
class Events:
    records: tuple
    skipped_lines: int

    @property
    def channel_present(self):
        return any(r.get("event") == "run_start" for r in self.records)


def _parse_line(raw):
    try:
        record = json.loads(raw.decode("utf-8", "surrogateescape"))
    except ValueError:
        return None
    if isinstance(record, dict) and type(record.get("v")) is int and record["v"] == SCHEMA_VERSION:
        return record
    return None


def read_events(path):
    """Every v1 record in the file, in order; every other non-empty line is counted."""
    try:
        data = Path(path).read_bytes()
    except FileNotFoundError:
        return Events((), 0)
    records = []
    skipped = 0
    for raw in data.split(b"\n"):
        if not raw:
            continue
        record = _parse_line(raw)
        if record is None:
            skipped += 1
        else:
            records.append(record)
    return Events(tuple(records), skipped)


def first_run(records):
    """The first run_start's own records, through its run_finish; every record without one.

    A step member that runs nested run_all.sh fixtures passes the step file on
    to them, so one file can interleave several runs. Each run's records share
    the pid of its run_start.
    """
    start = next((i for i, r in enumerate(records) if r.get("event") == "run_start"), None)
    if start is None:
        return list(records)
    pid = records[start].get("pid")
    run = []
    for record in records[start:]:
        if record.get("pid") != pid:
            continue
        run.append(record)
        if record.get("event") == "run_finish":
            break
    return run
