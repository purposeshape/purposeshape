#!/usr/bin/env python3
"""
evict-dirty-target-units.py — drop, from a cargo target dir about to be
promoted, every build-script run and compile unit that the build root's cargo
would rerun or rebuild (tasks 10152, 9712).

RULE: a promoted target must carry no unit that cargo would rerun or rebuild
in the build root at the landed commit, at any profile or triple. Such a unit
loses its freshness reference, the file cargo compares its inputs against, so
every lane reruns or rebuilds it and its dependents. There are two kinds:
- a build-script run's RerunIfChanged `output`, its inputs the record's
  `paths`;
- a compile unit's CheckDepInfo `dep_info`, its inputs the ones that encoded
  file lists (the encoding: scripts/cargo_depinfo.py).

WHY NOT THE RECORD: measured with cargo 1.96, deleting only the
run-build-script fingerprint reruns the script while the lib and its
dependents stay Fresh with the old rustc-env. A missing `output` changes the
run's local fingerprint, and that propagates to every consumer. Deleting only
a unit's dep-info rebuilds that unit and relinks every dependent (bin,
integration test, release bin) to the new bytes.

JUDGED AS CARGO JUDGES: an input is stale when it is missing, or when its
mtime (for a directory, the newest mtime under it) is strictly newer than the
reference's. A dep-info's package-relative entry is joined to the member's
root, and an absolute one is looked up as recorded. That needs the build
root's mtimes to be real: a root carrying seed-warm-lane.sh's 2020-01-01 bulk
stamp is refused, since every unchanged input there reads older than every
reference. A member's dep-info in cargo's encoding that does not decode
(truncated, a bad tag, trailing bytes) is stale by itself: cargo rebuilds a
unit whose dep-info it cannot parse. A reference that is already absent needs
no eviction.

NOT JUDGED, because each lane's cargo already judges them correctly:
- inputs outside the build root, symlinks resolved: the seed never re-stamps
  them;
- records of packages that are not workspace members, whose dep-info is never
  decoded: registry and git sources are immutable per unit hash;
- a dep-info's target-relative entries: OUT_DIR files, whose mtimes travel
  with the copy and whose stale producing run is evicted above;
- a dep-info's env section, which cargo compares with the lane's
  environment, not the filesystem;
- records with neither reference.
cargo metadata is asked for member roots only when a record needs judging.

LIMITATION: a target stamped .reify-build-root was built at a canonical build
path, and an absolute input it records under the stamped root exists only
inside canon_run.py's mount namespace. Here that input reads as outside the
build root and is not judged, although inside a lane it names the lane's own
seed-stamped file, so such a unit can be promoted stale.

FAILS CLOSED, exit 1, on:
- a record outside the shape below: KNOWN_LOCAL_KINDS; a
  <package>-<16 lowercase hex> fingerprint dir; at most one freshness
  reference, either a RerunIfChanged with a str `output` inside the target and
  list[str] `paths`, or a CheckDepInfo with a str `dep_info` inside the target
  and `checksum` false (a checksum-judged unit is not modelled);
- a member's dep-info whose header or version is not the one
  scripts/cargo_depinfo.py decodes: cargo's encoding changed, and that module
  must learn it, since evicting every member unit would turn the base cold;
- a cargo metadata failure or timeout, a seed-stamped build root, or a
  failed read or unlink.
Every record is judged before the first unlink.

Usage: evict-dirty-target-units.py --build-root DIR TARGET_DIR
Exit: 0 judged; 1 refused (one `evict-dirty-target-units: <path>: <reason>`
line); 2 usage. stdout stays empty; each eviction and a closing summary go to
stderr.
"""

import argparse
import enum
import functools
import glob
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cargo_depinfo  # noqa: E402  (imported after sys.path manipulation)

PROG = "evict-dirty-target-units"
RECORD_GLOB_DEPTHS = (  # <profile>/ and <triple>/<profile>/
    "*/.fingerprint/*/*.json",
    "*/*/.fingerprint/*/*.json",
)
UNIT_DIR = re.compile(r"^(.+)-([0-9a-f]{16})$")
KNOWN_LOCAL_KINDS = frozenset({"RerunIfChanged", "RerunIfEnvChanged", "Precalculated",
                               "CheckDepInfo"})
METADATA_STDERR_TAIL_LINES = 5
METADATA_TIMEOUT_SECS = 120
# seed-warm-lane.sh's bulk stamp, `touch -d 2020-01-01T00:00:00`: local time,
# whole seconds, read as its own `date -d` check reads it.
SEED_STAMP_NS = int(datetime(2020, 1, 1).timestamp()) * 10 ** 9


class Refusal(Exception):
    """A condition under which nothing more is deleted and the script exits 1."""

    def __init__(self, path, reason):
        super().__init__(f"{path}: {reason}")
        self.path = path
        self.reason = reason


class StaleReference(Exception):
    """The freshness reference is stale by itself, whatever its inputs say."""


@dataclass(frozen=True)
class Rerun:
    """A build-script run's RerunIfChanged entry: its freshness reference, the
    run's `output` relative to the target, and the paths cargo compares
    against it, relative to the package."""
    reference_rel: str
    paths: tuple[str, ...]

    def inputs(self, pkg_root, target):
        return [os.path.normpath(os.path.join(pkg_root, raw)) for raw in self.paths]


@dataclass(frozen=True)
class DepInfoCheck:
    """A compile unit's CheckDepInfo entry: its freshness reference is the
    encoded dep-info file, relative to the target, which also lists the
    inputs cargo compares against it."""
    reference_rel: str

    def inputs(self, pkg_root, target):
        dep_info = os.path.join(target, self.reference_rel)
        try:
            with open(dep_info, "rb") as handle:
                info = cargo_depinfo.decode(handle.read())
        except OSError as error:
            raise Refusal(dep_info, f"cannot read ({error})") from None
        except cargo_depinfo.UnknownEncoding as unknown:
            raise Refusal(dep_info, f"{unknown}: cargo's dep-info encoding changed; "
                                    f"scripts/cargo_depinfo.py must learn it") from None
        except cargo_depinfo.Undecodable as undecodable:
            raise StaleReference(f"is undecodable ({undecodable})") from None
        return [path for path in (judged_path(entry, pkg_root) for entry in info.entries)
                if path is not None]


def judged_path(entry, pkg_root):
    """Where cargo looks for a dep-info entry; None for a target-relative one,
    which names a file inside the target itself."""
    path = os.fsdecode(entry.path)
    if entry.path_type == cargo_depinfo.PathType.PACKAGE_ROOT:
        return os.path.join(pkg_root, path)
    return path if os.path.isabs(path) else None


@dataclass(frozen=True)
class UnitRecord:
    json_path: str
    package: str
    reference: Rerun | DepInfoCheck | None


@dataclass(frozen=True)
class Eviction:
    reference_rel: str
    offending: str
    why: str


def discover(target):
    found = set()
    for pattern in RECORD_GLOB_DEPTHS:
        found.update(glob.glob(os.path.join(glob.escape(target), pattern)))
    return sorted(found)


def parse_record(json_path):
    unit_dir = os.path.basename(os.path.dirname(json_path))
    match = UNIT_DIR.match(unit_dir)
    if match is None:
        raise Refusal(json_path, f"fingerprint dir {unit_dir!r} is not "
                                 f"<package>-<16 lowercase hex>")
    return UnitRecord(json_path, match.group(1),
                      freshness_reference(json_path, read_local(json_path)))


def read_local(json_path):
    try:
        with open(json_path, encoding="utf-8") as handle:
            record = json.load(handle)
    except (OSError, ValueError) as error:
        raise Refusal(json_path, f"not a readable JSON record ({error})") from None
    local = record.get("local") if isinstance(record, dict) else None
    if not isinstance(local, list):
        raise Refusal(json_path, "has no `local` list")
    return local


def freshness_reference(json_path, local):
    """The record's one freshness reference, a Rerun or a DepInfoCheck, or None."""
    kinds = [local_kind(json_path, entry) for entry in local]
    references = [(kind, entry[kind]) for kind, entry in zip(kinds, local)
                  if kind in REFERENCE_VALIDATORS]
    if len(references) > 1:
        raise Refusal(json_path, "has more than one freshness reference ("
                                 + ", ".join(kind for kind, _ in references) + ")")
    if not references:
        return None
    ((kind, body),) = references
    return REFERENCE_VALIDATORS[kind](json_path, body)


def local_kind(json_path, entry):
    if not (isinstance(entry, dict) and len(entry) == 1):
        raise Refusal(json_path, f"`local` entry {entry!r} is not a single-key object")
    (kind,) = entry
    if kind not in KNOWN_LOCAL_KINDS:
        raise Refusal(json_path, f"unknown LocalFingerprint kind {kind!r}: "
                                 f"cargo's fingerprint format changed")
    return kind


def validated_rerun(json_path, rerun):
    output = rerun.get("output") if isinstance(rerun, dict) else None
    paths = rerun.get("paths") if isinstance(rerun, dict) else None
    if not (isinstance(output, str) and is_relative_inside(output)):
        raise Refusal(json_path, f"RerunIfChanged output {output!r} is not a "
                                 f"relative path inside the target")
    if not (isinstance(paths, list) and all(isinstance(path, str) for path in paths)):
        raise Refusal(json_path, "RerunIfChanged paths is not a list of strings")
    return Rerun(output, tuple(paths))


def validated_check(json_path, check):
    dep_info = check.get("dep_info") if isinstance(check, dict) else None
    checksum = check.get("checksum") if isinstance(check, dict) else None
    if not (isinstance(dep_info, str) and is_relative_inside(dep_info)):
        raise Refusal(json_path, f"CheckDepInfo dep_info {dep_info!r} is not a "
                                 f"relative path inside the target")
    if checksum is not False:
        raise Refusal(json_path, f"CheckDepInfo checksum {checksum!r} is not false: a "
                                 f"checksum-judged unit is not modelled")
    return DepInfoCheck(dep_info)


REFERENCE_VALIDATORS = {"RerunIfChanged": validated_rerun, "CheckDepInfo": validated_check}


def is_relative_inside(path):
    norm = os.path.normpath(path)
    return not os.path.isabs(norm) and norm.split(os.sep)[0] not in (os.curdir, os.pardir)


def member_roots(build_root):
    """Workspace member name -> realpath of its package root, per cargo."""
    manifest = os.path.join(build_root, "Cargo.toml")
    argv = ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline",
            "--manifest-path", manifest]
    try:
        result = subprocess.run(argv, capture_output=True, text=True, check=False,
                                timeout=METADATA_TIMEOUT_SECS)
    except OSError as error:
        raise Refusal(manifest, f"cargo metadata could not run ({error})") from None
    except subprocess.TimeoutExpired:
        raise Refusal(manifest, f"cargo metadata did not finish within "
                                f"{METADATA_TIMEOUT_SECS}s") from None
    if result.returncode != 0:
        tail = " | ".join(result.stderr.strip().splitlines()[-METADATA_STDERR_TAIL_LINES:])
        raise Refusal(manifest, f"cargo metadata exited {result.returncode}: {tail}")
    try:
        packages = json.loads(result.stdout)["packages"]
        return {package["name"]: os.path.realpath(os.path.dirname(package["manifest_path"]))
                for package in packages}
    except (ValueError, KeyError, TypeError) as error:
        raise Refusal(manifest, f"cargo metadata printed no package list ({error!r})") from None


def require_real_mtimes(build_root, roots):
    """Refuse a build root whose workspace or member manifest carries the seed's
    bulk stamp: there no input could be judged stale."""
    manifests = [os.path.join(build_root, "Cargo.toml"),
                 *(os.path.join(root, "Cargo.toml") for root in sorted(roots.values()))]
    for manifest in manifests:
        try:
            stamped = os.stat(manifest).st_mtime_ns == SEED_STAMP_NS
        except OSError as error:
            raise Refusal(manifest, f"cannot stat ({error})") from None
        if stamped:
            raise Refusal(manifest, "carries seed-warm-lane.sh's 2020-01-01 bulk stamp, "
                                    "so the build root's mtimes are not real")


def newest_mtime_ns(path):
    """cargo's mtime_recursive: a directory counts as the newest entry under it."""
    newest = os.stat(path).st_mtime_ns
    if not os.path.isdir(path):
        return newest
    for dirpath, dirnames, filenames in os.walk(path, followlinks=True):
        for name in dirnames + filenames:
            newest = max(newest, entry_mtime_ns(os.path.join(dirpath, name)))
    return newest


def entry_mtime_ns(path):
    """A symlink counts as the newer of itself and its target, as in cargo."""
    try:
        own = os.lstat(path).st_mtime_ns
    except OSError:
        return 0
    try:
        return max(own, os.stat(path).st_mtime_ns)
    except OSError:
        return own


def is_inside(path, root):
    return os.path.commonpath([root, path]) == root


class Unjudged(enum.Enum):
    OUTSIDE = "outside the build root"
    MISSING = "missing"


@functools.cache
def input_mtime_ns(path, build_root):
    """An input's newest mtime as cargo reads it, or why it has none. Cached
    for the run: a package's variants list the same inputs."""
    if not is_inside(os.path.realpath(path), build_root):
        return Unjudged.OUTSIDE
    try:
        return newest_mtime_ns(path)
    except OSError:
        return Unjudged.MISSING


def eviction_for(reference_rel, inputs, build_root, reference_ns):
    """The Eviction of `reference_rel`, naming the first of `inputs` inside
    `build_root` that cargo would call stale against `reference_ns`; None when
    every such input is fresh."""
    for path in inputs:
        mtime = input_mtime_ns(path, build_root)
        if mtime is Unjudged.OUTSIDE:
            continue
        if mtime is Unjudged.MISSING:
            return Eviction(reference_rel, path, "is missing")
        if mtime > reference_ns:
            return Eviction(reference_rel, path, "is newer than it")
    return None


def judge(reference, pkg_root, build_root, target):
    """The eviction `reference` needs, or None when it is fresh or absent."""
    path = os.path.join(target, reference.reference_rel)
    try:
        reference_ns = os.stat(path).st_mtime_ns
    except FileNotFoundError:
        return None
    except OSError as error:
        raise Refusal(path, f"cannot stat ({error})") from None
    try:
        inputs = reference.inputs(pkg_root, target)
    except StaleReference as stale:
        return Eviction(reference.reference_rel, path, str(stale))
    return eviction_for(reference.reference_rel, inputs, build_root, reference_ns)


def judge_target(target, build_root):
    """(records found, member records judged, the evictions they need)."""
    records = [parse_record(path) for path in discover(target)]
    referencing = [record for record in records if record.reference is not None]
    roots = {}
    if referencing:
        roots = member_roots(build_root)
        require_real_mtimes(build_root, roots)
    member_records = [record for record in referencing if record.package in roots]
    real_root = os.path.realpath(build_root)
    evictions = [eviction for eviction in (
        judge(record.reference, roots[record.package], real_root, target)
        for record in member_records) if eviction is not None]
    return len(records), len(member_records), evictions


def evict(target, eviction):
    reference = os.path.join(target, eviction.reference_rel)
    try:
        os.unlink(reference)
    except OSError as error:
        raise Refusal(reference, f"unlink failed ({error})") from None
    print(f"evicted {eviction.reference_rel}: {eviction.offending} {eviction.why}",
          file=sys.stderr)


def parse_args(argv):
    parser = argparse.ArgumentParser(prog=f"{PROG}.py", description=(
        "Unlink the freshness reference of every build-script run and compile "
        "unit the build root's cargo would rerun or rebuild."))
    parser.add_argument("--build-root", required=True, metavar="DIR",
                        help="the worktree the target was built from")
    parser.add_argument("target", metavar="TARGET_DIR", help="the cargo target dir to trim")
    args = parser.parse_args(argv)
    for flag, path in (("--build-root", args.build_root), ("TARGET_DIR", args.target)):
        if not os.path.isdir(path):
            parser.error(f"{flag} {path} is not a directory")
    return args


def main(argv=None):
    args = parse_args(argv)
    try:
        found, judged, evictions = judge_target(args.target, args.build_root)
        for eviction in evictions:
            evict(args.target, eviction)
    except Refusal as refusal:
        print(f"{PROG}: {refusal.path}: {refusal.reason}", file=sys.stderr)
        return 1
    print(f"{PROG}: records={found} judged={judged} evicted={len(evictions)}",
          file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
