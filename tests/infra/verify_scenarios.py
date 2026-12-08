"""
verify_scenarios.py — the scenario corpus the verify members share: the record
of one verify invocation planned in the shared clone of the tree under test
(Scenario), the env it plans under (shared_env, prepared), the changed paths
S22 B14 plans one at a time, the role and scope axes of the planner's grid,
and the PATH farms and stub programs the nextest, priority and executor cases
build.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the members import it via the sys.path idiom. It imports only
scope_record_harness, for the hermetic base env and the Clone a scenario
plans in. Introduced inside plan_parity_harness.py (S18 γ1, task 9098); it
moved here when the parity members retired at the cutover (S18 ζ, task 9112).

shared_env pins what a live host could otherwise change mid-run: no REIFY_*
or DF_* key, no nextest retry sleep, and both jobserver FIFO knobs at a path
that is never a FIFO. A scenario overrides any of these; an override of None
unsets the variable.
"""

import os
import shutil
import sys
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from scope_record_harness import Clone, base_env  # noqa: E402

JOBSERVER_FIFO_KNOBS = ("REIFY_JOBSERVER_TASK_FIFO", "REIFY_JOBSERVER_MERGE_FIFO")
SYSTEM_BIN_DIRS = (Path("/usr/bin"), Path("/bin"))
# nextest_env's probe body for a cargo with no nextest subcommand.
NEXTEST_ABSENT_PROBE = "    echo 'error: no such command: `nextest`' >&2\n    exit 101\n"
# The changed paths tests/infra/test_verify_scope.sh plans one at a time with
# `plan_for staged` (S22 B14); stage_written writes each as plan_for does.
CHANGED_PATH_FIXTURES = (
    "Cargo.lock",
    "crates/reify-doc/src/lib.rs",
    "crates/reify-eval/src/cache.rs",
    "dark-factory-orchestrator.yaml",
    "docs/gui-event-channels.md",
    "docs/gui-event-channels/solver-progress.md",
    "docs/note.md",
    "docs/prds/v0_6/foo.md",
    "examples/foo.ri",
    "examples/foo/bar.ri",
    "examples/auto/probe.ri",
    "gui/src/editor/foo.ts",
    "gui/src-tauri/src/main.rs",
    "scripts/prd-capability-check.py",
    "some_unrecognised_file",
    "tests/prd-gate/corpus-probe-set.json",
    "tests/prd-gate/fixtures/geometry_let_selector_consumer.ri",
    "tests/prd-gate/fixtures/new_prd_fixture.ri",
    "tests/prd-gate/fixtures/Probe.RI",
)
GRID_ROLES = (None, "merge", "offline", "background")
# The first line of every text plan starts so.
PLAN_HEADER = "# verify.sh plan — "
GRID_SCOPES = ("all", "staged", "branch")
GRID_CRATE_CHANGE = "crates/reify-doc/src/lib.rs"


@dataclass(frozen=True)
class Scenario:
    """One verify invocation in the shared clone.

    env: overrides of the shared env; a None value unsets that variable.
    cwd: the directory it runs from, relative to the clone root.
    """

    label: str
    argv: tuple[str, ...]
    env: Mapping[str, str | None] = field(default_factory=dict)
    cwd: str | None = None


def shared_env(clone: Clone, overrides: Mapping[str, str | None] | None = None) -> dict:
    """The env a scenario in `clone` runs under, `overrides` applied."""
    unpinned = clone.root.parent / "no-jobserver-fifo"
    env = base_env(
        REIFY_NEXTEST_PROBE_RETRY_SLEEP="0",
        **{knob: str(unpinned / knob.lower()) for knob in JOBSERVER_FIFO_KNOBS},
    )
    for name, value in dict(overrides or {}).items():
        if value is None:
            env.pop(name, None)
        else:
            env[name] = value
    return env


def prepared(clone: Clone, scenario: Scenario) -> tuple[dict, Path]:
    """(env, cwd) `scenario` runs under in `clone`."""
    cwd = clone.root / scenario.cwd if scenario.cwd else clone.root
    return shared_env(clone, scenario.env), cwd


def stage_written(clone: Clone, path: str):
    """plan_for's fixture: `path` holds exactly 'x\\n', staged."""
    target = clone.root / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text("x\n", encoding="utf-8")
    clone.git("add", "--", path)


def toolchain_env() -> dict:
    """RUSTUP_HOME and CARGO_HOME as the real HOME resolves them, so a scratch HOME keeps cargo working."""
    env = base_env()
    home = env["HOME"]
    return {
        "RUSTUP_HOME": env.get("RUSTUP_HOME", f"{home}/.rustup"),
        "CARGO_HOME": env.get("CARGO_HOME", f"{home}/.cargo"),
    }


def write_stub(path: Path, body: str):
    path.write_text(f"#!/bin/sh\n{body}", encoding="utf-8")
    path.chmod(0o755)


def path_farm(scratch: Path, *without: str, source_dirs=SYSTEM_BIN_DIRS) -> str:
    """A PATH directory under `scratch` linking every executable in `source_dirs` except `without`.

    An earlier directory's executable shadows a later one's, as on a PATH.
    """
    farm = scratch / "-".join(("farm-without", *without))
    farm.mkdir()
    for directory in map(Path, source_dirs):
        if not directory.is_dir():
            continue
        for entry in sorted(os.scandir(directory), key=lambda e: e.name):
            link = farm / entry.name
            if entry.name in without or os.path.lexists(link):
                continue
            if entry.is_file() and os.access(entry.path, os.X_OK):
                link.symlink_to(entry.path)
    for tool in without:
        if shutil.which(tool, path=str(farm)) is not None:
            raise AssertionError(f"premise: {tool} is off the farm")
    return str(farm)


def nextest_env(scratch: Path, name: str, nextest_probe: str, cargo_nextest=False) -> dict:
    """A scratch HOME without ~/.cargo/env, and PATH = a stub cargo whose `nextest --version` runs
    `nextest_probe` (every other cargo call execs the real one), then /usr/bin and /bin."""
    stubs = scratch / name
    stubs.mkdir()
    real_cargo = shutil.which("cargo", path=base_env()["PATH"])
    write_stub(
        stubs / "cargo",
        'if [ "$1" = nextest ] && [ "$2" = --version ]; then\n'
        f"{nextest_probe}"
        "fi\n"
        f'exec "{real_cargo}" "$@"\n',
    )
    if cargo_nextest:
        write_stub(stubs / "cargo-nextest", "exit 0\n")
    path = os.pathsep.join((str(stubs), *map(str, SYSTEM_BIN_DIRS)))
    if (shutil.which("cargo-nextest", path=path) is not None) != cargo_nextest:
        raise AssertionError("premise: cargo-nextest is on PATH iff the scenario stubs it")
    home = scratch / f"{name}-home"
    home.mkdir()
    return {"HOME": str(home), "PATH": path, **toolchain_env()}
