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

It also holds the A8.4 programs document (task 12928): ProgramsDocument, the
records it is made of, the per-pass selection hash and selection facts, and
the inputs every program is built from. scripts/describe-test-programs.py
writes a pass's begin and open documents from them; their rules are in
docs/prds/v0_6/skip-unchanged-tests.md, "The programs of a verify".

It holds frozen records and pure functions over a decoded `cargo metadata`
dict, and imports nothing from the planner modules: plan.py and the
scripts that run the naming, build and describe steps
(scripts/name-test-programs.py, scripts/build-test-programs.py,
scripts/describe-test-programs.py) import it. Importing it has no side effect.
"""

import enum
import hashlib
import json
from collections.abc import Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType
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

    @property
    def run_args(self) -> str:
        """The words the run adds to nextest's own: none, or `--no-tests=pass` when a program left out holds a test."""
        return f"{self.directory}/run-args.txt"

    @property
    def begin_document(self) -> str:
        """The A8.4 programs document for `begin`: each program's name, selection and facts, and the launch."""
        return f"{self.directory}/begin.json"

    @property
    def open_document(self) -> str:
        """The A8.4 programs document for `open`: the begin document plus what the build made of each program."""
        return f"{self.directory}/open.json"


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


def built_together(chosen: Iterable[Program], named: Iterable[Program]) -> tuple[Program, ...]:
    """The programs of `named`, a whole pass, that a build of `chosen` builds, in `named`'s order (task 12929).

    A target word names more than one program: `--lib` every library, `--test <n>` and `--bin <n>` that name in
    every package. So a build of `chosen` is this closure of it, which target_args builds exactly.
    """
    chosen, named = tuple(chosen), tuple(named)
    strangers = sorted(program.binary_id for program in set(chosen) - set(named))
    if strangers:
        raise ValueError(f"built_together: {strangers[0]!r} is no program of the pass")
    words = {_target_word(program) for program in chosen}
    return tuple(program for program in named if _target_word(program) in words)


def _target_word(program: Program) -> tuple[ProgramKind, str]:
    """What target_args says of `program`: its kind, and its target's name unless it is a lib."""
    return program.kind, "" if program.kind is ProgramKind.LIB else program.target


NO_PROGRAM_ARGS = ("--examples",)


def target_args(programs: Iterable[Program]) -> tuple[str, ...]:
    """`--lib` once if any lib, `--bin <n>` per distinct bin, `--test <n>` per distinct test name, sorted.

    For no program it is NO_PROGRAM_ARGS: with no target word cargo builds every default target, and
    `--examples` builds none, because pass_programs refuses a pass whose packages hold an example.
    """
    programs = tuple(programs)
    if not programs:
        return NO_PROGRAM_ARGS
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


# --- the A8.4 programs document (df.verify-programs/1) -------------------------------------------

PROGRAMS_SCHEMA = "df.verify-programs/1"
RUST_CLASS = "rust"
PACKAGES_FACT = "packages"

FIXED_BUILD_INPUTS = ("Cargo.lock", "Cargo.toml", "crates/reify-build-utils/native-deps.toml", "rust-toolchain.toml")
"""Files every program is built from, whatever its dep-info names (with every member's Cargo.toml)."""
FIXED_BUILD_INPUT_DIRS = (".cargo",)
"""Directories every program is built from; the files under each are inputs too."""

FILTER_KEYS = frozenset({"filter", "default-filter"})


def _text_map(record: str, field: str, value: Mapping) -> MappingProxyType:
    """A read-only copy of `value`, a map of non-empty str to str; a ValueError naming record and field otherwise."""
    if not isinstance(value, Mapping):
        raise ValueError(f"{record}: {field} {value!r} is not a map")
    for key, item in value.items():
        if not isinstance(key, str) or not key or not isinstance(item, str):
            raise ValueError(f"{record}: {field} entry {key!r}: {item!r} is not a non-empty name and a string")
    return MappingProxyType(dict(value))


def _texts(record: str, field: str, value: Iterable, *, ordered: bool) -> tuple[str, ...]:
    """`value` as a tuple of non-empty, distinct strings (sorted, when `ordered`); a ValueError naming it otherwise."""
    if isinstance(value, (str, bytes)) or not isinstance(value, Iterable):
        raise ValueError(f"{record}: {field} {value!r} is not a list of strings")
    texts = tuple(value)
    for text in texts:
        if not isinstance(text, str) or not text:
            raise ValueError(f"{record}: {field} holds {text!r}, not a non-empty string")
    if len(set(texts)) != len(texts):
        duplicate = next(text for text in texts if texts.count(text) > 1)
        raise ValueError(f"{record}: {field} names {duplicate!r} twice")
    if ordered and list(texts) != sorted(texts):
        raise ValueError(f"{record}: {field} {list(texts)!r} is not sorted")
    return texts


@dataclass(frozen=True)
class Launch:
    """A8.4 launch: the files read by content and the facts that decide how a pass's tests are started."""

    files: tuple[str, ...]
    facts: Mapping[str, str]

    def __post_init__(self):
        object.__setattr__(self, "files", _texts("Launch", "files", self.files, ordered=False))
        object.__setattr__(self, "facts", _text_map("Launch", "facts", self.facts))

    def to_json(self) -> dict:
        return {"files": list(self.files), "facts": dict(self.facts)}


@dataclass(frozen=True)
class BuildInputs:
    """What one build of a program was made from: files by content, directories by the names under them,
    and variables (None: unset). Paths are repo-relative, or absolute outside the checkout."""

    inputs: tuple[str, ...]
    input_dirs: tuple[str, ...]
    input_env: Mapping[str, str | None]

    def __post_init__(self):
        object.__setattr__(self, "inputs", _texts("BuildInputs", "inputs", self.inputs, ordered=True))
        object.__setattr__(self, "input_dirs", _texts("BuildInputs", "input_dirs", self.input_dirs, ordered=True))
        if not isinstance(self.input_env, Mapping):
            raise ValueError(f"BuildInputs: input_env {self.input_env!r} is not a map")
        for key, value in self.input_env.items():
            if not isinstance(key, str) or not key or "=" in key or "\0" in key:
                raise ValueError(f"BuildInputs: input_env name {key!r} is not a variable name")
            if value is not None and not isinstance(value, str):
                raise ValueError(f"BuildInputs: input_env {key!r} is {value!r}, neither a string nor None")
        object.__setattr__(self, "input_env", MappingProxyType(dict(self.input_env)))

    def to_json(self) -> dict:
        return {"inputs": list(self.inputs), "input_dirs": list(self.input_dirs), "input_env": dict(self.input_env)}


@dataclass(frozen=True)
class Built:
    """What `open` is told of a built program: its repo-relative path, its tests, and its inputs when read."""

    path: str
    tests: tuple[str, ...]
    inputs: BuildInputs | None

    def __post_init__(self):
        if not isinstance(self.path, str) or not self.path or self.path.startswith("/"):
            raise ValueError(f"Built: path {self.path!r} is not a non-empty repo-relative path")
        object.__setattr__(self, "tests", _texts("Built", "tests", self.tests, ordered=False))
        if self.inputs is not None and not isinstance(self.inputs, BuildInputs):
            raise ValueError(f"Built: inputs {self.inputs!r} is no BuildInputs")


@dataclass(frozen=True)
class ProgramEntry:
    """One program of a pass, named `<binary id>@<pass>`, with its selection and facts (and, for open, Built)."""

    program: Program
    pass_name: PassName
    selection: str
    facts: Mapping[str, str]
    built: Built | None = None

    def __post_init__(self):
        if "$" in self.name:
            raise ValueError(f"ProgramEntry: name {self.name!r} holds a '$', which A8.4 names refuse")
        if not isinstance(self.selection, str) or not self.selection:
            raise ValueError(f"ProgramEntry {self.name!r}: selection {self.selection!r} is empty")
        object.__setattr__(self, "facts", _text_map(f"ProgramEntry {self.name!r}", "facts", self.facts))
        if PACKAGES_FACT not in self.facts:
            raise ValueError(f"ProgramEntry {self.name!r}: facts {dict(self.facts)!r} have no {PACKAGES_FACT!r}")
        if self.built is not None and not isinstance(self.built, Built):
            raise ValueError(f"ProgramEntry {self.name!r}: built {self.built!r} is no Built")

    @property
    def name(self) -> str:
        return f"{self.program.binary_id}@{self.pass_name.value}"

    def to_json(self) -> dict:
        wire = {"program": self.name, "selection": self.selection, "facts": dict(self.facts)}
        if self.built is not None:
            wire["path"] = self.built.path
            wire["tests"] = list(self.built.tests)
            if self.built.inputs is not None:
                wire.update(self.built.inputs.to_json())
        return wire


_DOCUMENT_KEYS = frozenset({"schema", "class", "launch", "programs"})
_LAUNCH_KEYS = frozenset({"files", "facts"})
_ENTRY_KEYS = frozenset({"program", "selection", "facts"})
_BUILT_KEYS = frozenset({"path", "tests"})
_INPUT_KEYS = frozenset({"inputs", "input_dirs", "input_env"})


def _require_keys(where: str, wire: object, required: frozenset[str], optional: frozenset[str] = frozenset()) -> Mapping:
    if not isinstance(wire, Mapping):
        raise ValueError(f"ProgramsDocument.from_json: {where} {wire!r} is not an object")
    unknown = sorted(set(wire) - required - optional)
    if unknown:
        raise ValueError(f"ProgramsDocument.from_json: {where}.{unknown[0]} is unknown")
    missing = sorted(required - set(wire))
    if missing:
        raise ValueError(f"ProgramsDocument.from_json: {where}.{missing[0]} is missing")
    return wire


@dataclass(frozen=True)
class ProgramsDocument:
    """A8.4's df.verify-programs/1 document of one pass: for begin (no entry built) or open (every entry built)."""

    launch: Launch
    programs: tuple[ProgramEntry, ...]

    def __post_init__(self):
        if not isinstance(self.launch, Launch):
            raise ValueError(f"ProgramsDocument: launch {self.launch!r} is no Launch")
        object.__setattr__(self, "programs", tuple(self.programs))
        names: set[str] = set()
        for entry in self.programs:
            if entry.name in names:
                raise ValueError(f"ProgramsDocument: programs name {entry.name!r} twice")
            names.add(entry.name)
        if len({entry.built is None for entry in self.programs}) > 1:
            raise ValueError("ProgramsDocument: programs mix built and unbuilt entries; a document is begin or open")

    def to_json(self) -> dict:
        return {
            "schema": PROGRAMS_SCHEMA,
            "class": RUST_CLASS,
            "launch": self.launch.to_json(),
            "programs": [entry.to_json() for entry in self.programs],
        }

    @classmethod
    def from_json(cls, wire: object) -> "ProgramsDocument":
        """The document `wire` (decoded JSON) holds; a ValueError naming the field for anything it does not know."""
        top = _require_keys("document", wire, _DOCUMENT_KEYS)
        if top["schema"] != PROGRAMS_SCHEMA:
            raise ValueError(f"ProgramsDocument.from_json: schema {top['schema']!r} is not {PROGRAMS_SCHEMA!r}")
        if top["class"] != RUST_CLASS:
            raise ValueError(f"ProgramsDocument.from_json: class {top['class']!r} is not {RUST_CLASS!r}")
        launch = _require_keys("launch", top["launch"], _LAUNCH_KEYS)
        if not isinstance(top["programs"], list):
            raise ValueError(f"ProgramsDocument.from_json: programs {top['programs']!r} is not a list")
        return cls(
            launch=Launch(files=launch["files"], facts=launch["facts"]),
            programs=tuple(_entry_from_json(f"programs[{index}]", raw) for index, raw in enumerate(top["programs"])),
        )


def _entry_from_json(where: str, raw: object) -> ProgramEntry:
    present = set(raw) if isinstance(raw, Mapping) else set()
    required = _ENTRY_KEYS
    if present & (_BUILT_KEYS | _INPUT_KEYS):
        required |= _BUILT_KEYS
    if present & _INPUT_KEYS:
        required |= _INPUT_KEYS
    fields = _require_keys(where, raw, required)
    name = fields["program"]
    if not isinstance(name, str):
        raise ValueError(f"ProgramsDocument.from_json: {where}.program {name!r} is not a string")
    binary_id, at, pass_value = name.rpartition("@")
    try:
        if not at:
            raise ValueError("has no '@<pass>'")
        program, pass_name = Program.parse(binary_id), PassName(pass_value)
    except ValueError as error:
        raise ValueError(f"ProgramsDocument.from_json: {where}.program {name!r}: {error}") from None
    built = None
    if "path" in fields:
        inputs = None
        if "inputs" in fields:
            inputs = BuildInputs(fields["inputs"], fields["input_dirs"], fields["input_env"])
        built = Built(path=fields["path"], tests=fields["tests"], inputs=inputs)
    return ProgramEntry(program, pass_name, fields["selection"], fields["facts"], built)


def write_document(path: Path, document: ProgramsDocument) -> None:
    """Write `document` at `path` whole as sorted-key JSON and a newline, making its directory first."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    atomicfile.write_text(path, json.dumps(document.to_json(), sort_keys=True, indent=1) + "\n")


def selection_hash(heavy_term: str | None, run_ignored: bool, config_filters: Iterable[tuple[str, str]]) -> str:
    """A8.4 Selection: sha256 over canonical JSON of the heavy term, the run-ignored choice and the config's filters.

    Package terms and retry ids never enter it: they choose among a pass's
    programs, they do not change what a program's tests are.
    """
    canonical = json.dumps(
        {"heavy": heavy_term, "run_ignored": bool(run_ignored), "filters": [[key, text] for key, text in config_filters]},
        sort_keys=True,
        separators=(",", ":"),
    )
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def config_filters(decoded: Mapping) -> tuple[tuple[str, str], ...]:
    """Every string under a `filter` or `default-filter` key of a decoded nextest config, with its dotted key path."""
    return tuple(_filter_strings(decoded, ""))


def _filter_strings(value: object, key: str) -> Iterator[tuple[str, str]]:
    if isinstance(value, Mapping):
        for name, child in value.items():
            path = f"{key}.{name}" if key else name
            if name in FILTER_KEYS and isinstance(child, str):
                yield path, child
            else:
                yield from _filter_strings(child, path)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from _filter_strings(child, f"{key}[{index}]")


def selection_facts(selection: Selection) -> dict[str, str]:
    """The facts a pass's cargo selection decides: profile, packages ('workspace' or the -p list) and features."""
    return {
        "profile": "release" if selection.release else "debug",
        PACKAGES_FACT: "workspace" if selection.packages is None else ",".join(selection.packages),
        "features": ",".join(selection.features),
    }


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
