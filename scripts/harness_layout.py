#!/usr/bin/env python3
"""harness_layout — the harness-layout engine.

`check` reads cargo metadata, git's index and each package's Cargo.toml, and
reports every tracked integration-test file that is not a cargo test target,
every explicit test target whose file is not tracked, and every explicit
[[test]] entry off the layout's shape. The layout it enforces is specified in
docs/contributor/harness-layout-contract.md.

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
    Reason.TEST_ENTRY_SHAPE: (
        "in an autotests = false crate every [[test]] entry has an explicit path, "
        "tests/<stem>.rs or tests/harness_<topic>/main.rs, and a name equal to the stem (the "
        "directory name for main.rs); a package.metadata.reify-scope.harness_consolidatable key, "
        "when present, equals (autotests == false)"
    ),
    Reason.METADATA_UNAVAILABLE: (
        "an input the engine reads could not be read, so nothing was checked: fix the named input"
    ),
}


class Shape(enum.Enum):
    """Which test-entry-shape rule an entry or package breaks (the `detail=` value)."""

    MISSING_PATH = "missing-path"
    PATH_SHAPE = "path-shape"
    NAME_MISMATCH = "name-mismatch"
    UNIT_NOT_HARNESS = "unit-not-harness"
    SCOPE_DISAGREES = "scope-disagrees"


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


def _entry_parts(entry: dict) -> tuple[str, ...]:
    path = entry.get("path")
    return PurePosixPath(path).parts if isinstance(path, str) else ()


def _has_path(entry: dict) -> bool:
    return "path" in entry


def _has_test_path_shape(parts: tuple[str, ...]) -> bool:
    flat = len(parts) == 2 and parts[1].endswith(".rs")
    unit = len(parts) == 3 and parts[2] == "main.rs"
    return bool(parts) and parts[0] == "tests" and (flat or unit)


def _name_is_stem(entry: dict, parts: tuple[str, ...]) -> bool:
    stem = parts[1] if len(parts) == 3 else PurePosixPath(parts[1]).stem
    return entry.get("name") == stem


def _unit_is_harness(parts: tuple[str, ...]) -> bool:
    return len(parts) == 2 or parts[1].startswith("harness_")


def entry_defect(entry: dict) -> Shape | None:
    """The first shape rule an explicit [[test]] entry breaks, checked in order."""
    parts = _entry_parts(entry)
    if not _has_path(entry):
        return Shape.MISSING_PATH
    if not _has_test_path_shape(parts):
        return Shape.PATH_SHAPE
    if not _name_is_stem(entry, parts):
        return Shape.NAME_MISMATCH
    if not _unit_is_harness(parts):
        return Shape.UNIT_NOT_HARNESS
    return None


def _toml_text(value) -> str:
    return str(value).lower() if isinstance(value, bool) else repr(value)


def _scope_violation(package: Package, manifest: dict) -> Violation | None:
    scope = manifest.get("package", {}).get("metadata", {}).get("reify-scope", {})
    if "harness_consolidatable" not in scope:
        return None
    consolidatable = scope["harness_consolidatable"]
    if consolidatable is is_explicit(manifest):
        return None
    detail = (
        ("detail", Shape.SCOPE_DISAGREES.value),
        ("autotests", _toml_text(not is_explicit(manifest))),
        ("harness_consolidatable", _toml_text(consolidatable)),
    )
    return Violation(package.name, ABSENT, package.manifest_path, Reason.TEST_ENTRY_SHAPE, detail)


def _entry_violation(package: Package, entry: dict) -> Violation | None:
    defect = entry_defect(entry)
    if defect is None:
        return None
    name = entry.get("name")
    path = (("path", str(entry["path"])),) if _has_path(entry) else ()
    return Violation(
        package.name,
        name if isinstance(name, str) else ABSENT,
        package.manifest_path,
        Reason.TEST_ENTRY_SHAPE,
        (("detail", defect.value), *path),
    )


def entry_shape_violations(manifests: dict[Package, dict]) -> tuple[Violation, ...]:
    violations = []
    for package, manifest in manifests.items():
        violations.append(_scope_violation(package, manifest))
        if is_explicit(manifest):
            violations.extend(_entry_violation(package, entry) for entry in manifest.get("test", []))
    return tuple(violation for violation in violations if violation is not None)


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
        registered_violations(packages, tracked, manifests) + entry_shape_violations(manifests),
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
