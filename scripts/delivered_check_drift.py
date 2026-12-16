#!/usr/bin/env python3
"""
delivered_check_drift.py — report drift between PRD capability-manifest
sidecars and task metadata.delivered_checks.

The dispatch gate executes each producer task's metadata.delivered_checks.
The .capability-manifest.yaml sidecar is the authoring record commit_planning
copies from once; nothing re-synchronises the two afterwards. This tool pairs
them by (task id, capability name) and names every disagreement.

Read-only: it writes nothing.
"""

from __future__ import annotations

import dataclasses
import enum
import re
from collections.abc import Mapping, Sequence
from pathlib import Path


# ── vocabulary ───────────────────────────────────────────────────────────────

class DriftKind(enum.Enum):
    SIDECAR_ONLY = "sidecar-only"
    METADATA_ONLY = "metadata-only"
    DESCRIPTOR_MISMATCH = "descriptor-mismatch"
    MISSING_TASK = "missing-task"
    UNBOUND_TASK = "unbound-task"
    UNREADABLE_SIDECAR = "unreadable-sidecar"


class Disposition(enum.Enum):
    LIVE = "live"
    SETTLED = "settled"


# The one place each kind's remedy is stated; the report reads it from here.
REMEDY = {
    DriftKind.SIDECAR_ONLY:
        "the gate never runs it: mirror the task's complete delivered_checks list with update_task",
    DriftKind.METADATA_ONLY:
        "add the capability to the sidecar block, or drop the entry from metadata with update_task",
    DriftKind.DESCRIPTOR_MISMATCH:
        "make the copies agree; the gate runs the metadata copy (update_task), the sidecar is the record",
    DriftKind.MISSING_TASK:
        "the block's task_id names no task: correct the block's task_id",
    DriftKind.UNBOUND_TASK:
        "no block binds this task: stamp its id into the sidecar block, or clear its prd_path/prd_task_label",
    DriftKind.UNREADABLE_SIDECAR:
        "fix the sidecar so it parses as a mapping with a 'tasks' list",
}

STANDARD_RETIRED_REASON = "E3 standard-retired rollback target (PRD sec.11)"
COARSE_REASON = ("E3 coarse-arm producer (composite prd_task_label / x_e3_arm coarse)"
                 " — no coarse sidecar by design")

SIDECAR_SUFFIX = ".capability-manifest.yaml"


# ── records ──────────────────────────────────────────────────────────────────

@dataclasses.dataclass(frozen=True)
class TaskRecord:
    task_id: str
    status: str
    metadata: Mapping


@dataclasses.dataclass(frozen=True)
class Sidecar:
    relpath: str
    doc: Mapping | None
    error: str | None


@dataclasses.dataclass(frozen=True)
class Finding:
    kind: DriftKind
    disposition: Disposition
    sidecar: str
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
    sidecars_swept: int = 0
    bound_blocks: int = 0
    unstamped_blocks: int = 0
    external_blocks: int = 0
    tasks_compared: int = 0
    pairs_compared: int = 0
    reverse_population: int = 0
    skipped_cancelled: int = 0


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


@dataclasses.dataclass(frozen=True)
class Ruling:
    """How a task's drift is reported: as a finding with `disposition`, as an
    exemption with `exempt_reason`, or (both None) not at all."""
    disposition: Disposition | None
    exempt_reason: str | None = None

    @property
    def skipped(self) -> bool:
        return self.disposition is None and self.exempt_reason is None


SKIP = Ruling(None)


# ── disposition ──────────────────────────────────────────────────────────────

def is_coarse_producer(metadata: Mapping) -> bool:
    label = metadata.get("prd_task_label")
    composite = isinstance(label, str) and ("=" in label or "+" in label)
    return metadata.get("x_e3_arm") == "coarse" or composite


def rule(record: TaskRecord, *, unbound: bool = False) -> Ruling:
    """The single disposition rule for every finding. `unbound` admits the
    reverse-only coarse exemption: a coarse task a block binds stays compared."""
    metadata = record.metadata
    if record.status == "cancelled":
        return SKIP
    if unbound and is_coarse_producer(metadata):
        return Ruling(None, COARSE_REASON)
    if record.status == "deferred" and metadata.get("x_e3_arm") == "standard-retired":
        return Ruling(None, STANDARD_RETIRED_REASON)
    if record.status == "done":
        return Ruling(Disposition.SETTLED)
    return Ruling(Disposition.LIVE)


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


# ── sidecar blocks ───────────────────────────────────────────────────────────

def _task_id_of(block: Mapping) -> str | None:
    task_id = block.get("task_id")
    if isinstance(task_id, bool):
        return None
    if isinstance(task_id, int):
        return str(task_id)
    if isinstance(task_id, str) and task_id.strip():
        return task_id.strip()
    return None


def _blocks(sidecar: Sidecar) -> list[Mapping]:
    tasks = sidecar.doc.get("tasks") if isinstance(sidecar.doc, Mapping) else None
    return [block for block in tasks or () if isinstance(block, Mapping)]


def mechanical_capabilities(block: Mapping) -> tuple[tuple[str, Mapping], ...]:
    found = []
    for capability in block.get("capabilities") or ():
        if not isinstance(capability, Mapping):
            continue
        name, check = capability.get("name"), capability.get("delivered_check")
        if isinstance(name, str) and name and is_mechanical(check):
            found.append((name, check))
    return tuple(found)


@dataclasses.dataclass
class _Tally:
    """Mutable counters, frozen into a Coverage once the audit is done."""
    sidecars_swept: int = 0
    bound_blocks: int = 0
    unstamped_blocks: int = 0
    external_blocks: int = 0
    tasks_compared: int = 0
    pairs_compared: int = 0
    reverse_population: int = 0
    skipped: set = dataclasses.field(default_factory=set)

    def freeze(self) -> Coverage:
        counts = {f.name: getattr(self, f.name) for f in dataclasses.fields(self)
                  if f.name != "skipped"}
        return Coverage(**counts, skipped_cancelled=len(self.skipped))


def collect_bindings(sidecars: Sequence[Sidecar], tally: _Tally) -> dict[str, list[Binding]]:
    """Every block bound to a task id, grouped by id across all sidecars."""
    by_task: dict[str, list[Binding]] = {}
    for sidecar in sidecars:
        if sidecar.error is not None:
            continue
        for block in _blocks(sidecar):
            capabilities = mechanical_capabilities(block)
            task_id = _task_id_of(block)
            if block.get("external_task_id") is not None:
                tally.external_blocks += 1
            elif task_id is None:
                tally.unstamped_blocks += bool(capabilities)
            else:
                tally.bound_blocks += 1
                label = block.get("label")
                by_task.setdefault(task_id, []).append(Binding(
                    sidecar.relpath, label if isinstance(label, str) else None,
                    task_id, capabilities))
    return by_task


# ── the forward comparison ───────────────────────────────────────────────────

def metadata_entries(metadata: Mapping) -> dict[str, Mapping]:
    """metadata.delivered_checks keyed by 'name'; unnamed entries ignored."""
    entries: dict[str, Mapping] = {}
    checks = metadata.get("delivered_checks")
    for entry in checks if isinstance(checks, list) else ():
        if isinstance(entry, Mapping) and isinstance(entry.get("name"), str):
            entries.setdefault(entry["name"], entry)
    return entries


def _finding(kind, disposition, binding, capability=None, fields=(), detail=""):
    return Finding(kind, disposition, binding.sidecar, binding.task_id, binding.label,
                   capability, tuple(fields), detail)


def _describe_mismatch(fields, sidecar_check, metadata_check) -> str:
    a, b = normalized(sidecar_check), normalized(metadata_check)
    return "; ".join(f"{key}: sidecar {a.get(key)!r} vs metadata {b.get(key)!r}" for key in fields)


def compare_task(bindings: list[Binding], record: TaskRecord, disposition: Disposition,
                 tally: _Tally) -> list[Finding]:
    """Pair the union of the bindings' mechanical capabilities with the task's
    metadata entries by name."""
    expected: dict[str, list[tuple[Binding, Mapping]]] = {}
    for binding in bindings:
        for name, check in binding.capabilities:
            expected.setdefault(name, []).append((binding, check))
    actual = metadata_entries(record.metadata)
    findings = []
    for name in sorted(expected.keys() | actual.keys()):
        tally.pairs_compared += 1
        if name not in actual:
            findings += [_finding(DriftKind.SIDECAR_ONLY, disposition, binding, name,
                                  detail="declared in the sidecar; absent from metadata.delivered_checks")
                         for binding, _ in expected[name]]
        elif name not in expected:
            findings.append(_finding(DriftKind.METADATA_ONLY, disposition, bindings[0], name,
                                     detail="in metadata.delivered_checks; no mechanical capability "
                                            "of that name in any block binding this task"))
        else:
            for binding, check in expected[name]:
                fields = differing_fields(check, actual[name])
                if fields:
                    findings.append(_finding(DriftKind.DESCRIPTOR_MISMATCH, disposition, binding,
                                             name, fields,
                                             _describe_mismatch(fields, check, actual[name])))
    return findings


def forward_pass(by_task: dict[str, list[Binding]], tasks: Mapping[str, TaskRecord],
                 tally: _Tally) -> tuple[list[Finding], list[Exemption]]:
    findings: list[Finding] = []
    exemptions: list[Exemption] = []
    for task_id, bindings in by_task.items():
        bindings = sorted(bindings, key=lambda b: (b.sidecar, b.label or ""))
        record = tasks.get(task_id)
        if record is None:
            # A bound id with nothing mechanical to run loses nothing by being absent.
            findings += [_finding(DriftKind.MISSING_TASK, Disposition.LIVE, binding,
                                  detail=f"block binds task_id {task_id}; no such task was found")
                         for binding in bindings if binding.capabilities]
            continue
        ruling = rule(record)
        if ruling.skipped:
            tally.skipped.add(task_id)
        elif ruling.exempt_reason is not None:
            exemptions += [Exemption(b.sidecar, task_id, b.label, ruling.exempt_reason)
                           for b in bindings]
        else:
            tally.tasks_compared += 1
            findings += compare_task(bindings, record, ruling.disposition, tally)
    return findings, exemptions


# ── the reverse comparison ───────────────────────────────────────────────────

def derived_sidecar(prd_path: object, root: Path) -> str | None:
    """The stamper's rule: the PRD path minus '.md' plus the sidecar suffix,
    as a root-relative POSIX path; None for a non-path or an escape."""
    if not isinstance(prd_path, str) or not prd_path or "\0" in prd_path:
        return None
    base = Path(root).resolve()
    candidate = (base / (re.sub(r"\.md$", "", prd_path) + SIDECAR_SUFFIX)).resolve()
    try:
        return candidate.relative_to(base).as_posix()
    except ValueError:
        return None


def _nonempty_str(value: object) -> bool:
    return isinstance(value, str) and bool(value)


def _reverse_sidecar(record: TaskRecord, root: Path) -> str | None:
    """The derived sidecar of a task in the stamper's admission population."""
    metadata = record.metadata
    checks = metadata.get("delivered_checks")
    admitted = (_nonempty_str(metadata.get("prd_path"))
                and _nonempty_str(metadata.get("prd_task_label"))
                and isinstance(checks, list) and bool(checks))
    return derived_sidecar(metadata["prd_path"], root) if admitted else None


def _label_owner(sidecar: Sidecar, label: str) -> str:
    for block in _blocks(sidecar):
        if block.get("label") == label:
            owner = _task_id_of(block) or block.get("external_task_id")
            return (f"label {label!r} is declared by a block bound to {owner}" if owner
                    else f"label {label!r} is declared by a block with no task_id")
    return f"no block of this sidecar declares label {label!r}"


def reverse_pass(sidecars: Sequence[Sidecar], by_task: dict[str, list[Binding]],
                 tasks: Mapping[str, TaskRecord], root: Path,
                 tally: _Tally) -> tuple[list[Finding], list[Exemption]]:
    """Tasks that name a swept sidecar (prd_path) which binds them nowhere."""
    readable = {s.relpath: s for s in sidecars if s.error is None}
    bound = {(b.sidecar, task_id) for task_id, bs in by_task.items() for b in bs}
    findings: list[Finding] = []
    exemptions: list[Exemption] = []
    for record in tasks.values():
        relpath = _reverse_sidecar(record, root)
        if relpath not in readable:
            continue
        tally.reverse_population += 1
        if (relpath, record.task_id) in bound:
            continue
        label = record.metadata["prd_task_label"]
        ruling = rule(record, unbound=True)
        if ruling.skipped:
            tally.skipped.add(record.task_id)
        elif ruling.exempt_reason is not None:
            exemptions.append(Exemption(relpath, record.task_id, label, ruling.exempt_reason))
        else:
            findings.append(Finding(DriftKind.UNBOUND_TASK, ruling.disposition, relpath,
                                    record.task_id, label, None, (),
                                    _label_owner(readable[relpath], label)))
    return findings, exemptions


# ── the audit ────────────────────────────────────────────────────────────────

def _task_order(task_id: str | None) -> tuple:
    task_id = task_id or ""
    return (0, int(task_id), "") if task_id.isdigit() else (1, 0, task_id)


def _finding_order(finding: Finding) -> tuple:
    return (finding.sidecar, _task_order(finding.task_id), finding.capability or "",
            finding.kind.value)


def _exemption_order(exemption: Exemption) -> tuple:
    return (exemption.sidecar, _task_order(exemption.task_id), exemption.label or "")


def audit(sidecars: Sequence[Sidecar], tasks: Mapping[str, TaskRecord], root: Path) -> AuditReport:
    """Compare every swept sidecar against the task records. Pure: no I/O."""
    tally = _Tally(sidecars_swept=len(sidecars))
    by_task = collect_bindings(sidecars, tally)
    findings, exemptions = forward_pass(by_task, tasks, tally)
    unbound, coarse = reverse_pass(sidecars, by_task, tasks, root, tally)
    findings += unbound
    exemptions += coarse
    return AuditReport(sorted(findings, key=_finding_order),
                       sorted(exemptions, key=_exemption_order),
                       tally.freeze())
