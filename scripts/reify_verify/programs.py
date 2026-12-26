"""programs — name a Rust test pass's programs, and the files the pass's steps share (task 12926).

A test pass (debug, release, debug+gui) runs in steps: name its programs,
build them, list their tests, run them. This module is the naming, and the
single home of the files those steps hand each other (PassFiles).

A program is a test binary nextest knows by its binary id: a lib is `<pkg>`,
a bin `<pkg>::bin/<name>`, an integration test `<pkg>::<name>`. A target is a
program of a pass iff it is a lib, bin or integration-test target of a
selected package with `test = true`, and every one of its required features
is enabled. Enabled means the pass's own `--features` that the package
declares, plus `default`, closed over the package's `[features]` table. That
is the set a default `cargo nextest run <selector>` builds, and target_args
turns it into the target words (`--lib`, `--bin <n>`, `--test <n>`) that
build exactly it.

Every shape the rule cannot reproduce exactly is refused with a ValueError
naming the target, package or line, never guessed at, because a guess could
silently drop or add a test: an untested lib or bin (explicit target words
ignore `test`), an example, tested or not (a default test build compiles
every one), a tested bench, a `dep/feature` required feature, `--features`
with `--workspace`, a package that is no workspace member, a target word
that would also build a same-named target that is no program, and a
required-features target whose package another member enables features on
(feature unification the table cannot see).

It holds frozen records and pure functions over a decoded `cargo metadata`
dict, and imports nothing from the planner modules: plan.py and the two
scripts that run the naming and build steps (scripts/name-test-programs.py,
scripts/build-test-programs.py) import it. Importing it has no side effect.
"""

import enum
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import ClassVar

from . import atomicfile


class PassName(enum.StrEnum):
    """A Rust test pass, by the skip-unchanged-tests PRD's (A8) name."""

    DEBUG = "debug"
    RELEASE = "release"
    DEBUG_GUI = "debug+gui"


@dataclass(frozen=True)
class PassFiles:
    """The files a pass's naming, build, listing and run steps share, at fixed paths under the tree.

    Each is written before it is read in the same run, so a copy a warm lane
    carried over is never read.
    """

    pass_name: PassName
    ROOT: ClassVar[str] = "target/reify-verify"

    @property
    def directory(self) -> str:
        return f"{self.ROOT}/{self.pass_name.value}"

    @property
    def programs(self) -> str:
        """The pass's programs, one binary id per line: the build's targets."""
        return f"{self.directory}/programs.txt"

    @property
    def left_out(self) -> str:
        """The workspace's programs this pass does not build, one binary id per line."""
        return f"{self.directory}/left-out.txt"

    @property
    def binaries(self) -> str:
        """nextest's binaries metadata from the build (`--binaries-metadata`)."""
        return f"{self.directory}/binaries.json"

    @property
    def cargo_metadata(self) -> str:
        """The cargo metadata the listing and run read with the binaries metadata (`--cargo-metadata`)."""
        return f"{self.directory}/cargo-metadata.json"

    @property
    def tests(self) -> str:
        """The listing's JSON: the tests the run's filter selects."""
        return f"{self.directory}/tests.json"


class ProgramKind(enum.Enum):
    LIB = "lib"
    BIN = "bin"
    TEST = "test"


LIB_TARGET_KINDS = frozenset({"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"})
EXAMPLE_KIND = "example"
BENCH_KIND = "bench"
BUILD_SCRIPT_KIND = "custom-build"


@dataclass(frozen=True)
class Program:
    """One test binary. A lib's id names only its package, so a LIB program's target is its package name."""

    package: str
    kind: ProgramKind
    target: str

    def __post_init__(self):
        for field, value in (("package", self.package), ("target", self.target)):
            if not value or "::" in value or "/" in value or any(c.isspace() for c in value):
                raise ValueError(f"Program: {field} {value!r} is not a cargo name")
        if self.kind is ProgramKind.LIB and self.target != self.package:
            raise ValueError(
                f"Program: a lib is named by its package, so its target is {self.package!r}, not {self.target!r}"
            )

    @property
    def binary_id(self) -> str:
        match self.kind:
            case ProgramKind.LIB:
                return self.package
            case ProgramKind.BIN:
                return f"{self.package}::bin/{self.target}"
            case ProgramKind.TEST:
                return f"{self.package}::{self.target}"
        raise TypeError(f"Program: not a ProgramKind: {self.kind!r}")

    @classmethod
    def parse(cls, binary_id: str) -> "Program":
        """The program nextest's `binary_id` names; a ValueError naming it for any other form."""

        def refuse(why: str) -> ValueError:
            return ValueError(f"Program.parse: {binary_id!r} {why}")

        if not binary_id:
            raise refuse("is empty")
        if any(c.isspace() for c in binary_id):
            raise refuse("holds whitespace")
        package, separator, rest = binary_id.partition("::")
        if not package:
            raise refuse("names no package")
        if not separator:
            kind, target = ProgramKind.LIB, package
        elif not rest:
            raise refuse("names no target after `::`")
        elif "::" in rest:
            raise refuse("has more than one `::`")
        elif rest.startswith("bin/"):
            kind, target = ProgramKind.BIN, rest.removeprefix("bin/")
        elif "/" in rest:
            raise refuse("is no lib, bin or integration-test id (an example or bench is no program)")
        else:
            kind, target = ProgramKind.TEST, rest
        try:
            return cls(package, kind, target)
        except ValueError as error:
            raise refuse(f"is malformed: {error}") from None


@dataclass(frozen=True)
class Selection:
    """A pass's cargo selection: its packages (None for the workspace), its features, its profile."""

    packages: tuple[str, ...] | None
    features: tuple[str, ...]
    release: bool

    def __post_init__(self):
        if self.packages is not None and not self.packages:
            raise ValueError("Selection: a package selection names at least one package")


WORKSPACE = Selection(packages=None, features=(), release=False)


def parse_cargo_args(argv: Sequence[str]) -> Selection:
    """The Selection a test pass's cargo words name: `--workspace` or `-p <pkg>`..., `--release`, `--features f`.

    Any other word is refused, named, and so is a selection naming both
    `--workspace` and a package, or neither.
    """
    packages: list[str] = []
    features: list[str] = []
    release = False
    workspace = False
    words = list(argv)
    index = 0

    def value_of(flag: str) -> str:
        if index + 1 >= len(words) or not words[index + 1] or words[index + 1].startswith("-"):
            raise ValueError(f"parse_cargo_args: {flag} takes a value")
        return words[index + 1]

    while index < len(words):
        word = words[index]
        if word == "--workspace":
            workspace = True
        elif word == "--release":
            release = True
        elif word in ("-p", "--package"):
            packages.append(value_of(word))
            index += 1
        elif word.startswith("--package="):
            packages.append(word.removeprefix("--package="))
        elif word == "--features":
            features.extend(_split_features(value_of(word)))
            index += 1
        elif word.startswith("--features="):
            features.extend(_split_features(word.removeprefix("--features=")))
        else:
            raise ValueError(f"parse_cargo_args: unknown word {word!r} in {' '.join(words)!r}")
        index += 1
    if workspace and packages:
        raise ValueError(f"parse_cargo_args: --workspace together with -p in {' '.join(words)!r}")
    if not workspace and not packages:
        raise ValueError(f"parse_cargo_args: no --workspace and no -p in {' '.join(words)!r}")
    if any(not name for name in packages):
        raise ValueError(f"parse_cargo_args: an empty package name in {' '.join(words)!r}")
    return Selection(packages=None if workspace else tuple(packages), features=tuple(features), release=release)


def split_script_argv(argv: Sequence[str]) -> tuple[list[str], bool, list[str]]:
    """The naming and build scripts' argv, split at its first `--`: (their own words, whether `--` was
    there, the cargo words after it). With no `--`, every word is the script's own."""
    words = list(argv)
    if "--" not in words:
        return words, False, []
    index = words.index("--")
    return words[:index], True, words[index + 1 :]


def _split_features(value: str) -> list[str]:
    return [feature for feature in value.replace(",", " ").split() if feature]


def pass_programs(metadata: Mapping, selection: Selection) -> tuple[Program, ...]:
    """The programs of the pass `selection` names over `metadata`, sorted by binary id."""
    members = _members(metadata)
    if selection.packages is None:
        if selection.features:
            raise ValueError(
                f"pass_programs: --features {','.join(selection.features)} with --workspace: "
                "which members it enables is not expressible here; name the packages"
            )
        selected = [members[name] for name in sorted(members)]
    else:
        unknown = [name for name in selection.packages if name not in members]
        if unknown:
            raise ValueError(f"pass_programs: package {unknown[0]!r} is no workspace member")
        selected = [members[name] for name in dict.fromkeys(selection.packages)]
    for feature in selection.features:
        if "/" in feature or feature.startswith("dep:"):
            raise ValueError(f"pass_programs: --features {feature!r} names a dependency's feature")

    found: list[Program] = []
    others: list[tuple[str, ProgramKind, str]] = []
    for package in selected:
        name = package["name"]
        enabled = _enabled_features(package, selection.features)
        for target in package["targets"]:
            program = target_program(name, target)
            if program is None:
                _refuse_default_built_non_program(name, target)
                continue
            kind = program.kind
            target_name = target["name"]
            required = list(target.get("required-features") or ())
            dependency_feature = next((f for f in required if "/" in f or f.startswith("dep:")), None)
            if dependency_feature is not None:
                raise ValueError(
                    f"pass_programs: target {target_name!r} of {name!r} requires the dependency feature "
                    f"{dependency_feature!r}, which no package feature table decides"
                )
            if not target["test"]:
                if kind is not ProgramKind.TEST:
                    raise ValueError(
                        f"pass_programs: {kind.value} target {target_name!r} of {name!r} has test = false, "
                        f"which an explicit --{kind.value} ignores"
                    )
                others.append((name, kind, target_name))
                continue
            if all(feature in enabled for feature in required):
                found.append(program)
                continue
            enabler = _feature_enabler(metadata, name)
            if enabler is not None:
                raise ValueError(
                    f"pass_programs: target {target_name!r} of {name!r} requires {required!r}, and {enabler!r} "
                    f"enables features on {name!r}, which feature unification could add"
                )
            others.append((name, kind, target_name))
    _refuse_inexact_words(found, others)
    return tuple(sorted(found, key=lambda program: program.binary_id))


def left_out(metadata: Mapping, programs: Iterable[Program]) -> tuple[Program, ...]:
    """The workspace pass's programs that `programs` does not name, sorted by binary id."""
    named = set(programs)
    return tuple(program for program in pass_programs(metadata, WORKSPACE) if program not in named)


def target_args(programs: Iterable[Program]) -> tuple[str, ...]:
    """`--lib` once if any lib, `--bin <n>` per distinct bin, `--test <n>` per distinct test name, sorted."""
    programs = tuple(programs)
    lib = ("--lib",) if any(program.kind is ProgramKind.LIB for program in programs) else ()
    bins = sorted({program.target for program in programs if program.kind is ProgramKind.BIN})
    tests = sorted({program.target for program in programs if program.kind is ProgramKind.TEST})
    return (
        *lib,
        *(word for name in bins for word in ("--bin", name)),
        *(word for name in tests for word in ("--test", name)),
    )


def write_programs(path: Path, programs: Iterable[Program]) -> None:
    """Write `programs` at `path` whole, one binary id per line, sorted, making its directory first."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    atomicfile.write_text(path, "".join(f"{binary_id}\n" for binary_id in sorted(p.binary_id for p in programs)))


def read_programs(path: Path) -> tuple[Program, ...]:
    """The programs a programs file names, in file order; a ValueError naming the file and line otherwise."""
    path = Path(path)
    found: list[Program] = []
    seen: set[str] = set()
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        try:
            program = Program.parse(line)
        except ValueError as error:
            raise ValueError(f"{path}: line {number}: {error}") from None
        if program.binary_id in seen:
            raise ValueError(f"{path}: line {number}: {line!r} is named twice")
        seen.add(program.binary_id)
        found.append(program)
    return tuple(found)


def _members(metadata: Mapping) -> dict[str, Mapping]:
    """The workspace's packages by name."""
    member_ids = set(metadata["workspace_members"])
    return {package["name"]: package for package in metadata["packages"] if package["id"] in member_ids}


def target_program(package: str, target: Mapping) -> Program | None:
    """The program a decoded `cargo metadata` target of `package` is, whatever its `test` flag; None for one never a program.

    The single home of the target-to-program rule: pass_programs and
    harness_layout's left-out check both read it. A lib target (any of
    LIB_TARGET_KINDS) is named by its package, a bin or integration test by
    its own name. An example, bench or build script is no program. A target
    of any other kind is refused, named, never guessed at.
    """
    kinds = set(target["kind"])
    if kinds & LIB_TARGET_KINDS:
        return Program(package, ProgramKind.LIB, package)
    if "bin" in kinds:
        return Program(package, ProgramKind.BIN, target["name"])
    if "test" in kinds:
        return Program(package, ProgramKind.TEST, target["name"])
    if kinds & {EXAMPLE_KIND, BENCH_KIND, BUILD_SCRIPT_KIND}:
        return None
    raise ValueError(f"target_program: target {target['name']!r} of {package!r} has unknown kind {sorted(kinds)!r}")


def _refuse_default_built_non_program(package: str, target: Mapping) -> None:
    """Refuse what a default test build compiles that is no program: every example, and a tested bench."""
    kinds = set(target["kind"])
    if EXAMPLE_KIND in kinds:
        raise ValueError(
            f"pass_programs: example target {target['name']!r} of {package!r}: a default test build compiles "
            "every example, and no target word here does"
        )
    if BENCH_KIND in kinds and target["test"]:
        raise ValueError(
            f"pass_programs: bench target {target['name']!r} of {package!r} has test = true, "
            "and no target word here builds it"
        )


def _enabled_features(package: Mapping, requested: Iterable[str]) -> frozenset[str]:
    """The package's features a build enables: the requested ones it declares, and `default`, closed over its table.

    A `dep:x` value enables a dependency, no feature. A `x/f` value also
    enables the feature `x` when the table declares one (an optional
    dependency's implicit feature); `x?/f` does not.
    """
    table: Mapping[str, Sequence[str]] = package.get("features") or {}
    pending = [feature for feature in (*requested, "default") if feature in table]
    enabled: set[str] = set()
    while pending:
        feature = pending.pop()
        if feature in enabled:
            continue
        enabled.add(feature)
        for value in table.get(feature, ()):
            if value.startswith("dep:"):
                continue
            head = value.split("/", 1)[0]
            if head.endswith("?"):
                continue
            if head in table:
                pending.append(head)
    return frozenset(enabled)


def _feature_enabler(metadata: Mapping, package: str) -> str | None:
    """The first workspace member whose dependency on `package` enables features on it, or None."""
    for member in _members(metadata).values():
        if member["name"] == package:
            continue
        keys = set()
        for dependency in member.get("dependencies") or ():
            if dependency["name"] != package:
                continue
            if dependency.get("features"):
                return member["name"]
            keys.add(dependency.get("rename") or dependency["name"])
        for values in (member.get("features") or {}).values():
            for value in values:
                head = value.split("/", 1)[0].removesuffix("?")
                if "/" in value and head in keys:
                    return member["name"]
    return None


def _refuse_inexact_words(found: list[Program], others: list[tuple[str, ProgramKind, str]]) -> None:
    """Refuse a target word that would also build a selected package's target that is no program."""
    bins = {program.target for program in found if program.kind is ProgramKind.BIN}
    tests = {program.target for program in found if program.kind is ProgramKind.TEST}
    for package, kind, target in others:
        word = {ProgramKind.BIN: bins, ProgramKind.TEST: tests}.get(kind, set())
        if target in word:
            raise ValueError(
                f"pass_programs: --{kind.value} {target} would also build {kind.value} target {target!r} "
                f"of {package!r}, which is no program of this pass"
            )
