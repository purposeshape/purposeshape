"""plan — the typed verify plan, or the refusal to plan: its steps, their kinds and phases, and its header (PRD D2).

Records only. build composes a Plan, and render is the one producer of its
text and JSON projections. A step's kind decides how the executor runs it
(StepKind.execution) and whether its render carries the loader-path scrub
(StepKind.scrubs); KIND_COMMANDS is the one statement of which command
records each kind may hold, checked whenever a Step is built. A step that
runs tests says how its tests are counted (Step.counted_by), and
COUNTED_COMMANDS states which command records each way of counting reads.

The environment section's lines are records here too (EnvLine); environment
builds them, so it imports this module, never the other way round.

A record whose text render puts a field inside single (or double) quotes
refuses that quote, since the rendered shell line would otherwise break. Where
a reader can refuse the text before any record is built, the record names the
quote as a class constant for it: the path-knob resolvers refuse the plan with
unquotable_knob (AttemptStamp, ConfirmRecorded, VitestRecorded), and retry.subset runs a pass
in full instead of subsetting it by an unquotable retry id
(NextestFlags.RETRY_ID_QUOTE).
"""

from collections.abc import Iterable
from dataclasses import dataclass
from typing import ClassVar
from enum import Enum
from types import MappingProxyType

from reify_verify.diagnostics import ERROR
from reify_verify.invocation import Action, Scope
from reify_verify.narrowing import Narrowing
from reify_verify.phase import Phase
from reify_verify.policy import (
    HeavyPartition,
    Profile,
    ProfileSelection,
    ProfileWidening,
    Role,
    refuse_unscoped_run_ignored,
)
from reify_verify.scope import ScopeDecision


JOBSERVER_VAR = "CARGO_MAKEFLAGS"


@dataclass(frozen=True)
class CargoEnvSourced:
    path: str


@dataclass(frozen=True)
class CargoEnvMissing:
    pass


@dataclass(frozen=True)
class Exported:
    name: str
    value: str


class UnsetCause(Enum):
    OFFLINE = "offline"
    STALE = "stale"
    MISSING = "missing"


@dataclass(frozen=True)
class JobserverUnset:
    """JOBSERVER_VAR left unset; fifo is None only when the role has no jobserver pool."""

    cause: UnsetCause
    fifo: str | None


EnvLine = CargoEnvSourced | CargoEnvMissing | Exported | JobserverUnset


SINGLE_QUOTE = "'"
DOUBLE_QUOTE = '"'
QUOTE_NAMES = MappingProxyType({SINGLE_QUOTE: "single", DOUBLE_QUOTE: "double"})


def _refuse_quote(record: str, field: str, text: str | None, quote: str) -> None:
    if text is not None and quote in text:
        raise ValueError(
            f"{record}: {field} renders inside {QUOTE_NAMES[quote]} quotes, so it cannot hold one "
            f"({text!r})"
        )


def _refuse_single_quote(record: str, field: str, text: str | None) -> None:
    _refuse_quote(record, field, text, SINGLE_QUOTE)


class Execution(Enum):
    """How the executor runs a step: its render through bash, or by the step's own structure."""

    RENDER = "render"
    STRUCTURAL = "structural"


class StepKind(Enum):
    CARGO = "cargo"
    TOOL = "tool"
    BUILTIN = "builtin"
    MAIN_SHELL = "main_shell"
    SENTINEL = "sentinel"

    @property
    def scrubs(self) -> bool:
        """A TOOL step's render starts with the loader-path scrub; no other kind's does."""
        return self is StepKind.TOOL

    @property
    def execution(self) -> Execution:
        """The main shell's own steps (the node lane, the semaphore sentinels) are structural."""
        if self in (StepKind.MAIN_SHELL, StepKind.SENTINEL):
            return Execution.STRUCTURAL
        return Execution.RENDER


class Launcher(Enum):
    """How a Script's program runs: `./<path>`, `bash <path>`, or `python3 -I -B <path>`."""

    EXEC = "exec"
    BASH = "bash"
    PYTHON = "python"


@dataclass(frozen=True)
class Script:
    """A repo script: `[K=V ...] [timeout <wall>] <launcher's program> [args] [2>&1]`."""

    path: str
    args: tuple[str, ...] = ()
    wall: str | None = None
    launcher: Launcher = Launcher.EXEC
    env: tuple[tuple[str, str], ...] = ()
    stderr_to_stdout: bool = False


@dataclass(frozen=True)
class Workspace:
    pass


@dataclass(frozen=True)
class Packages:
    names: tuple[str, ...]

    def __post_init__(self):
        if not self.names:
            raise ValueError("Packages: a package selector names at least one package")


Selector = Workspace | Packages


@dataclass(frozen=True)
class Cargo:
    """`timeout <wall> <prio>cargo <subcommand> [--release] <selector> <args> [2>&1]`."""

    subcommand: str
    selector: Selector
    args: tuple[str, ...]
    wall: str
    prio: str
    release: bool = False
    stderr_to_stdout: bool = False


@dataclass(frozen=True)
class Chain:
    """Commands joined by `&&`."""

    parts: tuple["Command", ...]


@dataclass(frozen=True)
class Guarded:
    """`if test <flag> <path>; then <body>; [else echo '<warning>'; ]fi [2>&1]`."""

    test_flag: str
    path: str
    body: "Command"
    else_warning: str | None = None
    stderr_to_stdout: bool = False

    def __post_init__(self):
        if self.test_flag not in ("-f", "-d"):
            raise ValueError(f"Guarded: test flag {self.test_flag!r} is not -f or -d")
        _refuse_single_quote("Guarded", "else_warning", self.else_warning)


@dataclass(frozen=True)
class NodeProject:
    """One node project of the gui lane, guarded on `guard_path` and run in `dir`."""

    guard_flag: str
    guard_path: str
    dir: str
    minutes: int
    commands: tuple[str, ...]

    def __post_init__(self):
        """Each command is one simple command: the tuple, not the text, says when it is a compound."""
        if not self.commands:
            raise ValueError(f"NodeProject: {self.dir} runs no command")
        for command in self.commands:
            if "&&" in command:
                raise ValueError(f"NodeProject: command {command!r} is a compound; list its parts")
            _refuse_single_quote("NodeProject", "a command", command)


VITEST_CONFIRM_RECORDER = "scripts/vitest-confirm-record.py"
# The variable gui/vitest-confirm-failed-reporter.ts reads its events path from.
VITEST_CONFIRM_EVENTS_VAR = "REIFY_VITEST_CONFIRM_EVENTS"


@dataclass(frozen=True)
class VitestRecorded:
    """`( <project>, its vitest reporter streaming events to `events`; VITEST_CONFIRM_RECORDER reduces them
    with the project's exit to the gui record at `record`, for --confirm-failed; exit with the project's status )`.

    The paths render inside PATH_QUOTE.
    """

    PATH_QUOTE: ClassVar[str] = DOUBLE_QUOTE

    project: NodeProject
    events: str
    record: str

    def __post_init__(self):
        for field in ("events", "record"):
            _refuse_quote("VitestRecorded", field, getattr(self, field), self.PATH_QUOTE)


@dataclass(frozen=True)
class NodeLaneStart:
    """The node lane started in the background of the main shell, overlapping clippy."""

    projects: tuple[NodeProject | VitestRecorded, ...]


@dataclass(frozen=True)
class NodeLaneJoin:
    pass


@dataclass(frozen=True)
class HeadStamp:
    """`git rev-parse HEAD > <path> 2>/dev/null || true`: records the commit a build was made from."""

    path: str


@dataclass(frozen=True)
class ArtifactAssertion:
    """`if test -f <manifest> && [ ! -f <artifact> ]; then echo '<error>' >&2; false; fi 2>&1`."""

    manifest: str
    artifact: str
    error: str

    def __post_init__(self):
        _refuse_single_quote("ArtifactAssertion", "error", self.error)


@dataclass(frozen=True)
class InfraLeafLoop:
    """One selective-infra leaf: every file `glob` matches, run in turn under `env` and the scrub.

    `scrub_prefix` is the `env -u …` text the git-env scrub seam prints;
    `unset` names the further variables the member runs without.
    """

    glob: str
    env: tuple[tuple[str, str], ...]
    wall: str
    scrub_prefix: str
    unset: tuple[str, ...]


@dataclass(frozen=True)
class NextestFlags:
    """A nextest pass's flags: its one filter expression, --run-ignored, --no-fail-fast and --test-threads.

    Without retry ids the heavy filter, when the partition applies one, is
    double-quoted; with them it joins the ids' expression inside
    RETRY_ID_QUOTE, so it refuses both quotes there. Only a heavy-only pass
    runs ignored tests.
    """

    RETRY_ID_QUOTE: ClassVar[str] = SINGLE_QUOTE

    heavy: HeavyPartition
    heavy_filter: str
    run_ignored: bool
    no_fail_fast: bool
    test_threads: int | None
    retry_ids: tuple[str, ...]

    def __post_init__(self):
        refuse_unscoped_run_ignored(
            "NextestFlags", self.heavy is HeavyPartition.ONLY, self.run_ignored
        )
        _refuse_quote("NextestFlags", "heavy_filter", self.heavy_filter, DOUBLE_QUOTE)
        if self.retry_ids and self.heavy is not HeavyPartition.INCLUDED:
            _refuse_quote("NextestFlags", "heavy_filter", self.heavy_filter, self.RETRY_ID_QUOTE)
        for test_id in self.retry_ids:
            _refuse_quote("NextestFlags", "retry_ids", test_id, self.RETRY_ID_QUOTE)


@dataclass(frozen=True)
class NextestRun:
    """`timeout <wall> <prio>cargo nextest run <selector>[ --release][ --features f]<flags> --config-file <path>`."""

    selector: Selector
    release: bool
    features: tuple[str, ...]
    wall: str
    prio: str
    flags: NextestFlags
    config_file: str


@dataclass(frozen=True)
class NextestBuild:
    """`timeout <wall> <prio>cargo nextest run --no-run <selector>[ --release][ --features f] --config-file <path>`:
    a test pass's build, without running it; its run's cargo options and config, and none of its run-only flags."""

    selector: Selector
    release: bool
    features: tuple[str, ...]
    wall: str
    prio: str
    config_file: str


CONFIRM_RECORDER = "scripts/confirm-failed-manifest.sh"


@dataclass(frozen=True)
class ConfirmRecorded:
    """`( <run>; CONFIRM_RECORDER records the failing ids for --confirm-failed; exit with the run's status )`.

    The recorder's paths render inside PATH_QUOTE.
    """

    PATH_QUOTE: ClassVar[str] = DOUBLE_QUOTE

    run: NextestRun
    junit: str
    manifest: str
    sidecar: str
    profile: Profile

    def __post_init__(self):
        for field in ("junit", "manifest", "sidecar"):
            _refuse_quote("ConfirmRecorded", field, getattr(self, field), self.PATH_QUOTE)


TestPass = NextestRun | ConfirmRecorded


def _is_guarded_test_pass(command) -> bool:
    """`if test -f <manifest>; then <script> && … && <test pass>; fi`: a test pass behind its crate's guard."""
    match command:
        case Guarded(body=Chain(parts=(*setup, run))):
            return isinstance(run, TestPass) and all(isinstance(part, Script) for part in setup)
    return False


@dataclass(frozen=True)
class SlotFdClosed:
    """`<body> 9<&-`: the test pass, or its build, runs without the semaphore slot's descriptor.

    The body is one test pass, bare or behind its crate's guard, or one bare
    test-pass build: a CARGO step admits this record, so it must not carry any
    other command past that check.
    """

    body: "TestPass | NextestBuild | Guarded"

    def __post_init__(self):
        if not (
            isinstance(self.body, TestPass | NextestBuild) or _is_guarded_test_pass(self.body)
        ):
            raise ValueError(
                "SlotFdClosed: the body is one test pass, bare or guarded, or one bare "
                f"test-pass build (NextestBuild), not {self.body!r}"
            )


@dataclass(frozen=True)
class Marker:
    """`echo '<text>'`: a line the plan's run prints in a pass's place."""

    text: str

    def __post_init__(self):
        _refuse_single_quote("Marker", "text", self.text)


@dataclass(frozen=True)
class AttemptStamp:
    """The attempt sidecar: the tree a run built from, its profiles and the time, written to `path`.

    The path renders inside PATH_QUOTE.
    """

    PATH_QUOTE: ClassVar[str] = DOUBLE_QUOTE

    path: str
    profiles: tuple[Profile, ...]

    def __post_init__(self):
        _refuse_quote("AttemptStamp", "path", self.path, self.PATH_QUOTE)


@dataclass(frozen=True)
class SemaphoreAcquire:
    """The main shell takes a test-run slot; the test passes run while it holds it."""


@dataclass(frozen=True)
class SemaphoreRelease:
    """The main shell gives the test-run slot back."""


Command = (
    Script
    | Cargo
    | Chain
    | Guarded
    | NodeProject
    | VitestRecorded
    | NodeLaneStart
    | NodeLaneJoin
    | HeadStamp
    | ArtifactAssertion
    | InfraLeafLoop
    | NextestRun
    | NextestBuild
    | ConfirmRecorded
    | SlotFdClosed
    | Marker
    | AttemptStamp
    | SemaphoreAcquire
    | SemaphoreRelease
)

KIND_COMMANDS = MappingProxyType(
    {
        StepKind.CARGO: (Cargo, Guarded, SlotFdClosed),
        StepKind.TOOL: (Script, Guarded, NodeProject, VitestRecorded, InfraLeafLoop),
        StepKind.BUILTIN: (ArtifactAssertion, Marker),
        StepKind.MAIN_SHELL: (NodeLaneStart, NodeLaneJoin),
        StepKind.SENTINEL: (SemaphoreAcquire, SemaphoreRelease),
    }
)



class CountedBy(Enum):
    """How a test-running step's tests are counted for the test-count attestation.

    The emitter that builds a test-running step sets it; testcounts holds the
    reader of each. A step that runs no test carries None.
    """

    NEXTEST_JUNIT = "nextest_junit"
    VITEST_REPORT = "vitest_report"
    RUN_ALL_EVENTS = "run_all_events"
    INFRA_LEAF_GLOB = "infra_leaf_glob"
    INFRA_SCRIPT = "infra_script"


COUNTED_COMMANDS = MappingProxyType(
    {
        CountedBy.NEXTEST_JUNIT: (SlotFdClosed,),
        CountedBy.VITEST_REPORT: (NodeProject, VitestRecorded, NodeLaneStart),
        CountedBy.RUN_ALL_EVENTS: (Guarded,),
        CountedBy.INFRA_LEAF_GLOB: (InfraLeafLoop,),
        CountedBy.INFRA_SCRIPT: (Guarded,),
    }
)

# The commands whose step may defer its failure: a test pass or its build, and the node lane's projects and
# join. No later step depends on a test pass or a node lane step (PRD D10). The pass after a build does: it
# builds again, so on a role that does not fail fast a failed build is followed by its pass, which fails on
# the same compile error (a second FAILED line), or after a build killed at its wall builds for up to its own
# wall more. The build defers all the same (task 12901), so a debug compile error still lets the release pass
# run, as it did while the debug build ran inside the debug pass; the run exits with the build's status.
DEFERRING_COMMANDS = (SlotFdClosed, NodeProject, VitestRecorded, NodeLaneJoin)


def _refuse_command(owner: str, allowed: tuple[type, ...], command: "Command") -> None:
    if not isinstance(command, allowed):
        names = ", ".join(sorted(t.__name__ for t in allowed)) or "none"
        raise ValueError(f"Step: {owner} cannot hold a {type(command).__name__} command (allowed: {names})")


@dataclass(frozen=True)
class Step:
    kind: StepKind
    phase: Phase
    command: Command
    gate_path: str | None
    guard_file: str | None
    annotation: tuple[str, ...] = ()
    defers_failure: bool = False
    counted_by: CountedBy | None = None

    def __post_init__(self):
        _refuse_command(f"a {self.kind.value} step", KIND_COMMANDS[self.kind], self.command)
        if self.counted_by is not None:
            _refuse_command(
                f"a {self.kind.value} step counted by {self.counted_by.value}",
                COUNTED_COMMANDS[self.counted_by],
                self.command,
            )
        if (
            self.counted_by is CountedBy.NEXTEST_JUNIT
            and isinstance(self.command, SlotFdClosed)
            and isinstance(self.command.body, NextestBuild)
        ):
            raise ValueError(
                f"Step: a step counted by its JUnit report ({CountedBy.NEXTEST_JUNIT.value}) runs tests, and a "
                f"test-pass build runs none (body {self.command.body!r})"
            )
        if self.phase.cargo_bearing != (self.kind is StepKind.CARGO):
            raise ValueError(
                f"Step: a {StepKind.CARGO.value} step carries a cargo-bearing phase and no other "
                f"step does (kind={self.kind.value}, phase={self.phase.value})"
            )
        if self.defers_failure:
            _refuse_command(f"a {self.kind.value} step that defers its failure", DEFERRING_COMMANDS, self.command)


@dataclass(frozen=True)
class PlanHeader:
    """profile_widened: why profile_selection is wider than the --profile argument (None: it is not)."""

    action: Action
    profile_selection: ProfileSelection
    scope: Scope
    include_infra: bool
    role: Role
    profile_widened: ProfileWidening | None

    @property
    def profiles(self) -> tuple[Profile, ...]:
        return self.profile_selection.profiles


@dataclass(frozen=True)
class RetryMarker:
    """The failed_only retry's applied subset counts, printed before the header."""

    nextest_debug: int
    nextest_release: int
    run_all: int
    gui: int


@dataclass(frozen=True)
class Plan:
    retry_marker: RetryMarker | None
    header: PlanHeader
    selective_infra_note: bool
    scope: ScopeDecision
    narrowing: Narrowing
    heavy_partition: HeavyPartition | None
    environment: tuple[EnvLine, ...] = ()
    steps: tuple[Step, ...] = ()


@dataclass(frozen=True)
class Refused:
    """The refusal to plan: the lines printed instead of a plan, and its exit code, which is never 0."""

    lines: tuple[str, ...]
    exit_code: int

    def __post_init__(self):
        if self.exit_code == 0:
            raise ValueError(f"Refused: a refusal is a failure, so its exit code is never 0 (lines {self.lines!r})")


def unquotable_knob(values: Iterable[tuple[str, str]], quote: str) -> Refused | None:
    """The refusal for the first (knob name, value) whose value holds `quote`, which its step renders it inside.

    The plan refuses it, exit 1, rather than render a broken line.
    """
    for name, value in values:
        if quote in value:
            return Refused(
                (
                    f"{ERROR}{name}={value} holds a {QUOTE_NAMES[quote]} quote, and the "
                    f"plan renders it inside {QUOTE_NAMES[quote]} quotes; refusing to plan a broken "
                    "command line",
                ),
                1,
            )
    return None
