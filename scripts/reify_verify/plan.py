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
from reify_verify.programs import PassFiles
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


TEST_UNIT_RUNNER = Script("scripts/run-test-unit.sh", launcher=Launcher.BASH)


@dataclass(frozen=True)
class InfraCheck:
    """`timeout <wall> <runner> --class infra --unit <script's path> … -- <script>`: a static check, held by the
    Guarded that tests its file. runner starts it through a test-unit cache session, if the run has one (task 12931)."""

    script: Script
    wall: str
    runner: Script = TEST_UNIT_RUNNER


@dataclass(frozen=True)
class InfraLeafLoop:
    """One selective-infra leaf: every file `glob` matches, run in turn under `env` and the scrub.

    `scrub_prefix` is the `env -u …` text the git-env scrub seam prints;
    `unset` names the further variables the member runs without; `runner`
    starts each member, as it does an InfraCheck's script.
    """

    glob: str
    env: tuple[tuple[str, str], ...]
    wall: str
    scrub_prefix: str
    unset: tuple[str, ...]
    runner: Script = TEST_UNIT_RUNNER


@dataclass(frozen=True)
class NextestFlags:
    """A nextest pass's flags: its one filter expression, --run-ignored, --no-fail-fast and --test-threads.

    The filter is one expression, since nextest unions several -E: the pass's
    packages (a Packages pass's package() terms, task 12926), the heavy filter
    when the partition applies one, and the retry ids, joined by `&`. With
    neither packages nor retry ids the heavy filter is double-quoted; with
    either, every term renders inside RETRY_ID_QUOTE, so the heavy filter
    refuses both quotes there and a package name or retry id refuses that one.
    Only a heavy-only pass runs ignored tests.
    """

    RETRY_ID_QUOTE: ClassVar[str] = SINGLE_QUOTE

    heavy: HeavyPartition
    heavy_filter: str
    run_ignored: bool
    no_fail_fast: bool
    test_threads: int | None
    retry_ids: tuple[str, ...]
    packages: tuple[str, ...] = ()

    def __post_init__(self):
        refuse_unscoped_run_ignored(
            "NextestFlags", self.heavy is HeavyPartition.ONLY, self.run_ignored
        )
        _refuse_quote("NextestFlags", "heavy_filter", self.heavy_filter, DOUBLE_QUOTE)
        if (self.retry_ids or self.packages) and self.heavy is not HeavyPartition.INCLUDED:
            _refuse_quote("NextestFlags", "heavy_filter", self.heavy_filter, self.RETRY_ID_QUOTE)
        for test_id in self.retry_ids:
            _refuse_quote("NextestFlags", "retry_ids", test_id, self.RETRY_ID_QUOTE)
        for package in self.packages:
            _refuse_quote("NextestFlags", "packages", package, self.RETRY_ID_QUOTE)


NAME_PROGRAMS = Script("scripts/name-test-programs.py", launcher=Launcher.PYTHON)
BUILD_PROGRAMS = Script("scripts/build-test-programs.py", launcher=Launcher.PYTHON)
DESCRIBE_PROGRAMS = Script("scripts/describe-test-programs.py", launcher=Launcher.PYTHON)


@dataclass(frozen=True)
class NameTestPrograms:
    """`python3 -I -B <script> --programs <files.programs> --left-out <files.left_out> --run-args <files.run_args>
    -- <selector>[ --release][ --features f]`: a test pass's naming, which writes the programs its build builds,
    the workspace's programs it leaves out (task 12926) and an empty run-args file (task 12929). script is the repo script it runs, so the JSON plan shows it."""

    files: PassFiles
    selector: Selector
    release: bool
    features: tuple[str, ...]
    script: Script = NAME_PROGRAMS


@dataclass(frozen=True)
class DescribeBegin:
    """`python3 -I -B <script> begin --pass <pass> --programs <files.programs> --document <files.begin_document>
    --config-file <path>[ --heavy "<heavy term>"][ --run-ignored] -- <selector>[ --release][ --features f]`: a
    test pass's A8.4 begin document, written from its naming's programs before its build (task 12928). It holds
    the run's heavy partition and --run-ignored, never its package() terms or retry ids, which the selection
    hash leaves to the run, so a retry's begin is its first attempt's. The heavy term renders inside
    DOUBLE_QUOTE, as the run's does. script is the repo script it runs, so the JSON plan shows it."""

    files: PassFiles
    selector: Selector
    release: bool
    features: tuple[str, ...]
    heavy: HeavyPartition
    heavy_filter: str
    run_ignored: bool
    config_file: str
    script: Script = DESCRIBE_PROGRAMS

    def __post_init__(self):
        refuse_unscoped_run_ignored("DescribeBegin", self.heavy is HeavyPartition.ONLY, self.run_ignored)
        _refuse_quote("DescribeBegin", "heavy_filter", self.heavy_filter, DOUBLE_QUOTE)


@dataclass(frozen=True)
class DescribeOpen:
    """`python3 -I -B <script> open --begin <files.begin_document> --binaries-metadata <files.binaries>
    --cargo-metadata <files.cargo_metadata> --tests <files.tests> --document <files.open_document>`: a test
    pass's A8.4 open document, written from its begin document, its build and its listing before its run
    (task 12928). It names files only."""

    files: PassFiles
    script: Script = DESCRIBE_PROGRAMS


@dataclass(frozen=True)
class NextestBuild:
    """`timeout <wall> <prio>python3 -I -B <script> --programs … --binaries-metadata … --cargo-metadata … --
    <selector>[ --release][ --features f] --config-file <path>`: a test pass's build of the programs its naming
    wrote, which writes the binaries metadata and cargo metadata its listing and run read; none of the run's
    filter flags reach it."""

    files: PassFiles
    selector: Selector
    release: bool
    features: tuple[str, ...]
    wall: str
    prio: str
    config_file: str
    script: Script = BUILD_PROGRAMS


@dataclass(frozen=True)
class NextestList:
    """`timeout <wall> <prio>cargo nextest list --binaries-metadata … --cargo-metadata …<filter>[ --run-ignored all]
    --message-format json --config-file <path> > <files.tests>`: the tests the run's filter selects among the
    build's programs. It takes the run's filter and --run-ignored, never --no-fail-fast or --test-threads."""

    files: PassFiles
    flags: NextestFlags
    wall: str
    prio: str
    config_file: str


@dataclass(frozen=True)
class NextestRun:
    """`timeout <wall> <prio>cargo nextest run --binaries-metadata … --cargo-metadata …<flags> --config-file <path>
    $(< <files.run_args>)`: the run of the programs the pass's build wrote metadata for. It names nothing to build:
    the build owns the selector, --release and --features, and a Packages pass's packages are package() terms of
    its filter. The words of the run-args file are known only once the build is (PassFiles.run_args)."""

    files: PassFiles
    flags: NextestFlags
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
# What a slot-closed CARGO step runs: a test pass, its build or its listing.
SlotBody = NextestRun | ConfirmRecorded | NextestBuild | NextestList


def _is_guarded_slot_body(command) -> bool:
    """`if test -f <manifest>; then <script> && … && <body>; fi`: a pass's build, listing or run behind its
    crate's guard."""
    match command:
        case Guarded(body=Chain(parts=(*setup, body))):
            return isinstance(body, SlotBody) and all(isinstance(part, Script) for part in setup)
    return False


@dataclass(frozen=True)
class SlotFdClosed:
    """`<body> 9<&-`: a test pass, its build or its listing runs without the semaphore slot's descriptor.

    The body is one of them, bare or behind its crate's guard: a CARGO step
    admits this record, so it must not carry any other command past that check.
    """

    body: "SlotBody | Guarded"

    def __post_init__(self):
        if not (isinstance(self.body, SlotBody) or _is_guarded_slot_body(self.body)):
            raise ValueError(
                "SlotFdClosed: the body is one test pass, its build (NextestBuild) or its listing "
                f"(NextestList), bare or guarded, not {self.body!r}"
            )


def pass_body(command: "Command") -> NextestBuild | NextestList | NextestRun | None:
    """The test pass's build, listing or run `command` carries out, bare, recorded or guarded; None for any other."""
    match command:
        case SlotFdClosed(body=body) | Guarded(body=body):
            return pass_body(body)
        case Chain(parts=(*_, last)):
            return pass_body(last)
        case ConfirmRecorded(run=run):
            return run
        case NextestBuild() | NextestList() | NextestRun():
            return command
    return None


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


@dataclass(frozen=True)
class TestUnitsBegin:
    """Before a pass's build, verify itself asks the test-unit cache which of its programs to build (testunits,
    task 12929). It is no script: the cache's collector lives as long as the session of the process that made
    the first call, and every rendered step has a session of its own."""

    files: PassFiles


@dataclass(frozen=True)
class TestUnitsOpen:
    """Before a pass's run, verify itself tells the test-unit cache what was built (testunits, task 12929). When a
    program was left out that has to run after all, the executor runs the pass's build step (pass_build) again."""

    files: PassFiles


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
    | InfraCheck
    | InfraLeafLoop
    | NameTestPrograms
    | DescribeBegin
    | DescribeOpen
    | NextestRun
    | NextestBuild
    | NextestList
    | ConfirmRecorded
    | SlotFdClosed
    | Marker
    | AttemptStamp
    | SemaphoreAcquire
    | SemaphoreRelease
    | TestUnitsBegin
    | TestUnitsOpen
)

KIND_COMMANDS = MappingProxyType(
    {
        StepKind.CARGO: (Cargo, Guarded, SlotFdClosed),
        StepKind.TOOL: (
            Script, Guarded, NodeProject, VitestRecorded, InfraLeafLoop, NameTestPrograms, DescribeBegin,
            DescribeOpen,
        ),
        StepKind.BUILTIN: (ArtifactAssertion, Marker),
        StepKind.MAIN_SHELL: (NodeLaneStart, NodeLaneJoin),
        StepKind.SENTINEL: (SemaphoreAcquire, SemaphoreRelease, TestUnitsBegin, TestUnitsOpen),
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

# The commands whose step may defer its failure: a test pass, its build or its listing (each a SlotFdClosed), a
# pass's open call, and the node lane's projects and join. No later step depends on a test pass or a node lane step (PRD D10).
# The listing and run after a build do: on a role that does not fail fast a failed build is followed by them,
# and each fails on the build's missing binaries metadata, which build-test-programs.py removes before it
# builds, so neither can run an older build's programs (task 12926). The build defers all the same (task
# 12901), so a debug compile error still lets the release pass run, as it did while the debug build ran inside
# the debug pass. The open call defers with them, since a rebuild it runs is a build (task 12929).
DEFERRING_COMMANDS = (SlotFdClosed, NodeProject, VitestRecorded, NodeLaneJoin, TestUnitsOpen)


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
        if self.counted_by is CountedBy.NEXTEST_JUNIT and isinstance(
            pass_body(self.command), NextestBuild | NextestList
        ):
            raise ValueError(
                f"Step: a step counted by its JUnit report ({CountedBy.NEXTEST_JUNIT.value}) runs tests, and "
                f"a test pass's build or listing runs none (body {self.command.body!r})"
            )
        if self.phase.cargo_bearing != (self.kind is StepKind.CARGO):
            raise ValueError(
                f"Step: a {StepKind.CARGO.value} step carries a cargo-bearing phase and no other "
                f"step does (kind={self.kind.value}, phase={self.phase.value})"
            )
        if self.defers_failure:
            _refuse_command(f"a {self.kind.value} step that defers its failure", DEFERRING_COMMANDS, self.command)


def pass_build(steps: Iterable[Step], files: PassFiles) -> Step:
    """The one step of `steps` that builds the programs of the pass whose files are `files`, its guard included."""
    found = [
        step for step in steps if isinstance(body := pass_body(step.command), NextestBuild) and body.files == files
    ]
    if len(found) != 1:
        raise ValueError(f"pass_build: {len(found)} steps build the {files.pass_name.value} pass, not one")
    return found[0]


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
