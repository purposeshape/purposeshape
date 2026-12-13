#!/usr/bin/env python3
"""harness_layout — the harness-layout engine.

`check` reads cargo metadata, git's index and each package's Cargo.toml, and
reports every tracked integration-test file that is not a cargo test target,
and every explicit test target whose file is not tracked. The layout it
enforces is specified in docs/contributor/harness-layout-contract.md.

Every verdict is one HARNESS_LAYOUT line at column 0 on stdout, ending with a
SUMMARY line; remedy hints go to stderr. Exit 0 clean, 1 on a violation, 2 on
an unreadable input (which still prints a FAIL naming the input).
"""

from __future__ import annotations

import argparse
import enum
import json
import shlex
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

DEFAULT_ROOT = Path(__file__).resolve().parents[1]
PREFIX = "HARNESS_LAYOUT"
ABSENT = "-"
EXIT_CLEAN = 0
EXIT_VIOLATIONS = 1
EXIT_INPUT_ERROR = 2


class Reason(enum.Enum):
    UNREGISTERED_TEST_FILE = "unregistered-test-file"
    ORPHAN_TEST_TARGET = "orphan-test-target"
    TEST_ENTRY_SHAPE = "test-entry-shape"
    STANDALONE_ADDED = "standalone-added"
    CANNOT_DERIVE_DIFF = "cannot-derive-diff"
    METADATA_UNAVAILABLE = "metadata-unavailable"


HINTS = {
    Reason.UNREGISTERED_TEST_FILE: (
        "add a [[test]] entry (name, path), or fold the file into a harness unit as "
        "`mod <stem>;`; in an autotests = false crate an unlisted tests/*.rs is never compiled"
    ),
    Reason.ORPHAN_TEST_TARGET: (
        "a [[test]] entry names a file git does not track: add the file, or delete the entry"
    ),
    Reason.METADATA_UNAVAILABLE: (
        "an input the engine reads could not be read, so nothing was checked: fix the named input"
    ),
}


@dataclass(frozen=True)
class Violation:
    crate: str
    unit: str
    file: str
    reason: Reason
    detail: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class TestTarget:
    name: str
    src_path: str


@dataclass(frozen=True)
class Package:
    name: str
    dir: str
    manifest_path: str
    test_targets: tuple[TestTarget, ...]


class InputError(Exception):
    """An input the engine reads is unreadable; `name` names it."""

    def __init__(self, name: str, message: str):
        super().__init__(message)
        self.name = name


@dataclass(frozen=True)
class Report:
    violations: tuple[Violation, ...]
    units: int = 0
    packages: int = 0
    explicit: int = 0
    targets: int = 0


def _relative(path: str, workspace_root: str) -> str:
    try:
        return PurePosixPath(path).relative_to(workspace_root).as_posix()
    except ValueError as error:
        raise InputError("cargo metadata", f"{path} is outside {workspace_root}") from error


def _package(raw: dict, workspace_root: str) -> Package:
    manifest_path = _relative(raw["manifest_path"], workspace_root)
    targets = tuple(
        TestTarget(target["name"], _relative(target["src_path"], workspace_root))
        for target in raw["targets"]
        if "test" in target["kind"]
    )
    return Package(raw["name"], PurePosixPath(manifest_path).parent.as_posix(), manifest_path, targets)


def read_metadata(root: Path) -> tuple[Package, ...]:
    argv = ["cargo", "metadata", "--no-deps", "--locked", "--offline", "--format-version", "1"]
    try:
        result = subprocess.run(argv, cwd=root, capture_output=True, text=True, check=False)
    except OSError as error:
        raise InputError("cargo metadata", str(error)) from error
    if result.returncode != 0:
        raise InputError("cargo metadata", f"exited {result.returncode}: {result.stderr}")
    try:
        metadata = json.loads(result.stdout)
        workspace_root = metadata["workspace_root"]
        packages = tuple(_package(raw, workspace_root) for raw in metadata["packages"])
    except (ValueError, KeyError, TypeError) as error:
        raise InputError("cargo metadata", f"unreadable output: {error!r}") from error
    return tuple(sorted(packages, key=lambda package: package.name))


def tracked_files(root: Path) -> frozenset[str]:
    argv = ["git", "-C", str(root), "ls-files", "-z"]
    try:
        result = subprocess.run(argv, capture_output=True, check=False)
    except OSError as error:
        raise InputError("git ls-files", str(error)) from error
    if result.returncode != 0:
        raise InputError("git ls-files", result.stderr.decode(errors="replace"))
    return frozenset(path for path in result.stdout.decode().split("\0") if path)


def read_manifest(root: Path, manifest_path: str) -> dict:
    try:
        return tomllib.loads((root / manifest_path).read_text())
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise InputError(manifest_path, str(error)) from error


def read_manifests(root: Path, packages: tuple[Package, ...]) -> dict[Package, dict]:
    return {package: read_manifest(root, package.manifest_path) for package in packages}


def is_explicit(manifest: dict) -> bool:
    """True when the package lists its test targets itself (`autotests = false`)."""
    return manifest.get("package", {}).get("autotests", True) is False


def _in_package(package_dir: str, rel: str) -> str:
    return rel if package_dir == "." else f"{package_dir}/{rel}"


def _package_tests_rel(package_dir: str, path: str) -> str | None:
    """`path` relative to the package's tests/ dir, or None when it lies outside it."""
    prefix = _in_package(package_dir, "tests/")
    return path[len(prefix):] if path.startswith(prefix) else None


def is_test_file(package_dir: str, path: str) -> bool:
    """A file cargo would take as a test target: tests/<f>.rs or tests/<d>/main.rs."""
    rel = _package_tests_rel(package_dir, path)
    if rel is None:
        return False
    parts = rel.split("/")
    return (len(parts) == 1 and parts[0].endswith(".rs")) or (len(parts) == 2 and parts[1] == "main.rs")


def is_harness_unit(package_dir: str, path: str) -> bool:
    """A test target rooted at tests/<d>/main.rs."""
    rel = _package_tests_rel(package_dir, path)
    return rel is not None and len(rel.split("/")) == 2 and rel.endswith("/main.rs")


def registered_violations(
    packages: tuple[Package, ...], tracked: frozenset[str], manifests: dict[Package, dict]
) -> tuple[Violation, ...]:
    violations = []
    for package in packages:
        sources = {target.src_path for target in package.test_targets}
        for path in sorted(tracked):
            if is_test_file(package.dir, path) and path not in sources:
                violations.append(Violation(package.name, ABSENT, path, Reason.UNREGISTERED_TEST_FILE))
        if is_explicit(manifests[package]):
            for target in package.test_targets:
                if target.src_path not in tracked:
                    violations.append(
                        Violation(package.name, target.name, target.src_path, Reason.ORPHAN_TEST_TARGET)
                    )
    return tuple(violations)


def _value(text: str) -> str:
    """One field value as one shell word, so every line splits with shlex.split."""
    return shlex.quote(" ".join(text.split()))


def render(violation: Violation) -> str:
    detail = "".join(f" {key}={_value(value)}" for key, value in violation.detail)
    return (
        f"{PREFIX} FAIL crate={_value(violation.crate)} unit={_value(violation.unit)} "
        f"file={_value(violation.file)} reason={violation.reason.value}{detail}"
    )


def render_summary(report: Report) -> str:
    return (
        f"{PREFIX} SUMMARY units={report.units} violations={len(report.violations)} warnings=0 "
        f"packages={report.packages} explicit={report.explicit} targets={report.targets}"
    )


def input_error_report(error: InputError) -> Report:
    detail = (("detail", str(error)),)
    return Report((Violation(ABSENT, ABSENT, error.name, Reason.METADATA_UNAVAILABLE, detail),))


def emit(report: Report) -> None:
    for violation in report.violations:
        print(render(violation))
    print(render_summary(report))
    for reason in dict.fromkeys(violation.reason for violation in report.violations):
        if reason in HINTS:
            print(f"[hint] {reason.value}: {HINTS[reason]}", file=sys.stderr)


def check(root: Path) -> Report:
    packages = read_metadata(root)
    manifests = read_manifests(root, packages)
    tracked = tracked_files(root)
    return Report(
        registered_violations(packages, tracked, manifests),
        units=sum(
            is_harness_unit(package.dir, target.src_path)
            for package in packages
            for target in package.test_targets
        ),
        packages=len(packages),
        explicit=sum(is_explicit(manifest) for manifest in manifests.values()),
        targets=sum(len(package.test_targets) for package in packages),
    )


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="harness_layout.py", description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    check_parser = commands.add_parser("check", help="every tracked test file is a cargo test target")
    check_parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    try:
        report = check(args.root)
    except InputError as error:
        emit(input_error_report(error))
        return EXIT_INPUT_ERROR
    emit(report)
    return EXIT_VIOLATIONS if report.violations else EXIT_CLEAN


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
