#!/usr/bin/env python3
"""Reclaim the systemd user-manager drop-in dirs leaked by reify's cgroup tests.

A one-time, operator-run cleanup. Before task 8826, reify's cgroup infra tests
set slice properties with a persistent `systemctl --user set-property`, and
their teardown only stopped the units. Every run therefore left
`<unit>.d/50-<Property>.conf` dirs under the user manager's control dirs.

Dry-run is the default: it lists units, to tell live ones apart, and reports
what --apply would revert. --apply reverts the eligible units in batches with
`systemctl --user --no-reload revert`, then runs ONE daemon-reload and reports
how long that took.

A unit is eligible only when all of these hold:
  * its name fully matches a row of GRAMMAR, so production and foreign slices
    are never candidates;
  * every one of its dirs is a real directory holding only regular
    `50-<Property>.conf` files, the naming set-property uses;
  * the user manager does not list it.
If the units cannot be listed, nothing is reverted, in either mode.

Every `<unit>.d` entry that matches no GRAMMAR row is listed by path and left
alone. Those include production slices' own leftovers, which are the
operator's call, never this tool's.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

GRAMMAR = (
    ("per-run test_cpu_load_governance", re.compile(r"reify-govtest[0-9]+(-agents|-merge)?\.slice")),
    ("pidless govtest residue", re.compile(r"reify-govtest-(agents|merge|explore)\.slice")),
    ("per-run hostexcl", re.compile(r"reify-test[0-9]+(-agents|-merge|-taskweight|-mergeweight)?\.slice")),
    ("pre-rename hostexcl", re.compile(r"reify-test-(task|merge)-[0-9]+\.slice")),
    ("investigation: govrepro/calibtest/diag", re.compile(r"reify-(govrepro|calibtest|diag)[0-9]+(-agents|-merge)?\.slice")),
    ("investigation: exp", re.compile(r"reify-?exp-?[0-9]+(-[0-9]+)?(-agents|-merge)?\.slice")),
    ("investigation: confine-probe", re.compile(r"reify-confine-probe-?[0-9]+(-[0-9]+)?\.slice")),
    ("investigation: confine-e2e", re.compile(r"reify-confine-e[0-9]+e-[0-9]+(-agents)?\.slice")),
    ("investigation: expt-parent", re.compile(r"expt[0-9]*-parent-[0-9]+(-lo|-hi)?\.slice")),
)

SET_PROPERTY_DROPIN = re.compile(r"50-[A-Za-z]+\.conf")
DROPIN_DIR_SUFFIX = ".d"


class LivenessUnavailable(Exception):
    """The user manager's units could not be listed."""


@dataclass(frozen=True)
class Candidate:
    unit: str
    label: str
    dirs: tuple[Path, ...]


@dataclass(frozen=True)
class Scan:
    candidates: tuple[Candidate, ...]
    unmatched: tuple[Path, ...]


@dataclass(frozen=True)
class Plan:
    eligible: tuple[Candidate, ...]
    skipped_live: tuple[Candidate, ...]
    skipped_content: tuple[Candidate, ...]
    unmatched: tuple[Path, ...]


def classify(unit: str) -> str | None:
    for label, pattern in GRAMMAR:
        if pattern.fullmatch(unit):
            return label
    return None


def default_control_dirs() -> tuple[Path, ...]:
    config = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")
    return (config / "systemd" / "user.control", runtime / "systemd" / "user.control")


def scan(control_dirs: tuple[Path, ...]) -> Scan:
    """Group every `<unit>.d` entry whose unit matches GRAMMAR, across dirs."""
    found: dict[str, tuple[str, list[Path]]] = {}
    unmatched: list[Path] = []
    for control_dir in control_dirs:
        if not control_dir.is_dir():
            continue
        for entry in sorted(control_dir.iterdir()):
            unit = entry.name.removesuffix(DROPIN_DIR_SUFFIX)
            if unit == entry.name:
                continue
            if label := classify(unit):
                found.setdefault(unit, (label, []))[1].append(entry)
            else:
                unmatched.append(entry)
    candidates = tuple(Candidate(unit, label, tuple(dirs)) for unit, (label, dirs) in sorted(found.items()))
    return Scan(candidates, tuple(unmatched))


def holds_only_set_property_dropins(unit_dir: Path) -> bool:
    if unit_dir.is_symlink() or not unit_dir.is_dir():
        return False
    return all(
        not child.is_symlink() and child.is_file() and SET_PROPERTY_DROPIN.fullmatch(child.name)
        for child in unit_dir.iterdir()
    )


def find_systemctl() -> str:
    systemctl = shutil.which("systemctl")
    if systemctl is None:
        raise LivenessUnavailable("systemctl is not on PATH")
    return systemctl


def live_units(systemctl: str) -> frozenset[str]:
    argv = [systemctl, "--user", "list-units", "--all", "--plain", "--no-legend", "--type=slice"]
    try:
        listed = subprocess.run(argv, capture_output=True, text=True)
    except OSError as error:
        raise LivenessUnavailable(f"systemctl could not run: {error}") from error
    if listed.returncode != 0:
        raise LivenessUnavailable(
            f"systemctl --user list-units exited {listed.returncode}: {listed.stderr.strip()}")
    return frozenset(line.split()[0] for line in listed.stdout.splitlines() if line.split())


def partition(scanned: Scan, live: frozenset[str]) -> Plan:
    eligible, skipped_live, skipped_content = [], [], []
    for candidate in scanned.candidates:
        if candidate.unit in live:
            skipped_live.append(candidate)
        elif all(holds_only_set_property_dropins(d) for d in candidate.dirs):
            eligible.append(candidate)
        else:
            skipped_content.append(candidate)
    return Plan(tuple(eligible), tuple(skipped_live), tuple(skipped_content), scanned.unmatched)


def report(plan: Plan, apply: bool) -> None:
    print("eligible by family:")
    for label, _pattern in GRAMMAR:
        print(f"  {label}: {sum(1 for c in plan.eligible if c.label == label)}")
    for candidate in plan.skipped_live:
        print(f"skipped (live): {candidate.unit}")
    for candidate in plan.skipped_content:
        print(f"skipped (content): {candidate.unit}")
    print(f"skipped live: {len(plan.skipped_live)}, skipped content: {len(plan.skipped_content)}")
    for entry in plan.unmatched:
        print(f"unmatched, left alone: {entry}")
    print(f"unmatched: {len(plan.unmatched)}")
    print(f"total eligible: {len(plan.eligible)}")
    if not apply:
        print("dry-run: nothing reverted; re-run with --apply to revert the eligible units.")


def batches(units: list[str], size: int):
    for start in range(0, len(units), size):
        yield units[start:start + size]


def run_quiet(argv: list[str]) -> int:
    done = subprocess.run(argv, capture_output=True, text=True)
    if done.returncode != 0:
        print(f"{' '.join(argv[1:4])}... exited {done.returncode}: {done.stderr.strip()}", file=sys.stderr)
    return done.returncode


def revert_in_batches(systemctl: str, units: list[str], batch_size: int) -> int:
    """Revert `units` with --no-reload, batch_size at a time; return the count of failed batches."""
    attempted = failed = 0
    for batch in batches(units, batch_size):
        attempted += 1
        failed += run_quiet([systemctl, "--user", "--no-reload", "revert", *batch]) != 0
    print(f"revert: {len(units)} unit(s) in {attempted} batch(es), {failed} batch(es) failed")
    return failed


def reload_manager(systemctl: str) -> bool:
    started = time.monotonic()
    reloaded = run_quiet([systemctl, "--user", "daemon-reload"]) == 0
    print(f"daemon-reload {'succeeded' if reloaded else 'FAILED'} in {time.monotonic() - started:.2f}s")
    return reloaded


def positive_int(text: str) -> int:
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError(f"must be >= 1 (got {value})")
    return value


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--apply", action="store_true",
                        help="revert the eligible units (default: dry-run report only)")
    parser.add_argument("--control-dir", action="append", type=Path, dest="control_dirs",
                        help="a systemd user.control dir to scan; repeatable "
                             "(default: the persistent and the runtime one)")
    parser.add_argument("--batch-size", type=positive_int, default=500,
                        help="units per revert call (default: 500)")
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    control_dirs = tuple(args.control_dirs) if args.control_dirs else default_control_dirs()
    scanned = scan(control_dirs)
    try:
        systemctl = find_systemctl()
        live = live_units(systemctl)
    except LivenessUnavailable as error:
        print(f"cannot tell live units from leaked ones, so nothing is reverted: {error}", file=sys.stderr)
        return 1
    plan = partition(scanned, live)
    report(plan, args.apply)
    if not args.apply or not plan.eligible:
        return 0
    failed_batches = revert_in_batches(systemctl, [c.unit for c in plan.eligible], args.batch_size)
    reloaded = reload_manager(systemctl)
    return 0 if failed_batches == 0 and reloaded else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
