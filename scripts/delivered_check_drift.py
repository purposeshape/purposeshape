#!/usr/bin/env python3
"""
delivered_check_drift.py — report drift between PRD capability-manifest
sidecars and task metadata.delivered_checks.

The dispatch gate executes each producer task's metadata.delivered_checks.
The tracked docs/prds/**/*.capability-manifest.yaml sidecar is the authoring
record commit_planning copies from once. This tool pairs every sidecar block's
mechanical capabilities (delivered_check.kind != 'manual') with the bound
task's metadata entries by (task id, capability name), and lists tasks whose
prd_path names a sidecar that binds them nowhere.

Findings on a done task are SETTLED; cancelled tasks are skipped; E3
standard-retired leaves and coarse-arm producers are listed as exemptions.

Exit codes: 0 no LIVE finding; 1 at least one LIVE finding; 2 could not run.

Read-only: it writes nothing, and reads tasks only through --tasks-file or
fused-memory MCP, never the task database.

    python3 scripts/delivered_check_drift.py [--json] [--tasks-file SNAPSHOT]
"""

from __future__ import annotations

import argparse
import dataclasses
import enum
import json
import os
import re
import subprocess
import sys
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path

_SCRIPTS_DIR = Path(__file__).resolve().parent
if str(_SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(_SCRIPTS_DIR))

import escalation_mcp  # noqa: E402  (the sibling MCP client, stdlib-only)


# ── vocabulary ───────────────────────────────────────────────────────────────

class DriftKind(enum.Enum):
    SIDECAR_ONLY = "sidecar-only"
    METADATA_ONLY = "metadata-only"
    DESCRIPTOR_MISMATCH = "descriptor-mismatch"
    DUPLICATE_METADATA_ENTRY = "duplicate-metadata-entry"
    MISSING_TASK = "missing-task"
    UNBOUND_TASK = "unbound-task"
    UNREADABLE_SIDECAR = "unreadable-sidecar"


class Disposition(enum.Enum):
    """A finding's weight: LIVE drives the exit code, SETTLED (done task) does not."""
    LIVE = "live"
    SETTLED = "settled"


@dataclasses.dataclass(frozen=True)
class Exempt:
    """Listed as an exemption, with its reason, instead of as findings."""
    reason: str


@dataclasses.dataclass(frozen=True)
class Skip:
    """Not reported at all (a cancelled task)."""


# How a task's drift is reported; every value of this union is a valid outcome.
Outcome = Disposition | Exempt | Skip


# The one place each kind's remedy is stated; the report reads it from here.
REMEDY = {
    DriftKind.SIDECAR_ONLY:
        "the gate never runs it: mirror the task's complete delivered_checks list with update_task",
    DriftKind.METADATA_ONLY:
        "add the capability to the sidecar block that owns it, or drop the entry from metadata "
        "with update_task",
    DriftKind.DESCRIPTOR_MISMATCH:
        "make the copies agree; the gate runs the metadata copy (update_task), the sidecar is the record",
    DriftKind.DUPLICATE_METADATA_ENTRY:
        "keep one entry of this name in the task's delivered_checks with update_task; the gate may "
        "run every copy",
    DriftKind.MISSING_TASK:
        "the block's task_id names no task: correct the block's task_id",
    DriftKind.UNBOUND_TASK:
        "no block binds this task: stamp its id into the sidecar block, or clear its prd_path/prd_task_label",
    DriftKind.UNREADABLE_SIDECAR:
        "fix the sidecar so it parses as a mapping with a 'tasks' list of block mappings "
        "(the detail names each malformed part)",
}

STANDARD_RETIRED_REASON = "E3 standard-retired rollback target (PRD sec.11)"
COARSE_REASON = ("E3 coarse-arm producer (composite prd_task_label / x_e3_arm coarse)"
                 " — no coarse sidecar by design")

SIDECAR_SUFFIX = ".capability-manifest.yaml"
SIDECAR_DIR = "docs/prds/"

EXIT_CLEAN, EXIT_DRIFT, EXIT_UNRUNNABLE = 0, 1, 2


class DiscoveryError(RuntimeError):
    """The tracked sidecars could not be listed."""


class SnapshotError(ValueError):
    """A --tasks-file snapshot could not be read as task records."""


class TaskSourceError(RuntimeError):
    """The live task source failed."""

    def __init__(self, tool: str, detail: str):
        super().__init__(f"{tool}: {detail}")
        self.tool = tool


# ── records ──────────────────────────────────────────────────────────────────

@dataclasses.dataclass(frozen=True)
class TaskRecord:
    task_id: str
    status: str
    metadata: Mapping


@dataclasses.dataclass(frozen=True)
class Sidecar:
    """A swept sidecar: a schema-valid `doc`, or the `error` saying why it is
    not one. Construction refuses a doc that `schema_problems` objects to, so
    no consumer meets a malformed block it would have to skip."""
    relpath: str
    doc: Mapping | None
    error: str | None

    def __post_init__(self):
        if (self.doc is None) == (self.error is None):
            raise ValueError(f"{self.relpath}: a Sidecar carries exactly one of doc and error")
        if self.doc is not None:
            problems = schema_problems(self.doc)
            if problems:
                raise ValueError(f"{self.relpath}: {_summarised(problems)}")


@dataclasses.dataclass(frozen=True)
class Finding:
    kind: DriftKind
    disposition: Disposition
    sidecar: str | None  # None: a task-level finding on a task several blocks bind
    task_id: str | None
    label: str | None
    capability: str | None
    differing_fields: tuple[str, ...] = ()
    detail: str = ""


@dataclasses.dataclass(frozen=True)
class Exemption:
    sidecar: str
    task_id: str
    label: str | None
    reason: str


@dataclasses.dataclass(frozen=True)
class Coverage:
    sidecars_swept: int
    bound_blocks: int
    unstamped_blocks: int
    external_blocks: int
    tasks_compared: int
    pairs_compared: int
    reverse_population: int
    reverse_unresolvable: int  # stamper-population tasks whose prd_path escapes the project root
    skipped_cancelled: int


@dataclasses.dataclass(frozen=True)
class AuditReport:
    findings: list[Finding]
    exemptions: list[Exemption]
    coverage: Coverage


@dataclasses.dataclass(frozen=True)
class Binding:
    """One sidecar block bound to a task id, with its mechanical capabilities."""
    sidecar: str
    label: str | None
    task_id: str
    capabilities: tuple[tuple[str, Mapping], ...]


# ── disposition ──────────────────────────────────────────────────────────────

def is_coarse_producer(metadata: Mapping) -> bool:
    label = metadata.get("prd_task_label")
    composite = isinstance(label, str) and ("=" in label or "+" in label)
    return metadata.get("x_e3_arm") == "coarse" or composite


def disposition_of(record: TaskRecord, *, unbound: bool = False) -> Outcome:
    """The single disposition rule for every finding. `unbound` admits the
    reverse-only coarse exemption: a coarse task a block binds stays compared."""
    metadata = record.metadata
    if record.status == "cancelled":
        return Skip()
    if unbound and is_coarse_producer(metadata):
        return Exempt(COARSE_REASON)
    if record.status == "deferred" and metadata.get("x_e3_arm") == "standard-retired":
        return Exempt(STANDARD_RETIRED_REASON)
    if record.status == "done":
        return Disposition.SETTLED
    return Disposition.LIVE


# ── descriptors ──────────────────────────────────────────────────────────────

_UNCOMPARED_KEYS = frozenset({"name", "reason"})


def is_mechanical(check: object) -> bool:
    """'manual' is the one kind commit_planning never copies into metadata."""
    return isinstance(check, Mapping) and check.get("kind") != "manual"


def normalized(entry: Mapping) -> dict:
    """The comparable part of a descriptor: name/reason dropped, and absent,
    None and [] all read as one empty value (omitted)."""
    return {
        key: value for key, value in entry.items()
        if key not in _UNCOMPARED_KEYS and value is not None and value != []
    }


def differing_fields(left: Mapping, right: Mapping) -> tuple[str, ...]:
    a, b = normalized(left), normalized(right)
    return tuple(sorted(key for key in a.keys() | b.keys() if a.get(key) != b.get(key)))


# ── sidecar schema and blocks ────────────────────────────────────────────────

def _nonempty_str(value: object) -> bool:
    return isinstance(value, str) and bool(value)


def _task_id_of(block: Mapping) -> str | None:
    task_id = block.get("task_id")
    if isinstance(task_id, bool):
        return None
    if isinstance(task_id, int):
        return str(task_id)
    if isinstance(task_id, str) and task_id.strip():
        return task_id.strip()
    return None


def _capability_problems(where: str, capabilities: object) -> list[str]:
    if capabilities is None:
        return []
    if not isinstance(capabilities, list):
        return [f"{where}.capabilities is not a list"]
    problems = []
    for index, capability in enumerate(capabilities):
        at = f"{where}.capabilities[{index}]"
        if not isinstance(capability, Mapping):
            problems.append(f"{at} is not a mapping")
            continue
        check = capability.get("delivered_check")
        if check is not None and not isinstance(check, Mapping):
            problems.append(f"{at}.delivered_check is not a mapping")
        elif is_mechanical(check) and not _nonempty_str(capability.get("name")):
            problems.append(f"{at} has a mechanical delivered_check but no name")
    return problems


def schema_problems(doc: object) -> list[str]:
    """Every part of a parsed sidecar the comparison could not read, each as
    one line. A block or capability of the wrong shape would otherwise drop
    out of the comparison unseen, and with it any sidecar-only drift."""
    if not isinstance(doc, Mapping) or not isinstance(doc.get("tasks"), list):
        return ["not a mapping with a 'tasks' list"]
    problems = []
    for index, block in enumerate(doc["tasks"]):
        where = f"tasks[{index}]"
        if not isinstance(block, Mapping):
            problems.append(f"{where} is not a mapping")
            continue
        if isinstance(block.get("label"), str):
            where += f" (label {block['label']})"
        task_id = block.get("task_id")
        if task_id is not None and _task_id_of(block) is None:
            problems.append(f"{where}.task_id {task_id!r} is not an integer or a non-empty string")
        problems += _capability_problems(where, block.get("capabilities"))
    return problems


_SUMMARY_LIMIT = 5


def _summarised(problems: Sequence[str]) -> str:
    shown = "; ".join(problems[:_SUMMARY_LIMIT])
    hidden = len(problems) - _SUMMARY_LIMIT
    return f"{shown}; and {hidden} more" if hidden > 0 else shown


def sidecar_from_doc(relpath: str, doc: object) -> Sidecar:
    """A parsed document as a Sidecar: errored, naming each problem, when the
    schema does not hold."""
    problems = schema_problems(doc)
    if problems:
        return Sidecar(relpath, None, _summarised(problems))
    return Sidecar(relpath, doc, None)


def _blocks(sidecar: Sidecar) -> list[Mapping]:
    return sidecar.doc["tasks"] if sidecar.doc is not None else []


def mechanical_capabilities(block: Mapping) -> tuple[tuple[str, Mapping], ...]:
    return tuple((capability["name"], capability["delivered_check"])
                 for capability in block.get("capabilities") or ()
                 if is_mechanical(capability.get("delivered_check")))


@dataclasses.dataclass(frozen=True)
class BindingIndex:
    """Every bound block grouped by task id (each group sorted by sidecar and
    label), with the block counts the coverage reports."""
    by_task: Mapping[str, tuple[Binding, ...]]
    bound_blocks: int
    unstamped_blocks: int
    external_blocks: int


def collect_bindings(sidecars: Sequence[Sidecar]) -> BindingIndex:
    """Every block bound to a task id, grouped by id across all sidecars."""
    by_task: dict[str, list[Binding]] = {}
    unstamped = external = 0
    for sidecar in sidecars:
        for block in _blocks(sidecar):
            capabilities = mechanical_capabilities(block)
            task_id = _task_id_of(block)
            if block.get("external_task_id") is not None:
                external += 1
            elif task_id is None:
                unstamped += bool(capabilities)
            else:
                label = block.get("label")
                by_task.setdefault(task_id, []).append(Binding(
                    sidecar.relpath, label if isinstance(label, str) else None,
                    task_id, capabilities))
    grouped = {task_id: tuple(sorted(bindings, key=lambda b: (b.sidecar, b.label or "")))
               for task_id, bindings in by_task.items()}
    return BindingIndex(grouped, sum(map(len, grouped.values())), unstamped, external)


# ── the forward comparison ───────────────────────────────────────────────────

def metadata_entries(metadata: Mapping) -> dict[str, list[Mapping]]:
    """metadata.delivered_checks grouped by 'name', in list order; unnamed
    entries ignored."""
    entries: dict[str, list[Mapping]] = {}
    checks = metadata.get("delivered_checks")
    for entry in checks if isinstance(checks, list) else ():
        if isinstance(entry, Mapping) and isinstance(entry.get("name"), str):
            entries.setdefault(entry["name"], []).append(entry)
    return entries


def _finding(kind, disposition, binding, capability=None, fields=(), detail=""):
    return Finding(kind, disposition, binding.sidecar, binding.task_id, binding.label,
                   capability, tuple(fields), detail)


def _task_finding(kind: DriftKind, disposition: Disposition, bindings: Sequence[Binding],
                  capability: str, detail: str) -> Finding:
    """A finding about the task's metadata rather than one block: located at
    the block when only one binds the task, else at the task alone, with
    every binding block named in the detail."""
    if len(bindings) == 1:
        return _finding(kind, disposition, bindings[0], capability, detail=detail)
    owners = ", ".join(f"{b.sidecar} {b.label or '-'}" for b in bindings)
    return Finding(kind, disposition, None, bindings[0].task_id, None, capability, (),
                   f"{detail}; blocks binding this task: {owners}")


def _describe_mismatch(fields, sidecar_check, metadata_check) -> str:
    a, b = normalized(sidecar_check), normalized(metadata_check)
    return "; ".join(f"{key}: sidecar {a.get(key)!r} vs metadata {b.get(key)!r}" for key in fields)


def _describe_duplicates(entries: Sequence[Mapping]) -> str:
    fields = sorted({key for entry in entries[1:] for key in differing_fields(entries[0], entry)})
    how = f"differing in: {', '.join(fields)}" if fields else "identical"
    return f"{len(entries)} entries of this name in metadata.delivered_checks ({how})"


def _mismatches(name: str, disposition: Disposition, expected: Sequence[tuple[Binding, Mapping]],
                entries: Sequence[Mapping]) -> list[Finding]:
    findings = []
    for binding, check in expected:
        for index, entry in enumerate(entries, start=1):
            fields = differing_fields(check, entry)
            if fields:
                detail = _describe_mismatch(fields, check, entry)
                if len(entries) > 1:
                    detail = f"metadata entry {index} of {len(entries)}: {detail}"
                findings.append(_finding(DriftKind.DESCRIPTOR_MISMATCH, disposition, binding,
                                         name, fields, detail))
    return findings


def compare_task(bindings: Sequence[Binding], record: TaskRecord,
                 disposition: Disposition) -> tuple[list[Finding], int]:
    """Pair the union of the bindings' mechanical capabilities with the task's
    metadata entries by name: the findings, and how many names were paired."""
    expected: dict[str, list[tuple[Binding, Mapping]]] = {}
    for binding in bindings:
        for name, check in binding.capabilities:
            expected.setdefault(name, []).append((binding, check))
    actual = metadata_entries(record.metadata)
    names = sorted(expected.keys() | actual.keys())
    findings = []
    for name in names:
        entries = actual.get(name, [])
        if len(entries) > 1:
            findings.append(_task_finding(DriftKind.DUPLICATE_METADATA_ENTRY, disposition,
                                          bindings, name, _describe_duplicates(entries)))
        if not entries:
            findings += [_finding(DriftKind.SIDECAR_ONLY, disposition, binding, name,
                                  detail="declared in the sidecar; absent from metadata.delivered_checks")
                         for binding, _ in expected[name]]
        elif name not in expected:
            findings.append(_task_finding(DriftKind.METADATA_ONLY, disposition, bindings, name,
                                          "in metadata.delivered_checks; no mechanical capability "
                                          "of that name in any block binding this task"))
        else:
            findings += _mismatches(name, disposition, expected[name], entries)
    return findings, len(names)


@dataclasses.dataclass(frozen=True)
class ForwardResult:
    findings: list[Finding]
    exemptions: list[Exemption]
    skipped: frozenset[str]
    tasks_compared: int
    pairs_compared: int


def forward_pass(by_task: Mapping[str, Sequence[Binding]],
                 tasks: Mapping[str, TaskRecord]) -> ForwardResult:
    findings: list[Finding] = []
    exemptions: list[Exemption] = []
    skipped: set[str] = set()
    tasks_compared = pairs_compared = 0
    for task_id, bindings in by_task.items():
        record = tasks.get(task_id)
        if record is None:
            # A bound id with nothing mechanical to run loses nothing by being absent.
            findings += [_finding(DriftKind.MISSING_TASK, Disposition.LIVE, binding,
                                  detail=f"block binds task_id {task_id}; no such task was found")
                         for binding in bindings if binding.capabilities]
            continue
        match disposition_of(record):
            case Skip():
                skipped.add(task_id)
            case Exempt(reason):
                exemptions += [Exemption(b.sidecar, task_id, b.label, reason) for b in bindings]
            case Disposition() as disposition:
                task_findings, pairs = compare_task(bindings, record, disposition)
                findings += task_findings
                tasks_compared += 1
                pairs_compared += pairs
    return ForwardResult(findings, exemptions, frozenset(skipped), tasks_compared, pairs_compared)


# ── the reverse comparison ───────────────────────────────────────────────────

def derived_sidecar(prd_path: object, root: Path) -> str | None:
    """The stamper's rule: the PRD path minus '.md' plus the sidecar suffix,
    resolved under the stamper's root (the task store's project root) and
    returned root-relative in POSIX form; None for a non-path or an escape."""
    if not isinstance(prd_path, str) or not prd_path or "\0" in prd_path:
        return None
    base = Path(root).resolve()
    candidate = (base / (re.sub(r"\.md$", "", prd_path) + SIDECAR_SUFFIX)).resolve()
    try:
        return candidate.relative_to(base).as_posix()
    except ValueError:
        return None


def _in_stamper_population(record: TaskRecord) -> bool:
    """The stamper's admission rule: prd_path, prd_task_label and a non-empty
    delivered_checks list."""
    metadata = record.metadata
    checks = metadata.get("delivered_checks")
    return (_nonempty_str(metadata.get("prd_path"))
            and _nonempty_str(metadata.get("prd_task_label"))
            and isinstance(checks, list) and bool(checks))


def _label_owner(sidecar: Sidecar, label: str) -> str:
    for block in _blocks(sidecar):
        if block.get("label") == label:
            owner = _task_id_of(block) or block.get("external_task_id")
            return (f"label {label!r} is declared by a block bound to {owner}" if owner
                    else f"label {label!r} is declared by a block with no task_id")
    return f"no block of this sidecar declares label {label!r}"


@dataclasses.dataclass(frozen=True)
class ReverseResult:
    findings: list[Finding]
    exemptions: list[Exemption]
    skipped: frozenset[str]
    population: int
    unresolvable: int


def reverse_pass(sidecars: Sequence[Sidecar], by_task: Mapping[str, Sequence[Binding]],
                 tasks: Mapping[str, TaskRecord], project_root: Path) -> ReverseResult:
    """Tasks that name a swept sidecar (prd_path) which binds them nowhere."""
    readable = {s.relpath: s for s in sidecars if s.error is None}
    bound = {(b.sidecar, task_id) for task_id, bs in by_task.items() for b in bs}
    findings: list[Finding] = []
    exemptions: list[Exemption] = []
    skipped: set[str] = set()
    population = unresolvable = 0
    for record in tasks.values():
        if not _in_stamper_population(record):
            continue
        relpath = derived_sidecar(record.metadata["prd_path"], project_root)
        if relpath is None:
            unresolvable += 1
            continue
        if relpath not in readable:
            continue
        population += 1
        if (relpath, record.task_id) in bound:
            continue
        label = record.metadata["prd_task_label"]
        match disposition_of(record, unbound=True):
            case Skip():
                skipped.add(record.task_id)
            case Exempt(reason):
                exemptions.append(Exemption(relpath, record.task_id, label, reason))
            case Disposition() as disposition:
                findings.append(Finding(DriftKind.UNBOUND_TASK, disposition, relpath,
                                        record.task_id, label, None, (),
                                        _label_owner(readable[relpath], label)))
    return ReverseResult(findings, exemptions, frozenset(skipped), population, unresolvable)


# ── the audit ────────────────────────────────────────────────────────────────

def _task_order(task_id: str | None) -> tuple:
    task_id = task_id or ""
    return (0, int(task_id), "") if task_id.isdigit() else (1, 0, task_id)


def _finding_order(finding: Finding) -> tuple:
    return (finding.sidecar or "", _task_order(finding.task_id), finding.capability or "",
            finding.kind.value)


def _exemption_order(exemption: Exemption) -> tuple:
    return (exemption.sidecar, _task_order(exemption.task_id), exemption.label or "")


def unreadable_findings(sidecars: Sequence[Sidecar]) -> list[Finding]:
    return [Finding(DriftKind.UNREADABLE_SIDECAR, Disposition.LIVE, s.relpath, None, None,
                    None, (), s.error) for s in sidecars if s.error is not None]


def audit(sidecars: Sequence[Sidecar], tasks: Mapping[str, TaskRecord],
          project_root: Path) -> AuditReport:
    """Compare every swept sidecar against the task records. Reads no sidecar
    and no task; each task's prd_path is resolved under `project_root` as the
    stamper resolves it, which follows any symlinks on the filesystem there."""
    index = collect_bindings(sidecars)
    forward = forward_pass(index.by_task, tasks)
    reverse = reverse_pass(sidecars, index.by_task, tasks, project_root)
    coverage = Coverage(
        sidecars_swept=len(sidecars),
        bound_blocks=index.bound_blocks,
        unstamped_blocks=index.unstamped_blocks,
        external_blocks=index.external_blocks,
        tasks_compared=forward.tasks_compared,
        pairs_compared=forward.pairs_compared,
        reverse_population=reverse.population,
        reverse_unresolvable=reverse.unresolvable,
        skipped_cancelled=len(forward.skipped | reverse.skipped),
    )
    findings = forward.findings + unreadable_findings(sidecars) + reverse.findings
    exemptions = forward.exemptions + reverse.exemptions
    return AuditReport(sorted(findings, key=_finding_order),
                       sorted(exemptions, key=_exemption_order), coverage)


# ── sidecar discovery ────────────────────────────────────────────────────────

_SCRUBBED_GIT_ENV = ("GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE", "GIT_COMMON_DIR")


def _git_env() -> dict[str, str]:
    """The caller's environment minus the variables a git hook exports, which
    would point a child git at the hook's repository instead of `root`'s."""
    return {k: v for k, v in os.environ.items() if k not in _SCRUBBED_GIT_ENV}


def _git(root: Path, *args: str) -> str:
    try:
        result = subprocess.run(["git", "--literal-pathspecs", "-C", str(root), *args],
                                capture_output=True, env=_git_env(), check=False)
    except OSError as exc:
        raise DiscoveryError(f"git could not run: {exc}") from exc
    if result.returncode != 0:
        stderr = result.stderr.decode("utf-8", "replace").strip()
        raise DiscoveryError(f"git {args[0]} failed in {root} (exit {result.returncode}): {stderr}")
    return result.stdout.decode("utf-8", "surrogateescape")


def tracked_sidecar_paths(root: Path) -> list[str]:
    listed = _git(root, "ls-files", "-z", "--", SIDECAR_DIR).split("\0")
    return sorted(path for path in listed if path.endswith(SIDECAR_SUFFIX))


def _one_line(exc: BaseException) -> str:
    return f"{type(exc).__name__}: {' '.join(str(exc).split())}"


def parse_sidecar(root: Path, relpath: str, yaml) -> Sidecar:
    """Safe-load one sidecar, through libyaml's CSafeLoader when PyYAML was
    built with it (ten times faster over the tree) and SafeLoader when not."""
    loader = getattr(yaml, "CSafeLoader", yaml.SafeLoader)
    try:
        doc = yaml.load((Path(root) / relpath).read_text(encoding="utf-8"), Loader=loader)
    except (OSError, UnicodeDecodeError, yaml.YAMLError) as exc:
        return Sidecar(relpath, None, _one_line(exc))
    return sidecar_from_doc(relpath, doc)


def load_sidecars(root: Path) -> list[Sidecar]:
    """Every tracked sidecar under docs/prds/, sorted by relpath; one that
    cannot be read or parsed carries `error` instead of a doc."""
    relpaths = tracked_sidecar_paths(root)
    try:
        import yaml
    except ImportError as exc:
        raise DiscoveryError(f"PyYAML is not importable: {exc}") from exc
    return [parse_sidecar(root, relpath, yaml) for relpath in relpaths]


# ── task records ─────────────────────────────────────────────────────────────

def record_from_row(row: object) -> TaskRecord:
    """A task row ({id or task_id, status, metadata}) as a TaskRecord."""
    if not isinstance(row, Mapping):
        raise ValueError(f"task row is not an object: {row!r:.80}")
    task_id = row.get("id", row.get("task_id"))
    if isinstance(task_id, bool) or not isinstance(task_id, (int, str)) or task_id == "":
        raise ValueError(f"task row has no usable id: {row!r:.80}")
    status, metadata = row.get("status"), row.get("metadata")
    if not isinstance(status, str):
        raise ValueError(f"task {task_id} has no status string")
    if metadata is None:
        metadata = {}
    if not isinstance(metadata, Mapping):
        raise ValueError(f"task {task_id} metadata is not an object")
    return TaskRecord(str(task_id), status, metadata)


def load_snapshot(path: Path) -> dict[str, TaskRecord]:
    """A --tasks-file snapshot {"tasks": [row, ...]} keyed by str(id)."""
    try:
        payload = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, ValueError) as exc:
        raise SnapshotError(f"cannot read task snapshot {path}: {_one_line(exc)}") from exc
    rows = payload.get("tasks") if isinstance(payload, Mapping) else None
    if not isinstance(rows, list):
        raise SnapshotError(f"task snapshot {path} has no 'tasks' list")
    try:
        records = [record_from_row(row) for row in rows]
    except ValueError as exc:
        raise SnapshotError(f"task snapshot {path}: {exc}") from exc
    return {record.task_id: record for record in records}


# ── the live task source (fused-memory MCP) ──────────────────────────────────

DEFAULT_FUSED_MEMORY_URL = "http://127.0.0.1:8002/mcp"
FIND_PAGE_LIMIT = 100
_FIND = "find_tasks_by_metadata"
_SOURCE_FAILURES = (escalation_mcp.EscalationError, *escalation_mcp.TRANSPORT_ERRORS)

CallTool = Callable[[str, dict], object]


def needed_task_ids(sidecars: Sequence[Sidecar]) -> set[str]:
    """Bound task ids whose blocks carry at least one mechanical capability."""
    return {task_id for task_id, bindings in collect_bindings(sidecars).by_task.items()
            if any(binding.capabilities for binding in bindings)}


def _call(call_tool: CallTool, tool: str, arguments: dict) -> Mapping:
    try:
        payload = call_tool(tool, arguments)
    except _SOURCE_FAILURES as exc:
        raise TaskSourceError(tool, _one_line(exc)) from exc
    if not isinstance(payload, Mapping):
        raise TaskSourceError(tool, f"payload is not an object: {payload!r:.120}")
    return payload


def _record(tool: str, row: object) -> TaskRecord:
    try:
        return record_from_row(row)
    except ValueError as exc:
        raise TaskSourceError(tool, str(exc)) from exc


def _get_task(call_tool: CallTool, project_root: str, task_id: object) -> TaskRecord:
    row = _call(call_tool, "get_task", {"id": str(task_id), "project_root": project_root})
    return _record("get_task", row)


def _carrier_rows(call_tool: CallTool, project_root: str) -> list:
    """Every task carrying metadata.delivered_checks, paged by 'returned'."""
    rows, offset = [], 0
    while True:
        payload = _call(call_tool, _FIND, {
            "project_root": project_root, "key": "delivered_checks", "include_rows": True,
            "limit": FIND_PAGE_LIMIT, "offset": offset})
        results, pagination = payload.get("results"), payload.get("pagination") or {}
        if not isinstance(results, list) or not isinstance(pagination, Mapping):
            raise TaskSourceError(_FIND, "payload lacks a results list or pagination object")
        rows += results
        if not pagination.get("has_more"):
            return rows
        returned = pagination.get("returned")
        if isinstance(returned, bool) or not isinstance(returned, int) or returned <= 0:
            raise TaskSourceError(_FIND, f"pagination made no progress at offset {offset}")
        offset += returned


def _census(call_tool: CallTool, project_root: str, ids: list[str]) -> Mapping:
    payload = _call(call_tool, "get_statuses", {"ids": ids, "project_root": project_root})
    statuses = payload.get("statuses")
    if not isinstance(statuses, Mapping):
        raise TaskSourceError("get_statuses", "payload lacks a statuses object")
    return statuses


def load_live_tasks(call_tool: CallTool, project_root: str,
                    needed_ids: set[str]) -> dict[str, TaskRecord]:
    """Every delivered_checks carrier, plus each needed id that exists but
    carries none. An id get_statuses omits stays absent (MISSING_TASK)."""
    records: dict[str, TaskRecord] = {}
    for row in _carrier_rows(call_tool, project_root):
        truncated = isinstance(row, Mapping) and row.get("truncated_row")
        record = (_get_task(call_tool, project_root, row.get("task_id")) if truncated
                  else _record(_FIND, row))
        records[record.task_id] = record
    absent = sorted(set(needed_ids) - records.keys(), key=_task_order)
    if absent:
        known = _census(call_tool, project_root, absent)
        for task_id in absent:
            if task_id in known:
                records[task_id] = _get_task(call_tool, project_root, task_id)
    return records


def default_project_root(root: Path) -> Path:
    """The main checkout of `root`: the parent of its git common dir."""
    common = _git(root, "rev-parse", "--path-format=absolute", "--git-common-dir").strip()
    return Path(common).resolve().parent


def fused_memory_url(cli_value: str | None, environ: Mapping[str, str]) -> str:
    return cli_value or environ.get("FUSED_MEMORY_URL") or DEFAULT_FUSED_MEMORY_URL


def open_fused_memory(url: str) -> CallTool:
    """A call_tool bound to an initialized fused-memory MCP session."""
    session = escalation_mcp.McpSession(url, "delivered-check-drift")
    try:
        session.open()
    except _SOURCE_FAILURES as exc:
        raise TaskSourceError("session-open", f"{url}: {_one_line(exc)}") from exc

    def call_tool(name: str, arguments: dict) -> object:
        return session.call_tool(name, arguments)

    return call_tool


# ── report ───────────────────────────────────────────────────────────────────

def _finding_line(finding: Finding) -> str:
    where = [finding.sidecar] if finding.sidecar is not None else []
    if finding.label is not None:
        where.append(finding.label)
    if finding.task_id is not None:
        where.append(f"task #{finding.task_id}")
    if finding.capability is not None:
        where.append(finding.capability)
    if finding.differing_fields:
        where.append(f"fields: {', '.join(finding.differing_fields)}")
    head = f"  {finding.disposition.value.upper()} {finding.kind.value} {' '.join(where)}"
    return f"{head}\n      {finding.detail}\n      remedy: {REMEDY[finding.kind]}"


def render_text(report: AuditReport) -> str:
    live = [f for f in report.findings if f.disposition is Disposition.LIVE]
    settled = [f for f in report.findings if f.disposition is Disposition.SETTLED]
    lines = [f"delivered-check drift: {len(live)} live, {len(settled)} settled, "
             f"{len(report.exemptions)} exempt"]
    for title, findings in (("LIVE findings", live), ("SETTLED findings (done tasks)", settled)):
        if findings:
            lines += ["", f"{title}:"] + [_finding_line(f) for f in findings]
    if report.exemptions:
        lines += ["", "Exemptions:"] + [
            f"  {e.sidecar} {e.label or '-'} task #{e.task_id} — {e.reason}"
            for e in report.exemptions]
    coverage = dataclasses.asdict(report.coverage)
    lines += ["", "Coverage: " + " ".join(f"{k}={v}" for k, v in coverage.items())]
    return "\n".join(lines)


def _json_default(value: object) -> object:
    if isinstance(value, enum.Enum):
        return value.value
    raise TypeError(f"not JSON serialisable: {value!r}")


def render_json(report: AuditReport) -> str:
    return json.dumps(dataclasses.asdict(report), default=_json_default,
                      ensure_ascii=False, indent=2)


# ── CLI ──────────────────────────────────────────────────────────────────────


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Report drift between capability-manifest sidecars and task "
                    "metadata.delivered_checks (read-only).")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent,
                        help="checkout whose tracked sidecars are swept (default: this repo)")
    parser.add_argument("--tasks-file", type=Path,
                        help="read tasks from a JSON snapshot {\"tasks\": [row, ...]} "
                             "instead of fused-memory")
    parser.add_argument("--json", action="store_true", help="emit the report as JSON")
    parser.add_argument("--fused-memory-url",
                        help="fused-memory MCP URL (default: $FUSED_MEMORY_URL, else "
                             "http://127.0.0.1:8002/mcp)")
    parser.add_argument("--project-root", type=Path,
                        help="task-store project root, under which each task's prd_path is "
                             "resolved as the stamper resolves it (default: the main checkout "
                             "of --root)")
    return parser


def load_tasks(args: argparse.Namespace, sidecars: Sequence[Sidecar], project_root: Path,
               open_call_tool: Callable[[str], CallTool] | None) -> dict[str, TaskRecord]:
    if args.tasks_file is not None:
        return load_snapshot(args.tasks_file)
    needed = needed_task_ids(sidecars)
    opener = open_call_tool or open_fused_memory
    call_tool = opener(fused_memory_url(args.fused_memory_url, os.environ))
    return load_live_tasks(call_tool, str(project_root), needed)


def main(argv: Sequence[str] | None = None,
         open_call_tool: Callable[[str], CallTool] | None = None) -> int:
    args = _parser().parse_args(argv)
    reconfigure = getattr(sys.stdout, "reconfigure", None)
    if reconfigure is not None:
        reconfigure(errors="backslashreplace")
    try:
        sidecars = load_sidecars(args.root)
        if not sidecars:
            raise DiscoveryError(f"no tracked *{SIDECAR_SUFFIX} under {SIDECAR_DIR} in {args.root}")
        # The stamper's root: sidecars are swept in --root, but a prd_path is
        # resolved where commit_planning resolved it, so an absolute one under
        # the main checkout is read the same from any linked worktree.
        project_root = args.project_root or default_project_root(args.root)
        tasks = load_tasks(args, sidecars, project_root, open_call_tool)
    except (DiscoveryError, SnapshotError, TaskSourceError) as exc:
        print(f"delivered_check_drift: {exc}", file=sys.stderr)
        return EXIT_UNRUNNABLE
    report = audit(sidecars, tasks, project_root)
    print(render_json(report) if args.json else render_text(report))
    live = any(f.disposition is Disposition.LIVE for f in report.findings)
    return EXIT_DRIFT if live else EXIT_CLEAN


if __name__ == "__main__":
    sys.exit(main())
