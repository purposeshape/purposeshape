"""detectrecord — the detect run's verdict, which --confirm-failed reads when no leg recorded an id (task 12226).

A recording test run (a role whose policy records confirm manifests, running
the test family) opens a Recorder before it plans, and opening removes the
previous record, so a run that leaves none is never read as an older one.
The Recorder notes each step that exits non-zero, and the run's cleanup
writes the record whole on every way out: JSON {tree_oid, exit_code,
failed_steps}, each failed step {index, phase, gate_path, status}. A write
that fails, or a tree git cannot name, writes nothing and raises nothing, so
a run is never failed by its record; a SIGKILLed run writes nothing either,
which the confirm reads as no record at all. Writer and reader both live
here, so the format has one home. Importing this module has no side effect.
"""

import contextlib
import json
import os
import tempfile
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path

from reify_verify import gitcall, knobs
from reify_verify.plan import Step


@dataclass(frozen=True)
class FailedStep:
    """A step of the detect run that exited non-zero: its plan index, phase, gate path and status."""

    index: int
    phase: str
    gate_path: str | None
    status: int


@dataclass(frozen=True)
class DetectRecord:
    """The detect run's verdict: the tree it ran on, its exit status and the steps that failed."""

    tree_oid: str
    exit_code: int
    failed_steps: tuple[FailedStep, ...] = ()

    def to_data(self) -> dict:
        return {
            "tree_oid": self.tree_oid,
            "exit_code": self.exit_code,
            "failed_steps": [
                {"index": step.index, "phase": step.phase, "gate_path": step.gate_path, "status": step.status}
                for step in self.failed_steps
            ],
        }

    @classmethod
    def from_data(cls, data: object) -> "DetectRecord":
        """The record `data` holds; ValueError naming the field and its offending value when malformed."""
        if not isinstance(data, dict):
            raise ValueError(f"the record is {data!r}, not a JSON object")
        steps = _field(data, "failed_steps", list)
        return cls(
            tree_oid=_field(data, "tree_oid", str),
            exit_code=_field(data, "exit_code", int),
            failed_steps=tuple(_failed_step(item) for item in steps),
        )


@dataclass(frozen=True)
class Unreadable:
    """Why there is no detect record to read: absent, not JSON, or malformed."""

    reason: str


def _typed(value: object, kind: type) -> bool:
    return isinstance(value, kind) and not (kind is int and isinstance(value, bool))


def _field(data: dict, name: str, kind: type):
    value = data.get(name)
    if not _typed(value, kind):
        raise ValueError(f"field {name!r} is {value!r}, not a {kind.__name__}")
    return value


def _failed_step(item: object) -> FailedStep:
    if not isinstance(item, dict):
        raise ValueError(f"field 'failed_steps' holds {item!r}, not a JSON object")
    gate_path = item.get("gate_path")
    if gate_path is not None and not isinstance(gate_path, str):
        raise ValueError(f"field 'gate_path' is {gate_path!r}, not a str or null")
    return FailedStep(
        index=_field(item, "index", int),
        phase=_field(item, "phase", str),
        gate_path=gate_path,
        status=_field(item, "status", int),
    )


def record_path(env: Mapping[str, str], repo_root: Path) -> Path:
    """Where the record is kept: REIFY_VERIFY_CONFIRM_DETECT_RECORD under `env`, relative to `repo_root`."""
    return repo_root / str(knobs.resolve(knobs.CONFIRM_DETECT_RECORD, env).value)


class Recorder:
    """A recording test run's detect record, noted step by step and written at its cleanup."""

    def __init__(self, path: Path, repo_root: Path, env: Mapping[str, str]):
        self._path = path
        self._repo_root = repo_root
        self._env = env
        self._failed: list[FailedStep] = []

    def step_ended(self, index: int, step: Step, status: int) -> None:
        if status != 0:
            self._failed.append(FailedStep(index, step.phase.value, step.gate_path, status))

    def record(self, exit_code: int) -> None:
        """Write the record carrying `exit_code`; writes nothing when the tree or the file cannot be had."""
        tree = gitcall.run(self._repo_root, self._env, "rev-parse", "HEAD:")
        if tree.returncode != 0 or not tree.stdout.strip():
            return
        record = DetectRecord(tree.stdout.strip(), exit_code, tuple(self._failed))
        with contextlib.suppress(OSError):
            _write(record, self._path)


class NoRecorder:
    """The detect record of a run that keeps none: every note is dropped."""

    def step_ended(self, index: int, step: Step, status: int) -> None:
        pass

    def record(self, exit_code: int) -> None:
        pass


def open_recorder(env: Mapping[str, str], repo_root: Path) -> Recorder:
    """A Recorder for this run, the previous record already removed."""
    path = record_path(env, repo_root)
    with contextlib.suppress(FileNotFoundError):
        path.unlink()
    return Recorder(path, repo_root, env)


def _write(record: DetectRecord, path: Path) -> None:
    """Write the record at `path` whole, creating its directory: a reader sees no file or the whole new one."""
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(json.dumps(record.to_data(), indent=1) + "\n")
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise


def read(path: Path) -> DetectRecord | Unreadable:
    """The record at `path`; Unreadable, with its reason, when it is absent, not JSON, or malformed."""
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return Unreadable("absent")
    except (OSError, UnicodeDecodeError) as err:
        return Unreadable(f"unreadable ({err})")
    try:
        data = json.loads(text)
    except ValueError as err:
        return Unreadable(f"not JSON ({err})")
    try:
        return DetectRecord.from_data(data)
    except ValueError as err:
        return Unreadable(f"malformed ({err})")


def describe(failed_steps: Iterable[FailedStep]) -> str:
    """The failed steps as a refusal names them, e.g. `step 5 (gui_node, scripts/gui-vitest-run.sh) exited 1`;
    several are joined by `; `."""
    return "; ".join(
        f"step {step.index} ({step.phase}{'' if step.gate_path is None else f', {step.gate_path}'}) "
        f"exited {step.status}"
        for step in failed_steps
    )
