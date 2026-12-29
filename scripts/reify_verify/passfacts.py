"""passfacts — what the host contributes to how a Rust test pass's programs are built and started (task 12928).

Each function states one part of a pass's A8.4 programs document, or says
what it cannot state (Unstated, naming the command or file). A pass whose
facts, launch or config filters cannot be stated sends no document at all:
facts left out of a build recording could let one match wrongly. The rules
are in docs/prds/v0_6/skip-unchanged-tests.md, "The programs of a verify".

Tool facts (pass_facts): the whole `rustc -vV`, run at the repo root so
rust-toolchain.toml picks the toolchain, and the first `--version` line of
the C++ compiler ($CXX or c++), the C compiler ($CC or cc) and the linker
(ld). Each probe runs under the given environment with a short timeout.

Flag facts: canonical JSON of the set variables that change what cargo
builds (FLAG_NAMES, CARGO_PROFILE_*, CARGO_TARGET_*_RUSTFLAGS/_LINKER).
CARGO_TARGET_DIR is not one: where a build lands changes no program.

Native facts: the sha256 of environment.linux-64.lock, and one sha256 over
every `static=` library .cargo/config.toml names, each resolved against its
table's rustc-link-search dirs: a links override bypasses the build script,
so no dep-info records those archives.

Checkout fact: where cargo built, which is the path a program was built at:
the canon root a stamped target names, else the root. build_dir finds that
target by canon_run's own rule (build_dir_for) and reads its stamp; the open
document translates the build's paths by the same call.

Launch (pass_launch): the files the test runner reads (LAUNCH_FILES), the
loader path the runner's own function works out for the cargo-target class
(LOADER_DIRS, through bashcall), the nextest version from cargo-nextest
itself, and the generated nextest config by content, since its path is new
every run.
"""

import hashlib
import json
import os
import shlex
import subprocess
import tomllib
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Generic, TypeVar

from . import bashcall, programs
from .bashcall import BashCall, BashCallError

T = TypeVar("T")

LOADER_DIRS = BashCall("scripts/lib_native_ld_path.sh", "native_ld_path_dirs")
LOADER_CLASS = "cargo-target"
LAUNCH_FILES = (".cargo/config.toml", ".cargo/run-with-occt.sh", LOADER_DIRS.lib)
CARGO_CONFIG = ".cargo/config.toml"
NATIVE_LOCK = "environment.linux-64.lock"
PROBE_TIMEOUT_SECS = 60

RUSTC_FACT = "rustc"
CXX_FACT = "cxx"
CC_FACT = "cc"
LD_FACT = "ld"
FLAGS_FACT = "flags"
NATIVE_LOCK_FACT = "native_lock"
STATIC_LIBS_FACT = "static_libs"
CHECKOUT_FACT = "checkout"
LOADER_PATH_FACT = "loader_path"
NEXTEST_FACT = "nextest"
NEXTEST_CONFIG_FACT = "nextest_config"

FLAG_NAMES = frozenset({"RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS", "CARGO_INCREMENTAL",
                        "RUSTC_BOOTSTRAP"})
FLAG_PREFIX = "CARGO_PROFILE_"
TARGET_FLAG_PREFIX = "CARGO_TARGET_"
TARGET_FLAG_SUFFIXES = ("_RUSTFLAGS", "_LINKER")


@dataclass(frozen=True)
class Stated(Generic[T]):
    value: T


@dataclass(frozen=True)
class Unstated:
    reason: str


@dataclass(frozen=True)
class BuildDir:
    """Where cargo builds a checkout, and the root the dir's stamp says it was built at (None when unstamped)."""

    path: Path
    built_at: str | None


class _Unstatable(Exception):
    """One part of a pass cannot be stated; its message names the command or file."""


def pass_facts(root: Path, environ: Mapping[str, str]) -> Stated[dict[str, str]] | Unstated:
    """The host's facts of how every program of a pass is built, or what cannot be stated."""
    root = Path(root)
    try:
        return Stated({
            RUSTC_FACT: _probe(["rustc", "-vV"], root, environ, first_line=False),
            CXX_FACT: _probe([*_tool(environ, "CXX", "c++"), "--version"], root, environ),
            CC_FACT: _probe([*_tool(environ, "CC", "cc"), "--version"], root, environ),
            LD_FACT: _probe(["ld", "--version"], root, environ),
            FLAGS_FACT: json.dumps(_flags(environ), sort_keys=True, separators=(",", ":")),
            NATIVE_LOCK_FACT: _sha256_file(root / NATIVE_LOCK, NATIVE_LOCK),
            STATIC_LIBS_FACT: _static_libs(root),
            CHECKOUT_FACT: _checkout(root, environ),
        })
    except _Unstatable as unstatable:
        return Unstated(str(unstatable))


def pass_launch(root: Path, environ: Mapping[str, str], config_file: Path) -> Stated[programs.Launch] | Unstated:
    """What decides how a pass's tests are started, or what cannot be stated."""
    root = Path(root)
    try:
        for name in LAUNCH_FILES:
            if not (root / name).is_file():
                raise _Unstatable(f"launch file {name} is missing")
        try:
            dirs = bashcall.run(LOADER_DIRS, (LOADER_CLASS,), root, environ).lines
        except (BashCallError, OSError) as error:
            raise _Unstatable(f"{LOADER_DIRS.lib} {LOADER_DIRS.function} {LOADER_CLASS}: {error}") from None
        return Stated(programs.Launch(files=LAUNCH_FILES, facts={
            LOADER_PATH_FACT: ":".join(dirs),
            NEXTEST_FACT: _probe(["cargo-nextest", "nextest", "--version"], root, environ),
            NEXTEST_CONFIG_FACT: _sha256_file(Path(config_file), str(config_file)),
        }))
    except _Unstatable as unstatable:
        return Unstated(str(unstatable))


def config_filters_of(config_file: Path) -> Stated[tuple[tuple[str, str], ...]] | Unstated:
    """The filter strings of the generated nextest config, or why it cannot be read."""
    try:
        decoded = tomllib.loads(Path(config_file).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        return Unstated(f"nextest config {config_file}: {error}")
    return Stated(programs.config_filters(decoded))


def build_dir(root: Path, environ: Mapping[str, str]) -> Stated[BuildDir] | Unstated:
    """Where cargo, started at `root`, builds the checkout there, or why its stamp cannot be read."""
    # Imported here, not at module level: --print-gates imports every module of
    # the package, and canon_run imports canon_cache, which the verify sandbox's
    # inventory (the --print-gates set) does not carry. The planner never calls this.
    from canon_run import Refusal, Tree, build_dir_for, read_stamp

    root = Path(root)
    try:
        status = root.stat()
        path = build_dir_for(Tree(root, root, status.st_dev, status.st_ino), str(root), environ)
        return Stated(BuildDir(path, read_stamp(path) or None))
    except (OSError, Refusal) as error:
        return Unstated(str(error))


def _tool(environ: Mapping[str, str], variable: str, default: str) -> list[str]:
    words = shlex.split(environ.get(variable) or "")
    return words or [default]


def _probe(argv: list[str], root: Path, environ: Mapping[str, str], *, first_line: bool = True) -> str:
    command = " ".join(argv)
    try:
        done = subprocess.run(argv, cwd=root, env=dict(environ), capture_output=True, text=True,
                              timeout=PROBE_TIMEOUT_SECS, check=False)
    except FileNotFoundError:
        raise _Unstatable(f"`{command}`: {argv[0]} not found on PATH") from None
    except (OSError, subprocess.TimeoutExpired, UnicodeDecodeError) as error:
        raise _Unstatable(f"`{command}`: {error}") from None
    if done.returncode != 0:
        raise _Unstatable(f"`{command}` exited {done.returncode}: {done.stderr.strip()[:200]}")
    text = done.stdout.strip("\n")
    if not text.strip():
        raise _Unstatable(f"`{command}` printed nothing")
    return text.splitlines()[0] if first_line else text


def _flags(environ: Mapping[str, str]) -> dict[str, str]:
    return {
        name: value for name, value in environ.items()
        if name in FLAG_NAMES or name.startswith(FLAG_PREFIX)
        or (name.startswith(TARGET_FLAG_PREFIX) and name.endswith(TARGET_FLAG_SUFFIXES))
    }


def _sha256_file(path: Path, name: str) -> str:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError as error:
        raise _Unstatable(f"{name}: {error}") from None


def _static_libs(root: Path) -> str:
    """One sha256 over (name, sha256) of every static library a `[target.<triple>.<links>]` table names."""
    try:
        config = tomllib.loads((root / CARGO_CONFIG).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise _Unstatable(f"{CARGO_CONFIG}: {error}") from None
    found: list[tuple[str, str]] = []
    targets = config.get("target")
    for triple, table in (targets.items() if isinstance(targets, dict) else ()):
        for links, override in (table.items() if isinstance(table, dict) else ()):
            if not isinstance(override, dict) or "rustc-link-lib" not in override:
                continue
            dirs = [_search_dir(entry) for entry in override.get("rustc-link-search") or ()]
            for entry in override["rustc-link-lib"]:
                kind, separator, name = str(entry).partition("=")
                if not separator or kind.split(":", 1)[0] != "static":
                    continue
                archive = f"lib{name}.a"
                path = next((Path(d) / archive for d in dirs if d and (Path(d) / archive).is_file()), None)
                if path is None:
                    raise _Unstatable(
                        f"{CARGO_CONFIG} [target.{triple}.{links}] static={name}: {archive} is in none of {dirs!r}"
                    )
                found.append((f"{triple}.{links}:{name}", _sha256_file(path, str(path))))
    return hashlib.sha256(json.dumps(sorted(found), separators=(",", ":")).encode("utf-8")).hexdigest()


def _search_dir(entry: object) -> str | None:
    """The dir a rustc-link-search entry names for native libraries: `native=`, `all=` or a bare path."""
    text = str(entry)
    kind, separator, path = text.partition("=")
    if not separator:
        return text
    return path if kind in ("native", "all") else None


def _checkout(root: Path, environ: Mapping[str, str]) -> str:
    found = build_dir(root, environ)
    if isinstance(found, Unstated):
        raise _Unstatable(found.reason)
    return found.value.built_at or str(root)
