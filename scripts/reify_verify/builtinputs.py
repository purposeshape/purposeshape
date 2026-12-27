"""builtinputs — what one built test program was built from, read from cargo's own records of that build (task 12928).

It reads cargo 1.96's records in a finished build's profile dir and returns
the program's programs.BuildInputs, or NoInputs(reason) when they cannot be
read: what cannot be decoded is sent to dark-factory's `open` without inputs,
so nothing is recorded about that build and the program is built every time.
The rules are in docs/prds/v0_6/skip-unchanged-tests.md, "The programs of a
verify".

LAYOUT, measured in a lane's target/ (cargo 1.96):
- the test binary `<profile>/deps/<target>-<H>` has its own unit at
  `<profile>/.fingerprint/<package>-<H>`, which holds one `<hashfile>.json`
  record: `deps` is [[package hash, crate name, public, fingerprint u64]...]
  and `local` a list of single-key entries;
- each dep's fingerprint, written as `struct.pack('<Q', fp).hex()`, equals the
  content of exactly one hash file `<dir>/<hashfile>`, whose record is
  `<dir>/<hashfile>.json`. Several builds of one crate sit side by side (other
  features, clippy's check units), so a unit is only ever reached by the hash
  its dependent recorded, never by name or mtime. A hash two hash files hold
  is no answer, except that registry units, which contribute nothing, are
  then all walked (measured: duplicate run-build-script units of crc32fast,
  generic-array and two icu *_data crates);
- a compile unit's `local` is CheckDepInfo{dep_info, checksum: false}: its
  dep-info (scripts/cargo_depinfo.py) lists PACKAGE_ROOT paths, absolute or
  target-relative TARGET_ROOT paths, and env entries;
- a build-script run unit's `local` holds RerunIfChanged{output, paths} and
  RerunIfEnvChanged entries; its `output` file holds the script's
  `cargo:`/`cargo::` lines. A workspace run unit without rerun-if lines is
  rerun on any change to its package (`Precalculated`), which no file list
  expresses, so its programs get no inputs.

Only workspace units contribute; registry units are walked for their deps.
Paths under either spelling of the checkout (the real root, or the canon root
a stamped target was built at) are repo-relative, paths outside stay
absolute, and anything under the target dir is dropped: a generated file's
own inputs are recorded through its build script.

input_env keeps the dep-info env values as recorded and the build scripts'
rerun-if-env-changed names valued from the environment given. It drops the
names cargo itself sets for a compile (CARGO_SET_NAMES, CARGO_SET_PREFIXES)
and those the unit's build script sets with rustc-env: dark-factory compares
each input_env value with the environment of its own `begin`, where those
never appear, so recording one would make every build recording miss.
"""

import functools
import json
import os
import posixpath
import re
import struct
from collections.abc import Iterable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path

import cargo_depinfo

from . import programs

UNIT_DIR = re.compile(r"^(.+)-([0-9a-f]{16})$")
HASH_CONTENT = re.compile(r"^[0-9a-f]{16}$")
DECLARATION = re.compile(r"^cargo::?([A-Za-z0-9_-]+)=(.*)$")
INDEX_SKIPPED_PREFIXES = ("dep-", "output-")
INDEX_SKIPPED_NAMES = frozenset({"invoked.timestamp"})
RECORD_SUFFIX = ".json"
CARGO_SET_NAMES = frozenset({
    "CARGO",
    "CARGO_CRATE_NAME",
    "CARGO_BIN_NAME",
    "CARGO_PRIMARY_PACKAGE",
    "CARGO_TARGET_TMPDIR",
    "CARGO_RUSTC_CURRENT_DIR",
    "OUT_DIR",
})
CARGO_SET_PREFIXES = ("CARGO_PKG_", "CARGO_MANIFEST_", "CARGO_BIN_EXE_")
COMPILE_KIND = "CheckDepInfo"
RUN_KINDS = frozenset({"RerunIfChanged", "RerunIfEnvChanged"})
PRECALCULATED_KIND = "Precalculated"
KNOWN_LOCAL_KINDS = frozenset({COMPILE_KIND, PRECALCULATED_KIND, *RUN_KINDS})
RUN_HASHFILE_PREFIX = "run-build-script-"


@dataclass(frozen=True)
class Checkout:
    """Where the program was built: the real root, every absolute spelling of it, and the real target dir."""

    root: Path
    spellings: tuple[str, ...]
    target_dir: Path


@dataclass(frozen=True)
class NoInputs:
    """A program sent without inputs, and why."""

    reason: str


class _Unreadable(Exception):
    """One unit's records cannot be read as cargo 1.96 writes them."""


@dataclass(frozen=True)
class _Contribution:
    """What one unit adds to every program built from it, placed against one checkout."""

    inputs: frozenset[str]
    input_dirs: frozenset[str]
    env: tuple[tuple[str, str | None], ...]
    declared_env: frozenset[str]
    deps: tuple[tuple[str, str], ...]  # (crate name, fingerprint hex)
    rustc_env: frozenset[str] = frozenset()  # a run unit's rustc-env names


class FingerprintIndex:
    """One profile dir's fingerprint hash files, by content and by unit hash, read once per pass.

    It also caches each unit's decoded contribution, so a lib linked by every
    program of a pass is read once.
    """

    def __init__(self, profile_dir: Path, by_content: Mapping[str, tuple[tuple[str, str], ...]],
                 by_unit_hash: Mapping[str, tuple[str, ...]]):
        self.profile_dir = Path(profile_dir)
        self._by_content = dict(by_content)
        self._by_unit_hash = dict(by_unit_hash)
        self._decoded: dict[tuple, _Contribution | str] = {}

    @classmethod
    def read(cls, profile_dir: Path) -> "FingerprintIndex":
        """The index of `<profile_dir>/.fingerprint`; empty when there is none."""
        profile_dir = Path(profile_dir)
        by_content: dict[str, list[tuple[str, str]]] = {}
        by_unit_hash: dict[str, list[str]] = {}
        fingerprint = profile_dir / ".fingerprint"
        if not fingerprint.is_dir():
            return cls(profile_dir, {}, {})
        for unit in sorted(os.scandir(fingerprint), key=lambda entry: entry.name):
            match = UNIT_DIR.match(unit.name)
            if match is None or not unit.is_dir():
                continue
            by_unit_hash.setdefault(match.group(2), []).append(unit.name)
            for entry in sorted(os.scandir(unit.path), key=lambda entry: entry.name):
                name = entry.name
                if (name in INDEX_SKIPPED_NAMES or name.endswith(RECORD_SUFFIX)
                        or name.startswith(INDEX_SKIPPED_PREFIXES) or not entry.is_file()):
                    continue
                try:
                    content = Path(entry.path).read_text(encoding="ascii").strip()
                except (OSError, UnicodeDecodeError):
                    continue
                if HASH_CONTENT.match(content):
                    by_content.setdefault(content, []).append((unit.name, name))
        return cls(
            profile_dir,
            {content: tuple(found) for content, found in by_content.items()},
            {unit_hash: tuple(found) for unit_hash, found in by_unit_hash.items()},
        )

    def units(self, content: str) -> tuple[tuple[str, str], ...]:
        """Every (unit dir, hash file) whose hash file holds `content`."""
        return self._by_content.get(content, ())

    def unit_dirs(self, unit_hash: str) -> tuple[str, ...]:
        """Every unit dir named `<package>-<unit_hash>`."""
        return self._by_unit_hash.get(unit_hash, ())


def program_inputs(
    binary_rel: str,
    checkout: Checkout,
    packages: Mapping[str, str],
    index: FingerprintIndex,
    fixed_inputs: Iterable[str],
    fixed_dirs: Iterable[str],
    environ: Mapping[str, str],
    extra_inputs: Iterable[str] = (),
) -> programs.BuildInputs | NoInputs:
    """The inputs the program at `binary_rel` (repo-relative, or absolute) was built from, or NoInputs naming why.

    `packages` maps each workspace member's name to its repo-relative dir.
    """
    try:
        return _program_inputs(binary_rel, checkout, packages, index, tuple(fixed_inputs), tuple(fixed_dirs),
                               environ, tuple(extra_inputs))
    except _Unreadable as unreadable:
        return NoInputs(str(unreadable))
    except (OSError, ValueError, KeyError, TypeError) as error:
        return NoInputs(f"{binary_rel}: {type(error).__name__}: {error}")


def _program_inputs(binary_rel, checkout, packages, index, fixed_inputs, fixed_dirs, environ, extra_inputs):
    binary = Path(os.path.normpath(checkout.root / binary_rel))
    match = UNIT_DIR.match(binary.name)
    if match is None or binary.parent.name != "deps":
        raise _Unreadable(f"{binary_rel}: not a `<profile>/deps/<target>-<16 hex>` test binary")
    if os.path.normpath(binary.parent.parent) != os.path.normpath(index.profile_dir):
        raise _Unreadable(f"{binary_rel}: built in {binary.parent.parent}, not the indexed {index.profile_dir}")
    unit_hash = match.group(2)
    dirs = index.unit_dirs(unit_hash)
    if len(dirs) != 1:
        raise _Unreadable(f"{binary_rel}: {len(dirs)} fingerprint dirs for unit hash {unit_hash}: {list(dirs)!r}")
    own_dir = index.profile_dir / ".fingerprint" / dirs[0]
    records = sorted(path.name for path in own_dir.iterdir() if path.name.endswith(RECORD_SUFFIX))
    if len(records) != 1:
        raise _Unreadable(f"{own_dir.name}: {len(records)} fingerprint records, not one: {records!r}")

    context = (checkout, tuple(sorted(packages.items())))
    inputs: set[str] = set()
    input_dirs: set[str] = set()
    env: dict[str, str | None] = {}
    declared_env: set[str] = set()
    pending = [(dirs[0], records[0].removesuffix(RECORD_SUFFIX))]
    seen: set[tuple[str, str]] = set()
    while pending:
        unit = pending.pop()
        if unit in seen:
            continue
        seen.add(unit)
        contribution = _contribution(index, unit, checkout, packages, context)
        inputs |= contribution.inputs
        input_dirs |= contribution.input_dirs
        for name, value in contribution.env:
            _merge_env(env, name, value, unit[0])
        declared_env |= contribution.declared_env
        for crate, content in contribution.deps:
            found = index.units(content)
            if len(found) != 1 and not (found and all(_registry(packages, d) for d, _ in found)):
                raise _Unreadable(
                    f"{unit[0]}: dep {crate} fingerprint {content} matches {len(found)} hash files, not one: "
                    f"{[f'{d}/{f}' for d, f in found]!r}"
                )
            pending.extend(found)
    for name in sorted(declared_env):
        _merge_env(env, name, environ.get(name), "rerun-if-env-changed")

    for path in (*fixed_inputs, *extra_inputs):
        inputs.add(path)
    for directory in sorted(set(packages.values())):
        inputs.add(posixpath.normpath(posixpath.join(directory, "Cargo.toml")))
    for directory in fixed_dirs:
        input_dirs.add(directory)
        inputs |= set(_files_under(checkout.root / directory, directory))
    return programs.BuildInputs(tuple(sorted(inputs)), tuple(sorted(input_dirs)), env)


def _registry(packages: Mapping[str, str], dirname: str) -> bool:
    """Whether the unit dir `dirname` belongs to a package outside the workspace."""
    return UNIT_DIR.match(dirname).group(1) not in packages


def _merge_env(env: dict[str, str | None], name: str, value: str | None, where: str) -> None:
    if name in env and env[name] != value:
        raise _Unreadable(f"{where}: {name} is {value!r} here and {env[name]!r} elsewhere in one build")
    env[name] = value


def _contribution(index: FingerprintIndex, unit: tuple[str, str], checkout: Checkout,
                  packages: Mapping[str, str], context: tuple) -> _Contribution:
    key = (unit, context)
    cached = index._decoded.get(key)
    if cached is None:
        try:
            cached = _decode_unit(index, unit, checkout, packages, context)
        except _Unreadable as unreadable:
            cached = str(unreadable)
        except (OSError, ValueError, KeyError, TypeError) as error:
            cached = f"{unit[0]}/{unit[1]}: {type(error).__name__}: {error}"
        index._decoded[key] = cached
    if isinstance(cached, str):
        raise _Unreadable(cached)
    return cached


def _decode_unit(index, unit, checkout, packages, context) -> _Contribution:
    dirname, hashfile = unit
    record_path = index.profile_dir / ".fingerprint" / dirname / f"{hashfile}{RECORD_SUFFIX}"
    record = _read_json(record_path)
    if not isinstance(record, dict) or not isinstance(record.get("deps"), list) \
            or not isinstance(record.get("local"), list):
        raise _Unreadable(f"{dirname}/{hashfile}{RECORD_SUFFIX}: not one JSON object with `deps` and `local` lists")
    deps = tuple(_dep(dirname, entry) for entry in record["deps"])
    local = [_local_entry(dirname, entry) for entry in record["local"]]
    package = UNIT_DIR.match(dirname).group(1)
    if package not in packages:
        return _Contribution(frozenset(), frozenset(), (), frozenset(), deps)
    package_dir = packages[package]
    kinds = {kind for kind, _ in local}
    if COMPILE_KIND in kinds:
        if len(local) != 1:
            raise _Unreadable(f"{dirname}/{hashfile}: CheckDepInfo beside other local entries: {sorted(kinds)!r}")
        rustc_env = set()
        for _crate, content in deps:
            found = index.units(content)
            if len(found) == 1 and found[0][1].startswith(RUN_HASHFILE_PREFIX):
                rustc_env |= _contribution(index, found[0], checkout, packages, context).rustc_env
        return _compile_contribution(dirname, local[0][1], package_dir, deps, checkout, frozenset(rustc_env))
    if kinds & RUN_KINDS:
        return _run_contribution(index, dirname, local, package_dir, deps, checkout)
    raise _Unreadable(
        f"{dirname}/{hashfile}: a workspace unit with local {sorted(kinds)!r}: cargo reruns it on any change "
        "to its package, which no file list expresses"
    )


def _read_json(path: Path) -> object:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise _Unreadable(f"{path.parent.name}/{path.name}: not a readable JSON record ({error})") from None


def _dep(dirname: str, entry: object) -> tuple[str, str]:
    if not (isinstance(entry, list) and len(entry) == 4 and isinstance(entry[1], str)
            and isinstance(entry[3], int) and not isinstance(entry[3], bool) and 0 <= entry[3] < 2 ** 64):
        raise _Unreadable(f"{dirname}: deps entry {entry!r} is not [hash, crate, public, u64 fingerprint]")
    return entry[1], struct.pack("<Q", entry[3]).hex()


def _local_entry(dirname: str, entry: object) -> tuple[str, object]:
    if not (isinstance(entry, dict) and len(entry) == 1):
        raise _Unreadable(f"{dirname}: local entry {entry!r} is not a single-key object")
    kind, body = next(iter(entry.items()))
    if kind not in KNOWN_LOCAL_KINDS:
        raise _Unreadable(f"{dirname}: unknown local kind {kind!r}: cargo's fingerprint format changed")
    return kind, body


def _inside_target(rel: object) -> bool:
    return isinstance(rel, str) and bool(rel) and not rel.startswith("/") and ".." not in rel.split("/")


def _compile_contribution(dirname, check, package_dir, deps, checkout, rustc_env) -> _Contribution:
    dep_info = check.get("dep_info") if isinstance(check, dict) else None
    checksum = check.get("checksum") if isinstance(check, dict) else None
    if not _inside_target(dep_info):
        raise _Unreadable(f"{dirname}: CheckDepInfo dep_info {dep_info!r} is not a relative path inside the target")
    if checksum is not False:
        raise _Unreadable(f"{dirname}: CheckDepInfo checksum {checksum!r} is not false: a checksum-judged unit")
    path = checkout.target_dir / dep_info
    try:
        info = cargo_depinfo.decode(path.read_bytes())
        entries = cargo_depinfo.env_entries(info)
    except OSError as error:
        raise _Unreadable(f"{dep_info}: unreadable dep-info ({error})") from None
    except cargo_depinfo.Undecodable as error:
        raise _Unreadable(f"{dep_info}: {type(error).__name__}: {error}") from None
    inputs = set()
    for entry in info.entries:
        try:
            text = entry.path.decode("utf-8")
        except UnicodeDecodeError:
            raise _Unreadable(f"{dep_info}: a path {entry.path!r} that is not UTF-8") from None
        if entry.path_type is cargo_depinfo.PathType.PACKAGE_ROOT:
            placed = _place(checkout, _under_root(checkout, package_dir, text))
        elif text.startswith("/"):
            placed = _place(checkout, posixpath.normpath(text))
        else:
            placed = None  # relative to the target dir: generated
        if placed is not None:
            inputs.add(placed)
    env = tuple(
        (entry.key, entry.value) for entry in entries
        if not _cargo_set(entry.key) and entry.key not in rustc_env
    )
    return _Contribution(frozenset(inputs), frozenset({package_dir}), env, frozenset(), deps)


def _cargo_set(name: str) -> bool:
    return name in CARGO_SET_NAMES or name.startswith(CARGO_SET_PREFIXES)


@dataclass(frozen=True)
class _Declarations:
    changed: tuple[str, ...]
    env: tuple[str, ...]
    rustc_env: frozenset[str]


def _run_declarations(index, dirname, output_rel, checkout) -> _Declarations:
    if output_rel is None:
        output_rel = posixpath.join(
            os.path.relpath(index.profile_dir, checkout.target_dir), "build", dirname, "output"
        )
    path = checkout.target_dir / output_rel
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise _Unreadable(f"{dirname}: build-script output {output_rel} unreadable ({error})") from None
    changed, env, rustc_env = [], [], set()
    for line in text.splitlines():
        match = DECLARATION.match(line)
        if match is None:
            continue
        key, value = match.groups()
        if key == "rerun-if-changed":
            changed.append(value)
        elif key == "rerun-if-env-changed":
            env.append(value)
        elif key == "rustc-env":
            rustc_env.add(value.split("=", 1)[0])
    return _Declarations(tuple(changed), tuple(env), frozenset(rustc_env))


def _run_contribution(index, dirname, local, package_dir, deps, checkout) -> _Contribution:
    output_rel = None
    for kind, body in local:
        if kind == "RerunIfChanged":
            output = body.get("output") if isinstance(body, dict) else None
            if not _inside_target(output):
                raise _Unreadable(f"{dirname}: RerunIfChanged output {output!r} is not a relative path inside the target")
            output_rel = output
    declarations = _run_declarations(index, dirname, output_rel, checkout)
    if not declarations.changed and not declarations.env:
        raise _Unreadable(
            f"{dirname}: its build script declares no rerun-if-changed or rerun-if-env-changed, so cargo reruns "
            "it on any change to its package, which no file list expresses"
        )
    inputs, input_dirs = set(), set()
    for declared in declarations.changed:
        absolute = posixpath.normpath(declared) if declared.startswith("/") \
            else _under_root(checkout, package_dir, declared)
        placed = _place(checkout, absolute)
        if placed is None:
            continue
        real = checkout.root / placed if not placed.startswith("/") else Path(placed)
        if real.is_dir():
            input_dirs.add(placed)
            inputs |= set(_files_under(real, placed))
        elif real.exists():
            inputs.add(placed)
        else:
            raise _Unreadable(f"{dirname}: rerun-if-changed={declared} does not exist, so cargo reruns it every build")
    return _Contribution(frozenset(inputs), frozenset(input_dirs), (), frozenset(declarations.env), deps,
                         declarations.rustc_env)


def _under_root(checkout: Checkout, package_dir: str, path: str) -> str:
    """`path`, relative to the package dir, as an absolute normalised path under the real root."""
    return posixpath.normpath(posixpath.join(str(checkout.root), package_dir, path))


@functools.lru_cache(maxsize=16)
def _target_spellings(checkout: Checkout) -> tuple[str, ...]:
    target = os.path.normpath(checkout.target_dir)
    root = os.path.normpath(checkout.root)
    spellings = [target]
    if target == root or target.startswith(root + "/"):
        rel = os.path.relpath(target, root)
        spellings += [posixpath.join(spelling, rel) for spelling in checkout.spellings]
    return tuple(spellings)


def _place(checkout: Checkout, absolute: str) -> str | None:
    """A normalised absolute path as an input: None under the target dir, repo-relative inside the checkout,
    else itself."""
    for target in _target_spellings(checkout):
        if absolute == target or absolute.startswith(target + "/"):
            return None
    for spelling in (*checkout.spellings, os.path.normpath(checkout.root)):
        if absolute == spelling:
            return "."
        if absolute.startswith(spelling.rstrip("/") + "/"):
            return absolute[len(spelling.rstrip("/")) + 1:]
    return absolute


def _files_under(real: Path, placed: str) -> Iterator[str]:
    """Every file beneath the directory `real`, spelled under its placed name `placed`."""
    for directory, subdirs, files in os.walk(real):
        subdirs.sort()
        rel = os.path.relpath(directory, real)
        for name in sorted(files):
            yield posixpath.normpath(posixpath.join(placed, rel, name))
