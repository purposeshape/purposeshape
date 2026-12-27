#!/usr/bin/env python3
"""harness_layout — the harness-layout engine.

`check` reads cargo metadata, git's index and each package's Cargo.toml, and
reports every tracked integration-test file that is not a cargo test target,
every explicit test target whose file is not tracked, and every explicit
[[test]] entry off the layout's shape. It also reports every crate on which the
consolidatable-crate set, harness_layout_consolidatable_crates in
tests/infra/harness-layout-lib.sh, and the packages with `autotests = false`
disagree. And it reports every stale selector: a binary() atom in a nextest
filter (.config/nextest.toml, REIFY_HEAVY_NEXTEST_FILTER) that names no cargo
target of the packages it is conjoined with, and a `binary(<id>)` or
`--test <id>` in any other tracked line of scripts/, tests/infra/ or
.config/nextest.toml whose id is a harness member's stem.

`check-registration` compares each package's standalone test targets at a
base revision with the working tree, reading only Cargo.toml files and git,
and reports every standalone the tree adds to a package that has
`autotests = false` on either side.

`check-dep-info` reads each harness unit's newest complete rustc dep-info
(`<target-dir>/debug/deps/<unit>-*.d` whose first prerequisite is the unit's
main.rs) and reports a unit with none, one listing a file that is gone, one
older than a .rs file it lists, and every tracked .rs under the unit's
directory that a fresh dep-info does not list (an undeclared member). It runs
no build: the gate runs it right after each verify's debug test build, before
that build's tests are listed (task 12926). `--left-out <file>` names, one
nextest binary id per line, the programs that build did not build; the check
skips exactly the harness units named there, counts them in SUMMARY
left_out=, and refuses an id naming no lib, bin or test target of a workspace
package as an unreadable input. Without it every unit is checked. It also
measures each fresh unit in code lines, the non-blank lines of the shared Rust
lexer's view of its .rs prerequisites (an external .rs counts in every unit
that includes it; data files never count), and reports a unit over
CAP_CODE_LINES, with an advisory WARN from WARN_PCT of it.

`measure` prints the same, plus one PASS line per unit within the cap with its
breakdown and headroom; it is the read-out to consult after a build.

SUMMARY units= counts harness units (tests/harness_<topic>/main.rs targets) of
every package, in every subcommand.

The layout it enforces is specified in docs/contributor/harness-layout-contract.md.

Every verdict is one HARNESS_LAYOUT line at column 0 on stdout, ending with a
SUMMARY line; remedy hints go to stderr. Exit 0 clean, 1 on a violation, 2 on
an unreadable input (which still prints a FAIL naming the input).
"""

from __future__ import annotations

import argparse
import enum
import fnmatch
import json
import os
import posixpath
import re
import shlex
import subprocess
import sys
import tomllib
from collections.abc import Iterable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from canon_run import STAMP_NAME, Refusal, read_stamp  # noqa: E402  (after sys.path manipulation)
import rust_lexed_source  # noqa: E402  (after sys.path manipulation)
from rust_lexed_source import LexError, Source, lex_files  # noqa: E402  (after sys.path manipulation)
from reify_verify import bashcall, programs  # noqa: E402  (after sys.path manipulation)
from reify_verify.bashcall import BashCall, BashCallError, BashExport  # noqa: E402  (after sys.path manipulation)

CAP_CODE_LINES = 12000
WARN_PCT = 90
DEFAULT_ROOT = Path(__file__).resolve().parents[1]
# The files whose code decides a check-dep-info verdict: a harness program left
# out of a build is not checked again, so a change to either must rebuild it
# (task 12928; scripts/describe-test-programs.py lists them among its inputs).
DEP_INFO_CHECK_INPUTS = tuple(
    sorted(Path(file).resolve().relative_to(DEFAULT_ROOT).as_posix() for file in (__file__, rust_lexed_source.__file__))
)
CRATE_SET_LIB = "tests/infra/harness-layout-lib.sh"
CRATE_SET = BashCall(CRATE_SET_LIB, "harness_layout_consolidatable_crates")
NEXTEST_CONFIG = ".config/nextest.toml"
FILTER_KEYS = frozenset({"filter", "default-filter"})
HEAVY_FILTER = BashExport("scripts/heavy-test-filter-lib.sh", "REIFY_HEAVY_NEXTEST_FILTER")
FREE_TEXT_DIRS = ("scripts/", "tests/infra/")
FREE_TEXT_FILES = frozenset({NEXTEST_CONFIG})
FREE_TEXT_EXCLUDED = frozenset({"tests/infra/test_harness_layout.py"})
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
    CRATE_SET_DISAGREES = "crate-set-disagrees"
    DEP_INFO_MISSING = "dep-info-missing"
    DEP_INFO_MISSING_FILE = "dep-info-missing-file"
    DEP_INFO_STALE = "dep-info-stale"
    UNDECLARED_MEMBER = "undeclared-member"
    EXCEEDS_CAP = "exceeds-cap"
    APPROACHING_CAP = "approaching-cap"
    STALE_SELECTOR = "stale-selector"


REBUILD = (
    "build the unit's tests with `cargo nextest run --no-run -p <crate>` and re-run; the gate runs "
    "this step right after each verify's debug test build, naming the programs it left out (--left-out)"
)
CONTRACT_DOC = "docs/contributor/harness-layout-contract.md"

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
    Reason.STANDALONE_ADDED: (
        "fold the test into a harness unit, tests/harness_<topic>/main.rs, as `mod <stem>;`; a "
        "rename of a standalone is refused too, since membership is by path. The grandfather "
        "baseline only shrinks; growing it is superseded (Leo, 2026-07-22)"
    ),
    Reason.CANNOT_DERIVE_DIFF: (
        "no base revision to compare with: run during a merge, on a merge commit, or on a branch "
        "with a `main` ref, or pass --base REV"
    ),
    Reason.METADATA_UNAVAILABLE: (
        "an input the engine reads could not be read, so nothing was checked: fix the named input"
    ),
    Reason.CRATE_SET_DISAGREES: (
        "harness_layout_consolidatable_crates (_HL_CRATES in tests/infra/harness-layout-lib.sh) names "
        "exactly the packages with autotests = false: change both in the same diff"
    ),
    Reason.DEP_INFO_MISSING: f"no complete dep-info names this unit's main.rs as its root: {REBUILD}",
    Reason.DEP_INFO_MISSING_FILE: (
        f"the unit's dep-info lists a file that no longer exists, so it predates the tree: {REBUILD}"
    ),
    Reason.DEP_INFO_STALE: (
        f"a .rs file the unit's dep-info lists is newer than it, so it predates the tree: {REBUILD}"
    ),
    Reason.UNDECLARED_MEMBER: (
        "rustc did not read this tracked file when it compiled the unit: declare it with a bare "
        "`mod <stem>;` in main.rs or in the member that owns it, or delete it. If its mod line carries "
        "an outer #[cfg(...)] that is false on this host, move the gate inside the member as "
        f"`#![cfg(...)]` ({CONTRACT_DOC})"
    ),
    Reason.EXCEEDS_CAP: (
        "split a coherent subtopic into its own unit, tests/harness_<topic>_<subtopic>/main.rs; never "
        "raise CAP_CODE_LINES. The breakdown fields say whether the root, its members or external "
        f"includes dominate ({CONTRACT_DOC})"
    ),
    Reason.STALE_SELECTOR: (
        "a filter's binary() must name a cargo target of the package(s) it is conjoined with. A harness "
        "member's tests run in its unit's binary, so select them as "
        "`binary(harness_<topic>) & test(/^<member>::/)`; prose naming a member must name its unit"
    ),
}


class Shape(enum.Enum):
    """Which test-entry-shape rule an entry or package breaks (the `detail=` value)."""

    MISSING_PATH = "missing-path"
    PATH_SHAPE = "path-shape"
    NAME_MISMATCH = "name-mismatch"
    UNIT_NOT_HARNESS = "unit-not-harness"
    SCOPE_DISAGREES = "scope-disagrees"


class Membership(enum.Enum):
    """Which side of the crate-set agreement a crate is missing from (the `detail=` value)."""

    EXPLICIT_NOT_LISTED = "explicit-not-listed"
    LISTED_NOT_EXPLICIT = "listed-not-explicit"


@dataclass(frozen=True)
class Violation:
    crate: str
    unit: str
    file: str
    reason: Reason
    detail: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class UnitMeasure:
    """One harness unit's size in code lines, attributed to its root, its members and its external includes."""

    crate: str
    unit: str
    src_path: str
    root_lines: int
    module_lines: int
    module_files: int
    external_lines: int
    external_files: int
    data_files: int

    @property
    def code_lines(self) -> int:
        return self.root_lines + self.module_lines + self.external_lines

    def breakdown(self) -> tuple[tuple[str, str], ...]:
        fields = ("root_lines", "module_lines", "module_files", "external_lines", "external_files", "data_files")
        return tuple((field, str(getattr(self, field))) for field in fields)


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
    target_names: frozenset[str]
    binary_ids: frozenset[str] = frozenset()
    """nextest's binary id of each lib, bin and test target (reify_verify.programs.Program.binary_id)."""


@dataclass(frozen=True)
class Metadata:
    """What the engine reads from `cargo metadata`: both roots, and the packages sorted by name."""

    workspace_root: str
    target_directory: str
    packages: tuple[Package, ...]


class TestPathKind(enum.Enum):
    FLAT = "flat"
    HARNESS_UNIT = "harness-unit"
    DIR_UNIT = "dir-unit"


@dataclass(frozen=True)
class TestPath:
    """A test target's path shape and the target name cargo infers from it."""

    kind: TestPathKind
    name: str


def parse_test_path(rel: str) -> TestPath | None:
    """A package-relative path's shape: tests/<stem>.rs, tests/<d>/main.rs, or None for neither."""
    parts = PurePosixPath(rel).parts
    if len(parts) == 2 and parts[0] == "tests" and parts[1].endswith(".rs"):
        return TestPath(TestPathKind.FLAT, PurePosixPath(parts[1]).stem)
    if len(parts) == 3 and parts[0] == "tests" and parts[2] == "main.rs":
        harness = parts[1].startswith("harness_")
        return TestPath(TestPathKind.HARNESS_UNIT if harness else TestPathKind.DIR_UNIT, parts[1])
    return None


def _is_harness_unit_rel(rel: str) -> bool:
    parsed = parse_test_path(rel)
    return parsed is not None and parsed.kind is TestPathKind.HARNESS_UNIT


class InputError(Exception):
    """An input the engine reads is unreadable; `name` names it."""

    def __init__(self, name: str, message: str):
        super().__init__(message)
        self.name = name


class CannotDeriveDiff(Exception):
    """No base revision could be derived or resolved; the message says why."""


@dataclass(frozen=True)
class Report:
    """One run's verdicts: FAILs, advisory WARNs, PASSes, and the SUMMARY's counts beyond units,
    violations and warnings."""

    violations: tuple[Violation, ...]
    units: int = 0
    counts: tuple[tuple[str, int | str], ...] = ()
    warnings: tuple[UnitMeasure, ...] = ()
    passes: tuple[UnitMeasure, ...] = ()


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
    names = frozenset(target["name"] for target in raw["targets"] if "custom-build" not in target["kind"])
    return Package(
        raw["name"], PurePosixPath(manifest_path).parent.as_posix(), manifest_path, targets, names,
        _binary_ids(raw),
    )


def _binary_ids(raw: dict) -> frozenset[str]:
    """nextest's binary id of each of a decoded package's lib, bin and test targets, by the one rule
    reify_verify.programs.target_program holds; its ValueError for an unknown kind reaches read_metadata."""
    found = (programs.target_program(raw["name"], target) for target in raw["targets"])
    return frozenset(program.binary_id for program in found if program is not None)


def read_metadata(root: Path) -> Metadata:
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
        target_directory = metadata["target_directory"]
        packages = tuple(_package(raw, workspace_root) for raw in metadata["packages"])
    except (ValueError, KeyError, TypeError) as error:
        raise InputError("cargo metadata", f"unreadable output: {error!r}") from error
    return Metadata(workspace_root, target_directory, tuple(sorted(packages, key=lambda package: package.name)))


def tracked_files(root: Path) -> frozenset[str]:
    argv = ["git", "-C", str(root), "ls-files", "-z"]
    try:
        result = subprocess.run(argv, capture_output=True, check=False)
    except OSError as error:
        raise InputError("git ls-files", str(error)) from error
    if result.returncode != 0:
        raise InputError("git ls-files", result.stderr.decode(errors="replace"))
    return frozenset(path for path in result.stdout.decode().split("\0") if path)


def read_toml(root: Path, rel: str) -> dict:
    try:
        return tomllib.loads((root / rel).read_text())
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise InputError(rel, str(error)) from error


def read_manifests(root: Path, packages: tuple[Package, ...]) -> dict[Package, dict]:
    return {package: read_toml(root, package.manifest_path) for package in packages}


def read_consolidatable(root: Path) -> frozenset[str]:
    """The consolidatable-crate set, as its owner's harness_layout_consolidatable_crates prints it, one per line."""
    try:
        return frozenset(bashcall.run(CRATE_SET, (), root, os.environ).lines)
    except BashCallError as error:
        raise InputError(CRATE_SET.lib, str(error)) from error


def is_explicit(manifest: dict) -> bool:
    """True when the package lists its test targets itself (`autotests = false`)."""
    return manifest.get("package", {}).get("autotests", True) is False


def _in_package(package_dir: str, rel: str) -> str:
    return rel if package_dir == "." else f"{package_dir}/{rel}"


def _package_relative(package_dir: str, path: str) -> str | None:
    """A workspace-relative `path` relative to the package dir, or None when it lies outside the package."""
    if package_dir == ".":
        return path
    try:
        return PurePosixPath(path).relative_to(package_dir).as_posix()
    except ValueError:
        return None


def package_files(package_dir: str, paths: Iterable[str]) -> Iterator[tuple[str, str]]:
    """Each workspace-relative path inside the package, paired with its package-relative form."""
    prefix = _in_package(package_dir, "")
    return ((path, path[len(prefix):]) for path in paths if path.startswith(prefix))


def is_harness_unit(package_dir: str, path: str) -> bool:
    """A test target at tests/harness_<topic>/main.rs."""
    rel = _package_relative(package_dir, path)
    return rel is not None and _is_harness_unit_rel(rel)


@dataclass(frozen=True)
class Unit:
    """One harness unit: its crate, its target name, and its workspace-relative main.rs."""

    crate: str
    name: str
    src_path: str

    @property
    def dir(self) -> str:
        return PurePosixPath(self.src_path).parent.as_posix()


def harness_units(packages: tuple[Package, ...]) -> tuple[Unit, ...]:
    return tuple(
        Unit(package.name, target.name, target.src_path)
        for package in packages
        for target in package.test_targets
        if is_harness_unit(package.dir, target.src_path)
    )


def registered_violations(
    packages: tuple[Package, ...], tracked: frozenset[str], manifests: dict[Package, dict]
) -> tuple[Violation, ...]:
    violations = []
    ordered = sorted(tracked)
    for package in packages:
        sources = {target.src_path for target in package.test_targets}
        for path, rel in package_files(package.dir, ordered):
            if parse_test_path(rel) is not None and path not in sources:
                violations.append(Violation(package.name, ABSENT, path, Reason.UNREGISTERED_TEST_FILE))
        if is_explicit(manifests[package]):
            for target in package.test_targets:
                if target.src_path not in tracked:
                    violations.append(
                        Violation(package.name, target.name, target.src_path, Reason.ORPHAN_TEST_TARGET)
                    )
    return tuple(violations)


def _has_path(entry: dict) -> bool:
    return "path" in entry


def entry_defect(entry: dict) -> Shape | None:
    """The first shape rule an explicit [[test]] entry breaks, checked in order."""
    if not _has_path(entry):
        return Shape.MISSING_PATH
    path = entry["path"]
    parsed = parse_test_path(path) if isinstance(path, str) else None
    if parsed is None:
        return Shape.PATH_SHAPE
    if entry.get("name") != parsed.name:
        return Shape.NAME_MISMATCH
    if parsed.kind is TestPathKind.DIR_UNIT:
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


def crate_set_violations(
    manifests: dict[Package, dict], consolidatable: frozenset[str]
) -> tuple[Violation, ...]:
    """Every crate the consolidatable set and the autotests = false packages do not agree on."""
    explicit = frozenset(package.name for package, manifest in manifests.items() if is_explicit(manifest))
    missing = [(crate, Membership.EXPLICIT_NOT_LISTED) for crate in explicit - consolidatable]
    missing += [(crate, Membership.LISTED_NOT_EXPLICIT) for crate in consolidatable - explicit]
    return tuple(
        Violation(crate, ABSENT, CRATE_SET_LIB, Reason.CRATE_SET_DISAGREES, (("detail", membership.value),))
        for crate, membership in sorted(missing, key=lambda pair: pair[0])
    )


@dataclass(frozen=True)
class FilterExpression:
    """One nextest filterset string a structured surface carries, located by the key it sits under."""

    file: str
    key: str
    text: str


def _filter_strings(value, key: str) -> Iterator[tuple[str, str]]:
    """Every string under a `filter` or `default-filter` key, with its dotted key ([i] for a list item)."""
    if isinstance(value, dict):
        for name, child in value.items():
            path = f"{key}.{name}" if key else name
            if name in FILTER_KEYS and isinstance(child, str):
                yield path, child
            else:
                yield from _filter_strings(child, path)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from _filter_strings(child, f"{key}[{index}]")


def read_nextest_filters(root: Path) -> tuple[FilterExpression, ...]:
    if not (root / NEXTEST_CONFIG).exists():
        return ()
    config = read_toml(root, NEXTEST_CONFIG)
    return tuple(FilterExpression(NEXTEST_CONFIG, key, text) for key, text in _filter_strings(config, ""))


def read_heavy_filter(root: Path) -> tuple[FilterExpression, ...]:
    """The export as the gate's seam reads it, under an environment that does not already carry it."""
    if not (root / HEAVY_FILTER.lib).exists():
        return ()
    env = {name: value for name, value in os.environ.items() if name != HEAVY_FILTER.name}
    try:
        text = bashcall.read_export(HEAVY_FILTER, root, env)
    except BashCallError as error:
        raise InputError(HEAVY_FILTER.lib, str(error)) from error
    if not text.strip():
        raise InputError(HEAVY_FILTER.lib, f"{HEAVY_FILTER.name} is empty after sourcing")
    return (FilterExpression(HEAVY_FILTER.lib, HEAVY_FILTER.name, text),)


class FilterSyntaxError(ValueError):
    """A filterset string the engine's parser cannot read."""


class Token(enum.Enum):
    OR = "or"
    AND = "and"
    MINUS = "minus"
    NOT = "not"
    OPEN = "("
    CLOSE = ")"
    PREDICATE = "predicate"


OPERATORS = {
    "|": Token.OR, "+": Token.OR, "or": Token.OR,
    "&": Token.AND, "and": Token.AND,
    "-": Token.MINUS,
    "!": Token.NOT, "not": Token.NOT,
    "(": Token.OPEN, ")": Token.CLOSE,
}
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def _predicate_end(text: str, start: int) -> int:
    """The index of the `)` closing a predicate argument that starts at `start`. A /regex/ argument runs to
    the `/)` that ends it, so a `)` inside the regex does not close it."""
    first = len(text) - len(text[start:].lstrip())
    if text.startswith("/", first):
        closing = text.find("/)", first + 1) + 1
    else:
        closing = text.find(")", start)
    if closing <= 0:
        raise FilterSyntaxError(f"unclosed predicate argument at {start}")
    return closing


def filter_tokens(text: str) -> Iterator[tuple[Token, str, str]]:
    """Each token as (kind, predicate name, argument); the names are empty for an operator."""
    at = 0
    while at < len(text):
        if text[at].isspace():
            at += 1
            continue
        word = WORD.match(text, at)
        symbol = word.group() if word else text[at]
        if symbol in OPERATORS:
            yield OPERATORS[symbol], "", ""
            at += len(symbol)
            continue
        if word is None or not text.startswith("(", word.end()):
            raise FilterSyntaxError(f"unexpected {symbol!r} at {at}")
        closing = _predicate_end(text, word.end() + 1)
        yield Token.PREDICATE, symbol, text[word.end() + 1:closing].strip()
        at = closing + 1


@dataclass(frozen=True)
class Parsed:
    """A sub-expression's binary() atoms, each with the package() arguments in scope so far, and its own
    package() argument when the sub-expression is one."""

    atoms: tuple[tuple[str, frozenset[str]], ...]
    package: str | None = None


class FilterParser:
    """Recursive descent over nextest's precedence: not, then and/difference, then or."""

    def __init__(self, text: str):
        self.tokens = list(filter_tokens(text))
        self.at = 0

    def peek(self) -> Token | None:
        return self.tokens[self.at][0] if self.at < len(self.tokens) else None

    def take(self) -> tuple[Token, str, str]:
        if self.at == len(self.tokens):
            raise FilterSyntaxError("unexpected end of expression")
        self.at += 1
        return self.tokens[self.at - 1]

    def parse(self) -> Parsed:
        parsed = self.disjunction()
        if self.at != len(self.tokens):
            raise FilterSyntaxError(f"unexpected {self.tokens[self.at][0].value!r} after a complete expression")
        return parsed

    def disjunction(self) -> Parsed:
        terms = [self.conjunction()]
        while self.peek() is Token.OR:
            self.take()
            terms.append(self.conjunction())
        return terms[0] if len(terms) == 1 else Parsed(tuple(atom for term in terms for atom in term.atoms))

    def conjunction(self) -> Parsed:
        terms = [self.unary()]
        while self.peek() in (Token.AND, Token.MINUS):
            operator, _, _ = self.take()
            term = self.unary()
            terms.append(term if operator is Token.AND else Parsed(term.atoms))
        if len(terms) == 1:
            return terms[0]
        scope = frozenset(term.package for term in terms if term.package is not None)
        return Parsed(tuple((binary, inner | scope) for term in terms for binary, inner in term.atoms))

    def unary(self) -> Parsed:
        kind, name, argument = self.take()
        if kind is Token.NOT:
            return Parsed(self.unary().atoms)
        if kind is Token.OPEN:
            inner = self.disjunction()
            if self.take()[0] is not Token.CLOSE:
                raise FilterSyntaxError("unbalanced parenthesis")
            return inner
        if kind is not Token.PREDICATE:
            raise FilterSyntaxError(f"unexpected {kind.value!r}")
        if name in ("binary", "package") and _is_regex(argument):
            try:
                re.compile(argument[1:-1])
            except re.error as error:
                raise FilterSyntaxError(f"{name}({argument}): {error}") from error
        if name == "binary":
            return Parsed(((argument, frozenset()),))
        return Parsed((), argument if name == "package" else None)


def _is_regex(matcher: str) -> bool:
    return len(matcher) >= 2 and matcher.startswith("/") and matcher.endswith("/")


def name_matches(matcher: str, name: str) -> bool:
    """nextest's name matchers: =equal, ~contains, /regex/, #glob, and a bare argument as a glob."""
    if matcher.startswith("="):
        return name == matcher[1:]
    if matcher.startswith("~"):
        return matcher[1:] in name
    if _is_regex(matcher):
        return re.search(matcher[1:-1], name) is not None
    return fnmatch.fnmatchcase(name, matcher.removeprefix("#"))


@dataclass(frozen=True)
class StructuredAtom:
    """One binary() predicate of a filter expression, with the package() arguments it is conjoined with."""

    file: str
    key: str
    binary_arg: str
    package_args: tuple[str, ...]


def structured_atoms(expressions: Iterable[FilterExpression]) -> tuple[StructuredAtom, ...]:
    atoms = []
    for expression in expressions:
        try:
            parsed = FilterParser(expression.text).parse()
        except FilterSyntaxError as error:
            raise InputError(expression.file, f"{expression.key}: {error}") from error
        atoms += [
            StructuredAtom(expression.file, expression.key, binary, tuple(sorted(scope)))
            for binary, scope in parsed.atoms
        ]
    return tuple(atoms)


def member_stems(units: tuple[Unit, ...], tracked: frozenset[str]) -> frozenset[str]:
    """The stems of the tracked .rs files under each harness unit's directory, other than a main.rs."""
    prefixes = tuple(f"{unit.dir}/" for unit in units)
    return frozenset(
        PurePosixPath(path).stem
        for path in tracked
        if path.endswith(".rs") and path.startswith(prefixes) and PurePosixPath(path).name != "main.rs"
    )


class AtomForm(enum.Enum):
    BINARY = "binary"
    TEST_OPTION = "--test"


@dataclass(frozen=True)
class TextAtom:
    """One `binary(<id>)` or `--test <id>` in a free-text line."""

    file: str
    line: int
    name: str
    form: AtomForm

    @property
    def text(self) -> str:
        return f"binary({self.name})" if self.form is AtomForm.BINARY else f"--test {self.name}"


TEXT_ATOM = re.compile(r"binary\(([A-Za-z_][A-Za-z0-9_]*)\)|--test\s+([A-Za-z_][A-Za-z0-9_]*)")


def free_text_paths(tracked: frozenset[str]) -> tuple[str, ...]:
    return tuple(
        sorted(
            path
            for path in tracked
            if (path.startswith(FREE_TEXT_DIRS) or path in FREE_TEXT_FILES) and path not in FREE_TEXT_EXCLUDED
        )
    )


def read_text_atoms(root: Path, tracked: frozenset[str]) -> tuple[TextAtom, ...]:
    """Every atom in the tracked free-text files; a tracked path missing from the working tree is skipped."""
    atoms = []
    for path in free_text_paths(tracked):
        try:
            data = (root / path).read_bytes()
        except FileNotFoundError:
            continue
        except OSError as error:
            raise InputError(path, str(error)) from error
        for number, line in enumerate(data.decode(errors="replace").split("\n"), start=1):
            for match in TEXT_ATOM.finditer(line):
                binary, option = match.groups()
                form = AtomForm.BINARY if binary else AtomForm.TEST_OPTION
                atoms.append(TextAtom(path, number, binary or option, form))
    return tuple(atoms)


class Rule(enum.Enum):
    """Which stale-selector rule judged an atom (the `rule=` value)."""

    STRUCTURED = "structured"
    FREE_TEXT = "free-text"


def _packages_in_scope(package_args: tuple[str, ...], packages: tuple[Package, ...]) -> tuple[Package, ...]:
    """The workspace packages every one of `package_args` matches; every package when there are none."""
    return tuple(package for package in packages if all(name_matches(arg, package.name) for arg in package_args))


def _names_a_target(atom: StructuredAtom, packages: tuple[Package, ...]) -> bool:
    return any(
        name_matches(atom.binary_arg, name)
        for package in _packages_in_scope(atom.package_args, packages)
        for name in package.target_names
    )


def stale_selector_violations(
    structured: tuple[StructuredAtom, ...],
    packages: tuple[Package, ...],
    text_atoms: tuple[TextAtom, ...],
    stems: frozenset[str],
) -> tuple[Violation, ...]:
    """Every binary() atom that names no target of a package in its scope, then every free-text atom naming a
    member stem. A free-text atom that a structured atom of its file carries is the structured rule's alone."""
    judged = frozenset((atom.file, atom.binary_arg) for atom in structured)
    stale_structured = tuple(
        Violation(
            atom.package_args[0] if len(atom.package_args) == 1 else ABSENT,
            atom.binary_arg,
            atom.file,
            Reason.STALE_SELECTOR,
            (("rule", Rule.STRUCTURED.value), ("atom", f"binary({atom.binary_arg})"), ("key", atom.key)),
        )
        for atom in structured
        if not _names_a_target(atom, packages)
    )
    stale_text = tuple(
        Violation(
            ABSENT,
            atom.name,
            atom.file,
            Reason.STALE_SELECTOR,
            (("rule", Rule.FREE_TEXT.value), ("atom", atom.text), ("line", str(atom.line))),
        )
        for atom in text_atoms
        if atom.name in stems and (atom.file, atom.name) not in judged
    )
    return stale_structured + stale_text


def _value(text: str) -> str:
    """One field value as one shell word, so every line splits with shlex.split."""
    return shlex.quote(" ".join(text.split()))


def render(violation: Violation) -> str:
    detail = "".join(f" {key}={_value(value)}" for key, value in violation.detail)
    return (
        f"{PREFIX} FAIL crate={_value(violation.crate)} unit={_value(violation.unit)} "
        f"file={_value(violation.file)} reason={violation.reason.value}{detail}"
    )


def render_warning(unit_measure: UnitMeasure) -> str:
    return (
        f"{PREFIX} WARN crate={_value(unit_measure.crate)} unit={_value(unit_measure.unit)} "
        f"reason={Reason.APPROACHING_CAP.value} code_lines={unit_measure.code_lines} cap={CAP_CODE_LINES}"
    )


def render_pass(unit_measure: UnitMeasure) -> str:
    breakdown = "".join(f" {key}={value}" for key, value in unit_measure.breakdown())
    return (
        f"{PREFIX} PASS crate={_value(unit_measure.crate)} unit={_value(unit_measure.unit)} "
        f"code_lines={unit_measure.code_lines} cap={CAP_CODE_LINES}{breakdown} "
        f"headroom={CAP_CODE_LINES - unit_measure.code_lines}"
    )


def render_summary(report: Report) -> str:
    counts = "".join(f" {key}={_value(str(value))}" for key, value in report.counts)
    return (
        f"{PREFIX} SUMMARY units={report.units} violations={len(report.violations)} "
        f"warnings={len(report.warnings)}{counts}"
    )


def input_error_report(error: InputError) -> Report:
    detail = (("detail", str(error)),)
    return Report((Violation(ABSENT, ABSENT, error.name, Reason.METADATA_UNAVAILABLE, detail),))


def emit(report: Report) -> None:
    for violation in report.violations:
        print(render(violation))
    for unit_measure in report.warnings:
        print(render_warning(unit_measure))
    for unit_measure in report.passes:
        print(render_pass(unit_measure))
    print(render_summary(report))
    for reason in dict.fromkeys(violation.reason for violation in report.violations):
        if reason in HINTS:
            print(f"[hint] {reason.value}: {HINTS[reason]}", file=sys.stderr)


def check(root: Path) -> Report:
    packages = read_metadata(root).packages
    manifests = read_manifests(root, packages)
    tracked = tracked_files(root)
    consolidatable = read_consolidatable(root)
    units = harness_units(packages)
    structured = structured_atoms(read_nextest_filters(root) + read_heavy_filter(root))
    text_atoms = read_text_atoms(root, tracked)
    stems = member_stems(units, tracked)
    return Report(
        registered_violations(packages, tracked, manifests)
        + entry_shape_violations(manifests)
        + crate_set_violations(manifests, consolidatable)
        + stale_selector_violations(structured, packages, text_atoms, stems),
        units=len(units),
        counts=(
            ("packages", len(packages)),
            ("explicit", sum(is_explicit(manifest) for manifest in manifests.values())),
            ("targets", sum(len(package.test_targets) for package in packages)),
            ("structured_atoms", len(structured)),
            ("text_atoms", len(text_atoms)),
            ("member_stems", len(stems)),
        ),
    )


def _git(root: Path, *args: str) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, check=False)
    except OSError as error:
        raise InputError("git", str(error)) from error


def _resolve_commit(root: Path, rev: str) -> str:
    result = _git(root, "rev-parse", "--verify", "--quiet", f"{rev}^{{commit}}")
    if result.returncode != 0 or not result.stdout.strip():
        raise CannotDeriveDiff(f"{rev} does not name a commit")
    return result.stdout.strip()


def _merge_in_progress(root: Path) -> bool:
    result = _git(root, "rev-parse", "--git-path", "MERGE_HEAD")
    return result.returncode == 0 and (root / result.stdout.strip()).is_file()


def _head_is_merge_commit(root: Path) -> bool:
    result = _git(root, "rev-list", "--parents", "-n1", "HEAD")
    if result.returncode != 0:
        raise CannotDeriveDiff("HEAD has no commit")
    return len(result.stdout.split()) >= 3


def derive_base(root: Path, explicit: str | None) -> str:
    """The base commit: --base, else HEAD during a merge, HEAD^1 on a merge commit, else merge-base(main, HEAD)."""
    if explicit is not None:
        return _resolve_commit(root, explicit)
    if _merge_in_progress(root):
        return _resolve_commit(root, "HEAD")
    if _head_is_merge_commit(root):
        return _resolve_commit(root, "HEAD^1")
    result = _git(root, "merge-base", "main", "HEAD")
    if result.returncode != 0 or not result.stdout.strip():
        raise CannotDeriveDiff(
            "no merge in progress, HEAD is not a merge commit, and main and HEAD have no merge-base"
        )
    return result.stdout.strip()


@dataclass(frozen=True)
class Standalone:
    name: str
    path: str


@dataclass(frozen=True)
class RegistrationSide:
    """One package at one side: its crate, whether cargo discovers tests, its standalones and units."""

    crate: str
    autotests: bool
    standalones: frozenset[Standalone]
    units: int


ABSENT_SIDE = RegistrationSide(ABSENT, True, frozenset(), 0)
GLOB_CHARACTERS = frozenset("*?[")


def _entry_path(entry: dict) -> str:
    """An entry's path, or cargo's first inference for a pathless entry: tests/<name>.rs."""
    path = entry.get("path")
    return path if isinstance(path, str) else f"tests/{entry.get('name')}.rs"


def registration_side(package_dir: str, manifest: dict, discovered: Iterable[str]) -> RegistrationSide:
    """A package's standalones: its non-unit [[test]] paths, plus cargo's discovery when autotests is on.

    `discovered` holds the package's tests/<f>.rs and tests/<d>/main.rs paths, relative to the package.
    """
    try:
        crate = manifest["package"]["name"]
    except (KeyError, TypeError) as error:
        raise InputError(f"{package_dir}/Cargo.toml", "no package.name") from error
    autotests = not is_explicit(manifest)
    targets = {
        PurePosixPath(_entry_path(entry)).as_posix(): entry.get("name", ABSENT)
        for entry in manifest.get("test", [])
    }
    if autotests:
        for rel in discovered:
            parsed = parse_test_path(rel)
            if parsed is not None:
                targets.setdefault(PurePosixPath(rel).as_posix(), parsed.name)
    standalones = frozenset(
        Standalone(str(name), _in_package(package_dir, rel))
        for rel, name in targets.items()
        if not _is_harness_unit_rel(rel)
    )
    units = sum(_is_harness_unit_rel(rel) for rel in targets)
    return RegistrationSide(crate, autotests, standalones, units)


def registration_violations(
    base_view: Mapping[str, RegistrationSide], tree_view: Mapping[str, RegistrationSide], base: str
) -> tuple[Violation, ...]:
    """Every standalone the tree adds to a package with autotests = false at either side."""
    violations = []
    for package_dir, tree in sorted(tree_view.items()):
        before = base_view.get(package_dir, ABSENT_SIDE)
        if tree.autotests and before.autotests:
            continue
        before_paths = {standalone.path for standalone in before.standalones}
        for standalone in sorted(tree.standalones, key=lambda standalone: standalone.path):
            if standalone.path not in before_paths:
                violations.append(
                    Violation(
                        tree.crate, standalone.name, standalone.path, Reason.STANDALONE_ADDED,
                        (("base", base[:12]),),
                    )
                )
    return tuple(violations)


def _parse_toml(name: str, text: str) -> dict:
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        raise InputError(name, str(error)) from error


def _member_dirs(root_manifest: dict, name: str) -> frozenset[str]:
    members = root_manifest.get("workspace", {}).get("members", [])
    for member in members:
        if not isinstance(member, str) or GLOB_CHARACTERS & set(member):
            raise InputError(name, f"unsupported workspace member {member!r}")
    own = {"."} if "package" in root_manifest else set()
    return frozenset({PurePosixPath(member).as_posix() for member in members} | own)


def _discovery(paths: Iterable[str]) -> tuple[str, ...]:
    """The test-file paths among `paths` (relative to a package): tests/<f>.rs and tests/<d>/main.rs."""
    return tuple(path for path in paths if parse_test_path(path) is not None)


class BaseRevision:
    """The base side's files, read from git at one commit."""

    def __init__(self, root: Path, base: str):
        self.root = root
        self.base = base
        listing = _git(root, "ls-tree", "-r", "-z", "--name-only", base)
        if listing.returncode != 0:
            raise InputError(f"git ls-tree {base}", listing.stderr)
        self.paths = frozenset(path for path in listing.stdout.split("\0") if path)

    def manifest(self, rel: str) -> dict | None:
        if rel not in self.paths:
            return None
        shown = _git(self.root, "show", f"{self.base}:{rel}")
        if shown.returncode != 0:
            raise InputError(f"{self.base[:12]}:{rel}", shown.stderr)
        return _parse_toml(f"{self.base[:12]}:{rel}", shown.stdout)

    def package_paths(self, package_dir: str) -> tuple[str, ...]:
        return tuple(rel for _, rel in package_files(package_dir, self.paths))


class WorkingTree:
    """The tree side's files, read from the filesystem."""

    def __init__(self, root: Path):
        self.root = root

    def manifest(self, rel: str) -> dict | None:
        path = self.root / rel
        return read_toml(self.root, rel) if path.is_file() else None

    def package_paths(self, package_dir: str) -> tuple[str, ...]:
        tests = self.root / package_dir / "tests"
        found = [*tests.glob("*.rs"), *tests.glob("*/main.rs")]
        return tuple(path.relative_to(self.root / package_dir).as_posix() for path in found if path.is_file())


def _view(side: BaseRevision | WorkingTree, package_dirs: frozenset[str]) -> dict[str, RegistrationSide]:
    view = {}
    for package_dir in package_dirs:
        manifest = side.manifest(_in_package(package_dir, "Cargo.toml"))
        if manifest is not None:
            discovered = _discovery(side.package_paths(package_dir))
            view[package_dir] = registration_side(package_dir, manifest, discovered)
    return view


def check_registration(root: Path, base: str) -> Report:
    base_side, tree_side = BaseRevision(root, base), WorkingTree(root)
    package_dirs = frozenset()
    for side, name in ((base_side, f"{base[:12]}:Cargo.toml"), (tree_side, "Cargo.toml")):
        root_manifest = side.manifest("Cargo.toml")
        if root_manifest is not None:
            package_dirs |= _member_dirs(root_manifest, name)
    base_view, tree_view = _view(base_side, package_dirs), _view(tree_side, package_dirs)
    scoped = [side for side in tree_view.values() if not side.autotests]
    return Report(
        registration_violations(base_view, tree_view, base),
        units=sum(side.units for side in tree_view.values()),
        counts=(
            ("packages", len(tree_view)),
            ("explicit", len(scoped)),
            ("standalones", sum(len(side.standalones) for side in scoped)),
            ("base", base[:12]),
        ),
    )


def cannot_derive_report(error: CannotDeriveDiff) -> Report:
    detail = (("detail", str(error)),)
    return Report((Violation(ABSENT, ABSENT, ABSENT, Reason.CANNOT_DERIVE_DIFF, detail),))


def _makefile_rules(text: str) -> tuple[tuple[str, tuple[str, ...]], ...]:
    """Each `target: prerequisites` rule; '#' lines dropped, continuations joined, escaped spaces kept."""
    rules = []
    for line in text.replace("\\\n", " ").splitlines():
        if line.startswith("#"):
            continue
        target, separator, rest = line.replace("\\ ", "\0").partition(":")
        if separator:
            words = tuple(word.replace("\0", " ") for word in rest.split())
            rules.append((target.replace("\0", " ").strip(), words))
    return tuple(rules)


def parse_dep_info(text: str) -> tuple[str, ...] | None:
    """The first rule's prerequisites, or None unless an empty rule closes each (a mid-write file is cut)."""
    rules = _makefile_rules(text)
    if not rules:
        return None
    (_, prerequisites), *rest = rules
    closed = {target for target, words in rest if not words}
    return prerequisites if closed.issuperset(prerequisites) else None


def workspace_spellings(workspace_root: str, target_dir: Path) -> tuple[str, ...]:
    """The workspace root as a build recorded it, then as cargo metadata names it: a target dir that
    canon_run.py stamped was built at the canonical path its stamp names, where the tree is mounted."""
    try:
        built_at = read_stamp(target_dir)
    except Refusal as error:
        raise InputError(str(target_dir / STAMP_NAME), str(error)) from error
    return (workspace_root,) if built_at is None else (built_at, workspace_root)


def normalise_prerequisite(entry: str, workspace_roots: tuple[str, ...]) -> str:
    """A dep-info entry made lexically normal, and workspace-relative when it lies under a spelling of the
    workspace root."""
    normal = posixpath.normpath(entry)
    if not posixpath.isabs(normal):
        return normal
    for workspace_root in workspace_roots:
        try:
            return PurePosixPath(normal).relative_to(workspace_root).as_posix()
        except ValueError:
            continue
    return normal


@dataclass(frozen=True)
class DepInfo:
    """One unit's chosen dep-info: its file, that file's mtime, and its normalised prerequisites."""

    path: Path
    mtime_ns: int
    prerequisites: tuple[str, ...]


def _read_candidate(path: Path) -> tuple[str, int]:
    try:
        mtime_ns = path.stat().st_mtime_ns
        return path.read_text(), mtime_ns
    except (OSError, UnicodeDecodeError) as error:
        raise InputError(str(path), str(error)) from error


def locate_dep_info(deps_dir: Path, unit: Unit, workspace_roots: tuple[str, ...]) -> DepInfo | None:
    """The newest complete `<unit>-*.d` whose first prerequisite is the unit's main.rs."""
    found = []
    for candidate in deps_dir.glob(f"{unit.name}-*.d"):
        text, mtime_ns = _read_candidate(candidate)
        prerequisites = parse_dep_info(text)
        if prerequisites is None:
            continue
        normal = tuple(dict.fromkeys(normalise_prerequisite(entry, workspace_roots) for entry in prerequisites))
        if normal and normal[0] == unit.src_path:
            found.append(DepInfo(candidate, mtime_ns, normal))
    return max(found, key=lambda dep_info: dep_info.mtime_ns, default=None)


def _shown(path: Path, root: Path) -> str:
    try:
        return path.relative_to(root).as_posix()
    except ValueError:
        return path.as_posix()


def _mtimes(root: Path, paths: tuple[str, ...]) -> dict[str, int | None]:
    """Each path's mtime, None for a path that does not exist; a relative path is read under root."""
    mtimes = {}
    for path in paths:
        try:
            mtimes[path] = (root / path).stat().st_mtime_ns
        except FileNotFoundError:
            mtimes[path] = None
        except OSError as error:
            raise InputError(path, str(error)) from error
    return mtimes


def prove_fresh(root: Path, deps_dir: Path, unit: Unit, workspace_roots: tuple[str, ...]) -> DepInfo | Violation:
    """The unit's dep-info when it is fresh, else the first of dep-info-missing, -missing-file and -stale."""
    dep_info = locate_dep_info(deps_dir, unit, workspace_roots)
    if dep_info is None:
        return Violation(unit.crate, unit.name, unit.src_path, Reason.DEP_INFO_MISSING)
    detail = (("dep_info", _shown(dep_info.path, root)),)
    mtimes = _mtimes(root, dep_info.prerequisites)
    gone = [path for path, mtime in mtimes.items() if mtime is None]
    if gone:
        return Violation(unit.crate, unit.name, gone[0], Reason.DEP_INFO_MISSING_FILE, detail)
    newer = [path for path, mtime in mtimes.items() if path.endswith(".rs") and mtime > dep_info.mtime_ns]
    if newer:
        newest = max(newer, key=lambda path: mtimes[path])
        return Violation(unit.crate, unit.name, newest, Reason.DEP_INFO_STALE, detail)
    return dep_info


def undeclared_members(unit: Unit, dep_info: DepInfo, tracked_rust: tuple[str, ...]) -> tuple[Violation, ...]:
    """Every tracked .rs under the unit's directory that its fresh dep-info does not list, in tracked_rust's order."""
    listed = frozenset(dep_info.prerequisites)
    prefix = f"{unit.dir}/"
    return tuple(
        Violation(unit.crate, unit.name, path, Reason.UNDECLARED_MEMBER)
        for path in tracked_rust
        if path.startswith(prefix) and path not in listed
    )


def dep_info_violations(
    proofs: Mapping[Unit, DepInfo | Violation], tracked: frozenset[str]
) -> tuple[Violation, ...]:
    """Each unit's freshness failure, or, for a fresh unit, its undeclared members."""
    tracked_rust = tuple(sorted(path for path in tracked if path.endswith(".rs")))
    violations: list[Violation] = []
    for unit, proof in proofs.items():
        if isinstance(proof, Violation):
            violations.append(proof)
        else:
            violations.extend(undeclared_members(unit, proof, tracked_rust))
    return tuple(violations)


def external_sources(unit: Unit, dep_info: DepInfo) -> tuple[str, ...]:
    """The .rs prerequisites outside the unit's directory: compiled into this unit as well as any other."""
    prefix = f"{unit.dir}/"
    return tuple(path for path in dep_info.prerequisites if path.endswith(".rs") and not path.startswith(prefix))


def code_line_count(source: Source) -> int:
    return sum(1 for line in source.lexed if line.strip())


def _unit_measure(unit: Unit, dep_info: DepInfo, code_lines: Mapping[str, int]) -> UnitMeasure:
    prefix = f"{unit.dir}/"
    members = [
        path for path in dep_info.prerequisites
        if path.endswith(".rs") and path != unit.src_path and path.startswith(prefix)
    ]
    external = external_sources(unit, dep_info)
    return UnitMeasure(
        unit.crate,
        unit.name,
        unit.src_path,
        root_lines=code_lines[unit.src_path],
        module_lines=sum(code_lines[path] for path in members),
        module_files=len(members),
        external_lines=sum(code_lines[path] for path in external),
        external_files=len(external),
        data_files=sum(not path.endswith(".rs") for path in dep_info.prerequisites),
    )


def measure_units(root: Path, fresh: Mapping[Unit, DepInfo]) -> tuple[UnitMeasure, ...]:
    """Each fresh unit's code lines, lexing every .rs prerequisite once in one lexer run."""
    rust = sorted({path for dep_info in fresh.values() for path in dep_info.prerequisites if path.endswith(".rs")})
    try:
        sources = lex_files([root / path for path in rust])
    except LexError as error:
        raise InputError("rust lexer", str(error)) from error
    code_lines = {path: code_line_count(sources[root / path]) for path in rust}
    return tuple(_unit_measure(unit, dep_info, code_lines) for unit, dep_info in fresh.items())


def within_cap(unit_measure: UnitMeasure) -> bool:
    return unit_measure.code_lines <= CAP_CODE_LINES


def cap_violations(measures: Iterable[UnitMeasure]) -> tuple[Violation, ...]:
    return tuple(
        Violation(
            unit_measure.crate, unit_measure.unit, unit_measure.src_path, Reason.EXCEEDS_CAP,
            (("code_lines", str(unit_measure.code_lines)), ("cap", str(CAP_CODE_LINES)), *unit_measure.breakdown()),
        )
        for unit_measure in measures
        if not within_cap(unit_measure)
    )


def approaching_cap(measures: Iterable[UnitMeasure]) -> tuple[UnitMeasure, ...]:
    """The units within the cap but at WARN_PCT of it or more: advisory, never a violation."""
    return tuple(
        unit_measure for unit_measure in measures
        if within_cap(unit_measure) and unit_measure.code_lines * 100 >= CAP_CODE_LINES * WARN_PCT
    )


def read_left_out(path: Path, packages: tuple[Package, ...]) -> frozenset[str]:
    """The binary ids a left-out file names; InputError naming the file for a malformed line or an id
    that names no lib, bin or test target of a workspace package."""
    try:
        named = programs.read_programs(path)
    except (OSError, ValueError) as error:
        raise InputError(str(path), str(error)) from error
    known = frozenset().union(*(package.binary_ids for package in packages))
    unknown = next((program.binary_id for program in named if program.binary_id not in known), None)
    if unknown is not None:
        raise InputError(str(path), f"{unknown!r} names no lib, bin or test target of a workspace package")
    return frozenset(program.binary_id for program in named)


def dep_info_report(
    root: Path, target_dir: Path | None, *, with_passes: bool, left_out: Path | None = None
) -> Report:
    """check-dep-info's verdicts: freshness, undeclared members, the cap and its WARN; with_passes adds
    `measure`'s PASS read-out of every unit within the cap. A unit whose binary id `left_out` names is
    skipped and counted (left_out=)."""
    metadata = read_metadata(root)
    left_out_ids = read_left_out(left_out, metadata.packages) if left_out is not None else frozenset()
    tracked = tracked_files(root)
    target = target_dir or Path(metadata.target_directory)
    workspace_roots = workspace_spellings(metadata.workspace_root, target)
    deps_dir = target / "debug" / "deps"
    every_unit = harness_units(metadata.packages)
    units = tuple(unit for unit in every_unit if f"{unit.crate}::{unit.name}" not in left_out_ids)
    proofs = {unit: prove_fresh(root, deps_dir, unit, workspace_roots) for unit in units}
    measures = measure_units(root, {unit: proof for unit, proof in proofs.items() if isinstance(proof, DepInfo)})
    return Report(
        dep_info_violations(proofs, tracked) + cap_violations(measures),
        units=len(every_unit),
        counts=(
            ("measured", len(measures)),
            ("externals", sum(unit_measure.external_files > 0 for unit_measure in measures)),
            ("left_out", len(every_unit) - len(units)),
        ),
        warnings=approaching_cap(measures),
        passes=tuple(filter(within_cap, measures)) if with_passes else (),
    )


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="harness_layout.py", description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    check_parser = commands.add_parser("check", help="every tracked test file is a cargo test target")
    check_parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    registration_parser = commands.add_parser(
        "check-registration", help="the standalone set of an autotests = false package never grows"
    )
    registration_parser.add_argument("--base", help="the base revision (default: derived from git)")
    registration_parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    for name, help_text in (
        ("check-dep-info", "every harness unit's dep-info is fresh, lists every member, and is within the cap"),
        ("measure", "check-dep-info, plus each unit's code lines and headroom (after a build)"),
    ):
        dep_info_parser = commands.add_parser(name, help=help_text)
        dep_info_parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
        dep_info_parser.add_argument(
            "--target-dir", type=Path, help="cargo's target directory (default: cargo metadata's)"
        )
        dep_info_parser.add_argument(
            "--left-out",
            type=Path,
            help="a file naming, one nextest binary id per line, the programs the build did not build; "
            "their harness units are skipped",
        )
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> Report:
    if args.command == "check":
        return check(args.root)
    if args.command in ("check-dep-info", "measure"):
        return dep_info_report(
            args.root, args.target_dir, with_passes=args.command == "measure", left_out=args.left_out
        )
    try:
        base = derive_base(args.root, args.base)
    except CannotDeriveDiff as error:
        return cannot_derive_report(error)
    return check_registration(args.root, base)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    try:
        report = run(args)
    except InputError as error:
        emit(input_error_report(error))
        return EXIT_INPUT_ERROR
    emit(report)
    return EXIT_VIOLATIONS if report.violations else EXIT_CLEAN


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
