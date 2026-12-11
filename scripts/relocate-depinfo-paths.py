#!/usr/bin/env python3
"""
relocate-depinfo-paths.py — rewrite the input paths a CoW-seeded lane's cargo
dep-info records name under the base's build root, so they name the same
files under the lane (task 10167; PRD §9.5 inv.15 states the invariant).

RULE: after a seed, no dep-info record under the lane's target names an input
under the foreign build root. Each such path becomes the same path under the
lane, and the record keeps its mtime: cargo compares every input against the
record's own mtime, so a record rewritten at seed time would read newer than
the sources the seed delta-touched and hide them.

WHY: cargo stores an input outside the unit's package (an include_str! of
examples/, another crate's file, the root Cargo.toml clippy tracks) as an
absolute, non-canonical path. In a clone of _merge-verify's target that path
names _merge-verify's copy, so a lane edit to it goes unseen and
_merge-verify's churn dirties the unit in every lane.

WHY NOT A TEXT REWRITE: every path carries a u32 length prefix, and the two
roots differ in length, so a byte substitution corrupts the record.

ENCODING: cargo 1.96's, the only one accepted; see scripts/cargo_depinfo.py.

NOT TOUCHED: the env section (cargo compares it with the build's environment,
not the filesystem); deps/*.d makefile depfiles, which cargo's freshness check
never reads; fingerprint JSON. Only a path that starts with `<foreign>/`
changes, so a sibling root such as `<foreign>-2` does not match.

FAILS CLOSED: a read, write or unlink failure exits 1. A record that names
the foreign root but does not decode (unknown header or version, truncation, a
bad tag, trailing bytes) is deleted, so cargo rebuilds that one unit: cold,
never judged against the foreign root. A record that does not name the root is
never decoded, so it is left as it is.

WARNS, without failing, when records exist but none names FOREIGN: either the
stamp and the paths cargo recorded disagree (one reached through a symlink,
say), so every unit stays judged against the foreign root, or the target
records no out-of-package input.

Usage: relocate-depinfo-paths.py --from-root FOREIGN --to-root LANE TARGET_DIR
Exit: 0 done (a missing TARGET_DIR holds no records); 1 I/O failure;
2 usage, including a root that is not absolute or ends in a slash (an empty
root would otherwise match every absolute path). stdout stays empty; each
eviction, the warning and a summary go to stderr.
"""

import argparse
import dataclasses
import enum
import glob
import os
import stat
import sys
import tempfile
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cargo_depinfo  # noqa: E402  (imported after sys.path manipulation)

PROG = "relocate-depinfo-paths"
DEPINFO_GLOB_DEPTHS = (  # <profile>/ and <triple>/<profile>/
    "*/.fingerprint/*/dep-*",
    "*/*/.fingerprint/*/dep-*",
)


class Outcome(enum.Enum):
    NO_FOREIGN_ROOT = "no foreign root"
    UNCHANGED = "unchanged"
    REWROTE = "rewrote"
    EVICTED = "evicted"


def relocated(info, foreign_prefix, lane_prefix):
    def moved(entry):
        if not entry.path.startswith(foreign_prefix):
            return entry
        return dataclasses.replace(entry, path=lane_prefix + entry.path[len(foreign_prefix):])

    return dataclasses.replace(info, entries=tuple(moved(entry) for entry in info.entries))


def replace_keeping_times(path, data, original):
    """Swap `data` in for `path`'s content, keeping its mode, atime and mtime."""
    fd, temp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=f".{PROG}-")
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
        os.chmod(temp, stat.S_IMODE(original.st_mode))
        os.utime(temp, ns=(original.st_atime_ns, original.st_mtime_ns))
        os.replace(temp, path)
    except BaseException:
        if os.path.lexists(temp):
            os.unlink(temp)
        raise


def relocate_file(path, foreign_prefix, lane_prefix):
    original = os.stat(path)
    with open(path, "rb") as handle:
        data = handle.read()
    if foreign_prefix not in data:
        return Outcome.NO_FOREIGN_ROOT
    try:
        info = cargo_depinfo.decode(data)
    except cargo_depinfo.Undecodable as undecodable:
        os.unlink(path)
        print(f"{PROG}: evicted {path}: {undecodable}", file=sys.stderr)
        return Outcome.EVICTED
    rewritten = cargo_depinfo.encode(relocated(info, foreign_prefix, lane_prefix))
    if rewritten == data:
        return Outcome.UNCHANGED
    replace_keeping_times(path, rewritten, original)
    return Outcome.REWROTE


def discover(target):
    found = set()
    for pattern in DEPINFO_GLOB_DEPTHS:
        found.update(glob.glob(os.path.join(glob.escape(target), pattern)))
    return sorted(found)


def root_mismatch_suspected(outcomes):
    return outcomes.total() > 0 and outcomes[Outcome.NO_FOREIGN_ROOT] == outcomes.total()


def parse_args(argv):
    parser = argparse.ArgumentParser(prog=f"{PROG}.py", description=(
        "Rewrite cargo dep-info input paths under FOREIGN to the same paths under LANE."))
    parser.add_argument("--from-root", required=True, metavar="FOREIGN",
                        help="the build root the records name (the base's .buildroot stamp)")
    parser.add_argument("--to-root", required=True, metavar="LANE",
                        help="the lane the target now belongs to")
    parser.add_argument("target", metavar="TARGET_DIR", help="the lane's cargo target dir")
    args = parser.parse_args(argv)
    for flag, root in (("--from-root", args.from_root), ("--to-root", args.to_root)):
        if not os.path.isabs(root) or root.endswith(os.sep):
            parser.error(f"{flag} {root!r} must be absolute with no trailing slash")
    return args


def main(argv=None):
    args = parse_args(argv)
    foreign_prefix = os.fsencode(args.from_root + os.sep)
    lane_prefix = os.fsencode(args.to_root + os.sep)
    try:
        outcomes = Counter(relocate_file(path, foreign_prefix, lane_prefix)
                           for path in discover(args.target))
    except OSError as error:
        print(f"{PROG}: {error}", file=sys.stderr)
        return 1
    if root_mismatch_suspected(outcomes):
        print(f"{PROG}: warning: none of {outcomes.total()} dep-info file(s) names "
              f"{args.from_root}/ — the stamp and the paths cargo recorded may be "
              f"canonicalized differently (a symlinked build root), in which case "
              f"nothing was relocated", file=sys.stderr)
    print(f"{PROG}: rewrote {outcomes[Outcome.REWROTE]} dep-info file(s) from "
          f"{args.from_root} to {args.to_root}; "
          f"evicted {outcomes[Outcome.EVICTED]} undecodable one(s)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
