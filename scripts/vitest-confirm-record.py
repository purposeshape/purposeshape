#!/usr/bin/env python3
"""vitest-confirm-record.py — write the gui vitest step's confirm record (task 12227).

Run by the offline plan's gui step right after the gui project, from the repo
root, as `python3 -I -B scripts/vitest-confirm-record.py --step-rc <the
project's exit> --events <stream> --record <record>`. It reduces the event
stream the gui vitest reporter appended, with that exit status, to the record
--confirm-failed reads back, pinned to HEAD's tree. Record schema and rules:
scripts/reify_verify/vitestrecord.py.

Exit 0 when the record is written. Exit 65 when the stream is malformed,
after writing the record of the step's exit with no entries (unreduced), so
a failed step stays a named failure; or when the write fails. Diagnostics go
to stderr only.

-I implies -P, so this file puts its own directory on sys.path to find the
package, as scripts/verify.py does.
"""

import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from reify_verify import vitestrecord  # noqa: E402  (after sys.path manipulation)

PROG = "vitest-confirm-record"
NOT_RECORDED = 65


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog=PROG, description=__doc__.splitlines()[0])
    parser.add_argument("--step-rc", type=int, required=True, help="the gui step's exit status")
    parser.add_argument("--events", type=Path, required=True, help="the reporter's event stream")
    parser.add_argument("--record", type=Path, required=True, help="where the record goes")
    args = parser.parse_args(argv)
    status = 0
    try:
        record = vitestrecord.reduce(vitestrecord.read_events(args.events), args.step_rc)
    except (OSError, ValueError) as err:
        print(
            f"{PROG}: ERROR — {args.events}: {err}; recording the step's exit {args.step_rc} with no entries",
            file=sys.stderr,
        )
        record, status = vitestrecord.unreduced(args.step_rc), NOT_RECORDED
    record = vitestrecord.pin(record, Path.cwd(), os.environ)
    try:
        vitestrecord.write(record, args.record)
    except OSError as err:
        print(f"{PROG}: ERROR — cannot write {args.record}: {err}", file=sys.stderr)
        return NOT_RECORDED
    print(
        f"{PROG}: step exit {record.step_exit}, {len(record.failed)} failed, "
        f"{len(record.unfinished)} unfinished, recorded at {args.record}",
        file=sys.stderr,
    )
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
