#!/usr/bin/env python3
"""build-test-programs — build a Rust test pass's programs, and write what its listing and run reuse (task 12926).

usage: build-test-programs.py --programs P --binaries-metadata B --cargo-metadata C -- <cargo nextest list args>

The build step of a test pass, between naming and listing. It reads the
programs file P (scripts/name-test-programs.py wrote it), and runs

    cargo nextest list --list-type binaries-only --message-format json <args> <target words>

where the target words (`--lib`, `--bin <n>`, `--test <n>`) build exactly P's
programs (reify_verify.programs.target_args), and its stdout is nextest's
binaries metadata, B. It then writes C, the cargo metadata the listing and run
read beside B, through

    canon_run.py exec -- cargo metadata --format-version 1 --all-features --offline --locked --filter-platform <T>

where T is the one target triple B records (rust-build-meta.target-platforms).
That is the call nextest makes for itself before a listing, read from an
strace of `cargo nextest list` (`--format-version=1 --all-features
--filter-platform <T>`, plus any --offline or --locked it was given;
docs/notes/nextest-split-pass-comparison.md), so the listing and run read the
package graph a single `cargo nextest run` would have. --offline and --locked
only refuse; they never change what is written. C is rooted where the build ran: at CANON on a stamped lane, where the
trampoline builds (a real-path `cargo metadata` there is PASS_THROUGH, and
nextest refuses the pair with "unknown package ID"), and untouched at the real
path anywhere else. Measured 2026-12-26: on a scratch workspace inside no tree,
`canon_run.py exec` runs the command untouched (build_dir_mode real_path), so
the script routes through it unconditionally.

B and C are removed before anything runs, and each is written through a
temporary file renamed into place, so a failed build leaves neither for the
listing and run to read: on a no-fail-fast role those steps still start after a
failed build, and must fail on a missing file, never reuse an older build. After
writing, it checks the pair and, on the first breach, names it and removes both:
every binary's package id in B is a package of C, and every program P names is
a binary of B.

cargo comes from PATH, as the gate's CARGO steps take it.

Exit status: 0 B and C written and consistent; 1 the written pair failed its
check, or B records no single target platform (both removed); 2 a usage or input error (P missing, malformed or empty);
otherwise cargo's own status when the build or `cargo metadata` fails.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SCRIPTS_DIR)
from reify_verify import programs  # noqa: E402  (after sys.path manipulation)

EXIT_BREACH = 1
EXIT_USAGE = 2
BUILD = ("cargo", "nextest", "list", "--list-type", "binaries-only", "--message-format", "json")
CARGO_METADATA = ("cargo", "metadata", "--format-version", "1", "--all-features", "--offline", "--locked")
FILTER_PLATFORM = "--filter-platform"


def parse_args(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    own, separator, rest = _split(argv)
    parser = argparse.ArgumentParser(
        prog="build-test-programs.py",
        usage="build-test-programs.py --programs P --binaries-metadata B --cargo-metadata C -- <cargo nextest list args>",
    )
    parser.add_argument("--programs", type=Path, required=True)
    parser.add_argument("--binaries-metadata", type=Path, required=True)
    parser.add_argument("--cargo-metadata", type=Path, required=True)
    args = parser.parse_args(own)
    if not separator:
        parser.error("the cargo nextest list arguments follow `--`")
    return args, rest


def _split(argv: list[str]) -> tuple[list[str], bool, list[str]]:
    if "--" not in argv:
        return argv, False, []
    index = argv.index("--")
    return argv[:index], True, argv[index + 1 :]


def exit_status(returncode: int) -> int:
    """A child's status as a shell reports it: 128 + N for a child killed by signal N."""
    return 128 - returncode if returncode < 0 else returncode


def run_to_file(argv: list[str], target: Path) -> int:
    """Run `argv` with stdout to a temporary file beside `target`, renamed onto it on exit 0."""
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=f".{target.name}.", dir=target.parent)
    try:
        with os.fdopen(fd, "wb") as handle:
            status = exit_status(subprocess.run(argv, stdout=handle).returncode)
        if status == 0:
            os.replace(temporary, target)
        return status
    finally:
        Path(temporary).unlink(missing_ok=True)


def target_triple(binaries: dict) -> str:
    """The one platform the build targeted, which nextest filters its own cargo metadata to."""
    platforms = binaries["rust-build-meta"]["target-platforms"]
    if len(platforms) != 1:
        raise ValueError(f"the binaries metadata records {len(platforms)} target platforms, not one")
    return platforms[0]["triple"]


def first_breach(binaries: dict, cargo_metadata: dict, named: tuple[programs.Program, ...]) -> str | None:
    """The first way B and C disagree with each other or with the programs file, or None."""
    package_ids = {package["id"] for package in cargo_metadata["packages"]}
    built = binaries["rust-binaries"]
    for binary_id, binary in sorted(built.items()):
        if binary["package-id"] not in package_ids:
            return (
                f"binary {binary_id!r} has package id {binary['package-id']!r}, which the cargo metadata does "
                "not hold: the build and the metadata are rooted at different paths"
            )
    for program in named:
        if program.binary_id not in built:
            return f"program {program.binary_id!r} is named in the programs file but was not built"
    return None


def main(argv: list[str]) -> int:
    args, list_args = parse_args(argv)
    binaries_path: Path = args.binaries_metadata
    metadata_path: Path = args.cargo_metadata
    binaries_path.unlink(missing_ok=True)
    metadata_path.unlink(missing_ok=True)
    try:
        named = programs.read_programs(args.programs)
    except (OSError, ValueError) as error:
        print(f"build-test-programs: {error}", file=sys.stderr)
        return EXIT_USAGE
    if not named:
        print(f"build-test-programs: {args.programs} names no program", file=sys.stderr)
        return EXIT_USAGE

    build = [*BUILD, *list_args, *programs.target_args(named)]
    status = run_to_file(build, binaries_path)
    if status != 0:
        print(f"build-test-programs: the build exited {status}", file=sys.stderr)
        return status
    try:
        triple = target_triple(json.loads(binaries_path.read_text(encoding="utf-8")))
    except (ValueError, KeyError, TypeError, IndexError) as error:
        binaries_path.unlink(missing_ok=True)
        print(f"build-test-programs: no target platform in the binaries metadata: {error}", file=sys.stderr)
        return EXIT_BREACH
    cargo_metadata = (*CARGO_METADATA, FILTER_PLATFORM, triple)
    metadata = [sys.executable, "-I", "-B", os.path.join(SCRIPTS_DIR, "canon_run.py"), "exec", "--", *cargo_metadata]
    status = run_to_file(metadata, metadata_path)
    if status != 0:
        binaries_path.unlink(missing_ok=True)
        print(f"build-test-programs: `{' '.join(cargo_metadata)}` exited {status}", file=sys.stderr)
        return status

    try:
        breach = first_breach(
            json.loads(binaries_path.read_text(encoding="utf-8")),
            json.loads(metadata_path.read_text(encoding="utf-8")),
            named,
        )
    except (ValueError, KeyError, TypeError) as error:
        breach = f"the binaries metadata or cargo metadata does not decode: {error}"
    if breach is not None:
        binaries_path.unlink(missing_ok=True)
        metadata_path.unlink(missing_ok=True)
        print(f"build-test-programs: {breach}", file=sys.stderr)
        return EXIT_BREACH
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
