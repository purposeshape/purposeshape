"""journalplan — <journal>/plan.json, the plan as the executor's journal hands it to scripts/verify-ledger.py.

The file holds each plan step's render and the phase the planner tagged it
with. The journal (reify_verify.journal) writes it, and the ledger's run-begin
reads it. This module imports only the stdlib and reify_verify.phase, so the
ledger reads the plan without loading the executor.
"""

import json
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from reify_verify.phase import Phase

PLAN_FILE = "plan.json"


@dataclass(frozen=True)
class JournalStep:
    """One plan step as the journal holds it: its render and the phase the planner tagged it with."""

    cmd: str
    phase: Phase


def write_plan(directory: Path, steps: Sequence[JournalStep]) -> None:
    """Write `directory`/PLAN_FILE: a JSON array of each step's {"cmd", "phase"}."""
    plan = [{"cmd": step.cmd, "phase": step.phase.value} for step in steps]
    (Path(directory) / PLAN_FILE).write_text(json.dumps(plan), encoding="utf-8")


def read_plan(directory: Path) -> list[JournalStep]:
    """`directory`/PLAN_FILE's steps; a ValueError names the document or the step it refuses."""
    plan = json.loads((Path(directory) / PLAN_FILE).read_text(encoding="utf-8"))
    if not isinstance(plan, list):
        raise ValueError(f"{PLAN_FILE} holds a {type(plan).__name__}, not a list of plan steps")
    return [_step(index, entry) for index, entry in enumerate(plan)]


def _step(index: int, entry: object) -> JournalStep:
    """Entry `index` as a JournalStep; any other shape, or a tag that is not a Phase value, is refused."""
    if not (isinstance(entry, dict) and isinstance(entry.get("cmd"), str) and isinstance(entry.get("phase"), str)):
        raise ValueError(f'plan step {index} is not an object with str "cmd" and "phase": {entry!r}')
    tag = entry["phase"]
    try:
        return JournalStep(entry["cmd"], Phase(tag))
    except ValueError:
        raise ValueError(
            f"plan step {index} carries phase {tag!r}, which is not a reify_verify.phase.Phase value"
        ) from None
