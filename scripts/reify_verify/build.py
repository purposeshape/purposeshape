"""build — one gate invocation planned: the stages, in the order the gate runs them (PRD D1, D2).

plan_invocation runs the planning stages and returns either the Plan and the
diagnostics printed on the way there, in stage order, or a refusal: the
lines printed instead and the exit code. It prints nothing itself.
plan_or_refused is the same call with a planning seam that failed turned into
the refusal verify prints, so --print-plan and the executor share one error
path.

Each stage returns its value with the diagnostics it adds, or a Refused, and
plan_invocation joins the diagnostics in stage order:

- start: the load-time checks, run after argv is parsed (a D8 listed
  divergence): the libs the gate sources must exist and the heavy filterset
  must be non-empty; then each timeout knob and the priority, with warnings;
- decide: the scope and the step environment, then the selection, the
  narrowing, the release-sensitive crate list and the release-delta skip,
  each decided for every action, whether or not the plan runs a release pass;
- probe: nextest availability, under the planning env; an absent or broken
  cargo-nextest refuses;
- compose: the plan's inputs (the test region among them, when the plan runs
  the test family over the Rust crates), header and steps. A nextest config
  execute mode generated for the region is removed again if composing fails
  after it.

The steps come from EMITTERS, in the order emitter_order gives the role. Each
emitter declares the gate paths its steps may name, and build_steps refuses a
step whose gate_path its emitter did not declare, so the declarations stay the
complete list --print-gates reads (PRD D12).
"""

import os
import re
import shutil
from collections.abc import Callable, Mapping
from dataclasses import dataclass, replace
from pathlib import Path
from types import MappingProxyType

from reify_verify import (
    bashcall,
    environment,
    knobs,
    narrowing,
    policy,
    releasescope,
    retry,
    scope,
    selection,
    testregion,
)
from reify_verify.bashcall import BashCall, BashExport, PlannerInput
from reify_verify.diagnostics import ERROR, WARNING, error_prefix
from reify_verify.environment import (
    NextestAbsent,
    NextestAvailable,
    NextestBroken,
    ProbeSleepFailed,
    StepEnvironment,
)
from reify_verify.gatepaths import COMPILE_GATE, GUI_CRATE_GUARD, RUN_ALL
from reify_verify.invocation import Action, Invocation
from reify_verify.narrowing import Narrowing
from reify_verify.nextest import PASS_PHASES, NextestConfig, PassSpec
from reify_verify.phase import Phase
from reify_verify.plan import (
    ArtifactAssertion,
    Cargo,
    CountedBy,
    Guarded,
    HeadStamp,
    InfraCheck,
    InfraLeafLoop,
    Launcher,
    NodeLaneJoin,
    NodeLaneStart,
    NodeProject,
    Packages,
    Plan,
    PlanHeader,
    Refused,
    Script,
    Selector,
    Step,
    StepKind,
    TEST_UNIT_RUNNER,
    VITEST_CONFIRM_RECORDER,
    VitestRecorded,
    Workspace,
    unquotable_knob,
)
from reify_verify.policy import (
    ROLE_TABLE,
    InfraTier,
    PrioResolution,
    Profile,
    ResolvedProfile,
    RolePolicy,
    resolve_prio,
    resolve_profile,
    test_build_wall,
    test_list_wall,
    test_wall,
)
from reify_verify.programs import PassFiles
from reify_verify.retry import NO_NEXTEST_SUBSETS
from reify_verify.scope import ScopeDecision
from reify_verify.selection import Selection
from reify_verify.testregion import PassWalls, RegionInputs, TestRegion

GIT_ENV_SCRUB_PREFIX = BashCall("scripts/lib_git_env_scrub.sh", "reify_git_env_scrub_prefix")
HEAVY_FILTER = BashExport("scripts/heavy-test-filter-lib.sh", "REIFY_HEAVY_NEXTEST_FILTER")


@dataclass(frozen=True)
class NotFoundNextTo:
    """A guard that names the missing lib by its repo-relative path."""

    script: str
    exit_code: int = 1

    def line(self, path: str, repo_root: Path) -> str:
        return f"{error_prefix(self.script)}{path} not found next to {self.script}"


@dataclass(frozen=True)
class RequiredLibNotFound:
    """A guard that names the missing lib by its absolute path."""

    script: str
    exit_code: int = 1

    def line(self, path: str, repo_root: Path) -> str:
        return f"{self.script}: required lib not found next to script: {repo_root / path}"


VERIFY_SH = NotFoundNextTo("verify.sh")
RELEASE_SCOPE_LIB = NotFoundNextTo("release-scope-lib.sh", exit_code=2)
LIB_TEST_SEMAPHORE = NotFoundNextTo("lib_test_semaphore.sh")
LIB_SLOT_ACQUIRE = RequiredLibNotFound("lib_slot_acquire.sh")


@dataclass(frozen=True)
class LoadTimeLib(PlannerInput):
    """A file the gate's load needs, and the guard whose line names it missing."""

    path: str
    guard: NotFoundNextTo | RequiredLibNotFound = VERIFY_SH

    @property
    def repo_path(self) -> str:
        return self.path

    def refusal(self, repo_root: Path) -> Refused:
        return Refused((self.guard.line(self.path, repo_root),), self.guard.exit_code)


# Every file the gate's load-time source chain needs, transitive ones included, in the order they are
# checked; the first one missing refuses the run with the line of the guard that finds it.
LOAD_TIME_LIBS = (
    LoadTimeLib("scripts/occt-scope-lib.sh"),
    LoadTimeLib("scripts/release-scope-lib.sh"),
    LoadTimeLib("scripts/affected-crates-lib.sh", RELEASE_SCOPE_LIB),
    LoadTimeLib("scripts/lib_test_semaphore.sh"),
    LoadTimeLib("scripts/lib_slot_acquire.sh", LIB_TEST_SEMAPHORE),
    LoadTimeLib("scripts/lib_clock_stop.sh", LIB_SLOT_ACQUIRE),
    LoadTimeLib("scripts/lib_event_log.sh", LIB_SLOT_ACQUIRE),
    LoadTimeLib("scripts/cpu-admit.sh"),
    LoadTimeLib("scripts/heavy-test-filter-lib.sh"),
    LoadTimeLib("scripts/lib_git_env_scrub.sh"),
)


def load_time_refusal(repo_root: Path) -> Refused | None:
    """The refusal of the first LOAD_TIME_LIBS file missing, as its guard prints it; None when all are there."""
    for lib in LOAD_TIME_LIBS:
        if not os.path.isfile(repo_root / lib.path):
            return lib.refusal(repo_root)
    return None


EMPTY_HEAVY_FILTER = (
    f"{ERROR}{HEAVY_FILTER.name} empty after sourcing {Path(HEAVY_FILTER.lib).name}"
)


@dataclass(frozen=True)
class Planned:
    """The plan, the diagnostics printed on the way to it, and the facts executing it needs
    that the plan's projections do not show: the step environment, the nextest config
    the region names (None: it names none) and the release-delta decision."""

    plan: Plan
    diagnostics: tuple[str, ...]
    step_env: StepEnvironment
    nextest_config: NextestConfig | None
    release_delta_skips: bool


def plan_or_refused(
    invocation: Invocation, env: Mapping[str, str], repo_root: Path
) -> Planned | Refused:
    """plan_invocation, with a planning seam that failed turned into the refusal verify prints."""
    try:
        return plan_invocation(invocation, env, repo_root)
    except bashcall.BashCallError as err:
        return seam_refusal(err)


def seam_refusal(err: bashcall.BashCallError) -> Refused:
    """The refusal verify prints for a planning seam that failed."""
    return Refused((f"{ERROR}{err}",), 1)


def plan_invocation(
    invocation: Invocation, env: Mapping[str, str], repo_root: Path
) -> Planned | Refused:
    action = invocation.action
    if action is None:
        raise ValueError("plan_invocation: an invocation without an action has no plan")
    started = _start(invocation, env, repo_root)
    if isinstance(started, Refused):
        return started
    decided = _decide(invocation, action, started.role_policy, env, repo_root)
    if isinstance(decided, Refused):
        return Refused((*started.diagnostics, *decided.lines), decided.exit_code)
    diagnostics = (*started.diagnostics, *decided.diagnostics)
    unrunnable = _probe(decided.step_env.planning, repo_root)
    if unrunnable is not None:
        return Refused((*diagnostics, *unrunnable.lines), unrunnable.exit_code)
    composed = _compose(invocation, action, started, decided, env, repo_root)
    if isinstance(composed, Refused):
        return Refused((*diagnostics, *composed.lines), composed.exit_code)
    return replace(composed, diagnostics=(*diagnostics, *composed.diagnostics))


@dataclass(frozen=True)
class Started:
    """The gate loaded: its heavy filterset, and the role's walls and priority."""

    role_policy: RolePolicy
    heavy_filter: str
    walls: "Walls"
    prio: PrioResolution
    diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class Decided:
    """What the run covers, decided under the step environment."""

    families: "Families"
    decision: ScopeDecision
    profile: ResolvedProfile
    step_env: StepEnvironment
    selection: Selection
    narrowing: Narrowing
    release_declared: tuple[str, ...]
    release_delta_skips: bool
    diagnostics: tuple[str, ...]


def _start(invocation: Invocation, env: Mapping[str, str], repo_root: Path) -> Started | Refused:
    """The load-time checks, then the timeout knobs and the priority, under the raw env."""
    missing = load_time_refusal(repo_root)
    if missing is not None:
        return missing
    heavy_filter = bashcall.read_export(HEAVY_FILTER, repo_root, env)
    if not heavy_filter:
        return Refused((EMPTY_HEAVY_FILTER,), 1)
    role_policy = ROLE_TABLE[invocation.role]
    walls, wall_warnings = Walls.resolve(role_policy, env)
    prio = resolve_prio(
        role_policy,
        invocation.role.value,
        shutil.which("nice", path=env.get("PATH")) is not None,
        shutil.which("ionice", path=env.get("PATH")) is not None,
    )
    return Started(
        role_policy, heavy_filter, walls, prio, (*wall_warnings, *filter(None, (prio.warning,)))
    )


def _decide(
    invocation: Invocation,
    action: Action,
    role_policy: RolePolicy,
    env: Mapping[str, str],
    repo_root: Path,
) -> Decided | Refused:
    """The scope (MERGE_HEAD and the merge base under the raw env), then everything else under
    the planning env. A refusal keeps the diagnostics printed before it."""
    families = Families.of(action)
    resolved = scope.resolve_scope(invocation, repo_root, env)
    profile = resolve_profile(invocation.role, invocation.profile_arg)
    step_env = environment.build(invocation.role, role_policy, env, repo_root)
    planning = step_env.planning
    decision, gather_warnings = scope.decide_resolved(resolved, repo_root, planning)
    selected, selection_warnings = selection.select_infra(decision, repo_root, planning)
    narrowed, narrowing_warnings = narrowing.narrow(
        decision, invocation.narrow, repo_root, planning
    )
    diagnostics = (
        *resolved.notices,
        # --profile steers only the test family: lint and typecheck ignore it, so a widening
        # that changes nothing they run is not announced.
        *(profile.notices if families.test else ()),
        *step_env.warnings,
        *gather_warnings,
        *selection_warnings,
        *narrowing_warnings,
    )
    declared = releasescope.release_declared(repo_root, planning)
    if isinstance(declared, Refused):
        return Refused((*diagnostics, *declared.lines), declared.exit_code)
    skips, delta_diagnostics = releasescope.decide_release_delta(role_policy, repo_root, planning)
    return Decided(
        families, decision, profile, step_env, selected, narrowed, declared, skips,
        (*diagnostics, *delta_diagnostics),
    )


def _probe(planning: Mapping[str, str], repo_root: Path) -> Refused | None:
    """cargo-nextest must run: an absent or broken one refuses."""
    match verdict := environment.nextest_probe(planning, repo_root):
        case NextestAvailable():
            return None
        case NextestAbsent() | NextestBroken() as unrunnable:
            return Refused((unrunnable.error,), 1)
        case ProbeSleepFailed(result=result) as failed:
            return Refused(result.stderr_lines, failed.exit_code)
        case _:
            raise TypeError(f"_probe: not a NextestProbe: {verdict!r}")


def _compose(
    invocation: Invocation,
    action: Action,
    started: Started,
    decided: Decided,
    env: Mapping[str, str],
    repo_root: Path,
) -> Planned | Refused:
    """The plan; its diagnostics are the warnings composing its steps prints.

    The test region refuses an unrenderable knob value, and execute mode
    refuses when the nextest config cannot be generated. Once the region holds
    a generated config, any failure composing the rest removes the file: no
    plan will name it, so no executor will.
    """
    planning = decided.step_env.planning
    families, role_policy = decided.families, started.role_policy
    arm = VitestArm.of(families, decided.narrowing, planning, role_policy, env)
    if isinstance(arm, Refused):
        return arm
    vitest, vitest_warnings = arm
    header = PlanHeader(
        action=action,
        profile_selection=decided.profile.selection,
        profile_widened=decided.profile.widened,
        scope=decided.decision.mode,
        include_infra=invocation.include_infra,
        role=invocation.role,
    )
    region = None
    if _has_test_region(families, decided.decision):
        region = testregion.resolve(_region_inputs(invocation, header, started, decided, env, repo_root))
        if isinstance(region, Refused):
            return Refused((*vitest_warnings, *region.lines), region.exit_code)
    try:
        plan = _assemble(invocation, header, started, decided, vitest, region, repo_root)
    except BaseException:
        if region is not None:
            region.discard_config()
        raise
    return Planned(
        plan,
        (*vitest_warnings, *(region.diagnostics if region else ())),
        decided.step_env,
        region.runner.config if region else None,
        decided.release_delta_skips,
    )


def _assemble(
    invocation: Invocation,
    header: PlanHeader,
    started: Started,
    decided: Decided,
    vitest: "VitestArm | None",
    region: TestRegion | None,
    repo_root: Path,
) -> Plan:
    """The plan's inputs, retry marker and steps around the region already resolved."""
    planning = decided.step_env.planning
    families, role_policy = decided.families, started.role_policy
    node_lane = NodeLane.compose(families, decided.decision, vitest)
    infra_suite_active = knobs.resolve(knobs.INFRA_SUITE_ACTIVE, planning).value
    infra_tier = _infra_tier(role_policy, decided.decision)
    runs_selective = _runs_selective_infra(
        families, infra_tier, decided.selection, infra_suite_active
    )
    inputs = PlanInputs(
        families=families,
        include_infra=invocation.include_infra,
        decision=decided.decision,
        narrowing=decided.narrowing,
        selection=decided.selection,
        role_policy=role_policy,
        cargo_prio=started.prio.prefix,
        walls=started.walls,
        heavy_filter=started.heavy_filter,
        node_lane=node_lane,
        infra_suite_active=infra_suite_active,
        git_env_scrub_prefix=_git_env_scrub_prefix(repo_root, planning) if runs_selective else None,
        test_region=region,
        caller_names_mesh_worker=caller_names_mesh_worker(planning),
    )
    return Plan(
        retry_marker=retry.marker(
            region.retry_applied if region else NO_NEXTEST_SUBSETS,
            node_lane.gui_specs_applied if node_lane else 0,
            planning,
            repo_root,
        ),
        header=header,
        selective_infra_note=invocation.include_infra
        and infra_tier is InfraTier.SELECTIVE,
        scope=decided.decision,
        narrowing=decided.narrowing,
        heavy_partition=region.heavy_header if region else None,
        environment=decided.step_env.lines,
        steps=build_steps(inputs),
    )


def caller_names_mesh_worker(planning: Mapping[str, str]) -> bool:
    """Whether the caller's environment already names the mesh worker the tests spawn (an empty
    value names none, as gen-nextest-config.sh reads it)."""
    return bool(planning.get(MESH_WORKER_ENV))


def _has_test_region(families: "Families", decision: ScopeDecision) -> bool:
    """Whether the plan has a test region: the test family over the Rust crates."""
    return families.test and decision.run_rust


def _selector(narrowed: Narrowing) -> Selector:
    """The narrowed packages, or the workspace when the run does not narrow."""
    return Packages(narrowed.packages) if narrowed.packages else Workspace()


def _region_inputs(
    invocation: Invocation,
    header: PlanHeader,
    started: Started,
    decided: Decided,
    env: Mapping[str, str],
    repo_root: Path,
) -> RegionInputs:
    walls, narrowed = started.walls, decided.narrowing
    return RegionInputs(
        role_policy=started.role_policy,
        profiles=header.profiles,
        debug_selector=_selector(narrowed),
        release_declared=decided.release_declared,
        release_delta_skips=decided.release_delta_skips,
        reaches_gui=narrowing.closure_reaches_reify_gui(decided.decision.mode, narrowed.closure),
        walls=PassWalls(
            profile=walls.test,
            build=walls.build,
            gui_feature=walls.gui_feature_test,
            gui_feature_build=walls.gui_feature_build,
            list=walls.list,
        ),
        prio=started.prio.prefix,
        test_threads=invocation.test_threads,
        heavy_filter=started.heavy_filter,
        executing=invocation.plan_format is None,
        raw_env=env,
        planning_env=decided.step_env.planning,
        repo_root=repo_root,
    )


def _git_env_scrub_prefix(repo_root: Path, env: Mapping[str, str]) -> str:
    """The `env -u …` prefix lib_git_env_scrub.sh's reify_git_env_scrub_prefix prints, without its trailing newlines."""
    return bashcall.run(GIT_ENV_SCRUB_PREFIX, (), repo_root, env).stdout.rstrip("\n")


@dataclass(frozen=True)
class Families:
    """The check families an action runs: test, lint and typecheck."""

    test: bool
    lint: bool
    typecheck: bool

    @classmethod
    def of(cls, action: Action) -> "Families":
        return cls(
            test=action in (Action.TEST, Action.ALL),
            lint=action in (Action.LINT, Action.ALL),
            typecheck=action in (Action.TYPECHECK, Action.ALL),
        )


@dataclass(frozen=True)
class Walls:
    """The outer `timeout` of each step: each profile's test wall (its run) and build wall keyed by
    Profile, then one per other knob: the gui-feature pass's run and build, and every pass's listing."""

    test: Mapping[Profile, str]
    build: Mapping[Profile, str]
    prebuild: str
    clippy: str
    gui_feature_test: str
    check: str
    gui_feature_build: str
    list: str

    @classmethod
    def resolve(cls, role_policy: RolePolicy, env: Mapping[str, str]) -> tuple["Walls", tuple[str, ...]]:
        """The walls, and one warning per malformed knob: each profile's test wall in Profile order,
        then each profile's build wall, then prebuild, clippy, gui-feature test, check, gui-feature
        build and list.

        Each test and build wall falls back to the role's test_wall_default, so
        offline warns once for a malformed release knob (a D8 listed divergence).
        """
        tests = {profile: test_wall(role_policy, profile, env) for profile in Profile}
        builds = {profile: test_build_wall(role_policy, profile, env) for profile in Profile}
        others = {
            "prebuild": knobs.resolve(knobs.PREBUILD_TIMEOUT, env),
            "clippy": knobs.resolve(knobs.CLIPPY_TIMEOUT, env),
            "gui_feature_test": knobs.resolve(knobs.GUI_FEATURE_TEST_TIMEOUT, env),
            "check": knobs.resolve(knobs.CHECK_TIMEOUT, env),
            "gui_feature_build": knobs.resolve(knobs.GUI_FEATURE_TEST_BUILD_TIMEOUT, env),
            "list": test_list_wall(env),
        }
        walls = cls(
            test=MappingProxyType({profile: wall.value for profile, wall in tests.items()}),
            build=MappingProxyType({profile: wall.value for profile, wall in builds.items()}),
            **{name: resolution.value for name, resolution in others.items()},
        )
        resolutions = (*tests.values(), *builds.values(), *others.values())
        return walls, tuple(r.warning for r in resolutions if r.warning)


GUI_VITEST_RUN = "scripts/gui-vitest-run.sh"
SIDECAR_VITEST_RUN = "npm test"
VITEST_SPEC_CHARS = re.compile(r"[A-Za-z0-9._/ -]+", re.ASCII)
GUI_SPECS_REJECTED = (
    f"{WARNING}{knobs.GUI_RETRY_SPECS.name} contains characters outside "
    "[A-Za-z0-9._/ -] or a token beginning with '-'; ignoring the subset and running the full gui suite"
)


@dataclass(frozen=True)
class VitestRecording:
    """Where a recording gui vitest step's reporter streams its events, and where its record goes."""

    events: str
    record: str

    @classmethod
    def resolve(cls, raw_env: Mapping[str, str]) -> "VitestRecording | Refused":
        """The two paths, read at load from the raw env; one the recorder's quotes cannot hold refuses
        the plan."""
        events = str(knobs.resolve(knobs.CONFIRM_EVENTS_GUI, raw_env).value)
        record = str(knobs.resolve(knobs.CONFIRM_RECORD_GUI, raw_env).value)
        refused = unquotable_knob(
            ((knobs.CONFIRM_EVENTS_GUI.name, events), (knobs.CONFIRM_RECORD_GUI.name, record)),
            VitestRecorded.PATH_QUOTE,
        )
        return refused if refused is not None else cls(events, record)


@dataclass(frozen=True)
class VitestArm:
    """The gui project's vitest run: the validated retry specs verbatim, or "" for the full suite; and,
    in a role that records for --confirm-failed, where the run records its failures."""

    specs: str
    recording: VitestRecording | None = None

    @property
    def spec_count(self) -> int:
        return len(self.specs.split())

    @property
    def command(self) -> str:
        return f"../{GUI_VITEST_RUN} {self.specs}" if self.specs else f"../{GUI_VITEST_RUN}"

    @classmethod
    def of(
        cls,
        families: Families,
        narrowed: Narrowing,
        env: Mapping[str, str],
        role_policy: RolePolicy,
        raw_env: Mapping[str, str],
    ) -> "tuple[VitestArm | None, tuple[str, ...]] | Refused":
        """The test side's arm when the node lane runs vitest, and the warning a rejected spec list prints;
        or the refusal of a recording path the recorder's quotes cannot hold.

        The specs reach a `bash -c '…'` string raw, so they must hold only
        path characters, and no token may read as an option. The recording
        paths are read only when the role records for --confirm-failed.
        """
        if not (families.test and narrowed.run_gui_vitest):
            return None, ()
        specs = knobs.resolve(knobs.GUI_RETRY_SPECS, env).value
        warnings: tuple[str, ...] = ()
        if specs and not (
            VITEST_SPEC_CHARS.fullmatch(specs) and not any(token.startswith("-") for token in specs.split())
        ):
            specs, warnings = "", (GUI_SPECS_REJECTED,)
        recording = None
        if role_policy.records_confirm_manifest:
            recording = VitestRecording.resolve(raw_env)
            if isinstance(recording, Refused):
                return Refused((*warnings, *recording.lines), recording.exit_code)
        return cls(specs, recording), warnings


@dataclass(frozen=True)
class NodeLane:
    """The gui, sidecar and tree-sitter node projects, composed once per plan.

    When the lane runs vitest, the gui and the sidecar project each run their
    own suite. The VitestArm's specs and recording are the gui project's
    alone: the sidecar suite always runs in full, and only the gui project is
    VitestRecorded when its run records for --confirm-failed.
    """

    gui: NodeProject | VitestRecorded
    sidecar: NodeProject
    tree_sitter: NodeProject
    vitest: VitestArm | None

    @property
    def projects(self) -> tuple[NodeProject | VitestRecorded, ...]:
        return (self.gui, self.sidecar, self.tree_sitter)

    @property
    def gui_specs_applied(self) -> int:
        """The validated retry spec count the retry marker reports as gui=."""
        return self.vitest.spec_count if self.vitest else 0

    @property
    def gui_gate_path(self) -> str | None:
        return GUI_VITEST_RUN if self.vitest else None

    @property
    def counted_by(self) -> CountedBy | None:
        """How a step holding a vitest project (the gui, the sidecar) counts its tests: it runs
        them exactly when the lane runs vitest."""
        return CountedBy.VITEST_REPORT if self.vitest else None

    @classmethod
    def compose(
        cls, families: Families, decision: ScopeDecision, vitest: VitestArm | None
    ) -> "NodeLane | None":
        if not (decision.run_gui and (families.test or families.lint)):
            return None
        gui_vitest = (vitest.command,) if vitest else ()
        sidecar_vitest = (SIDECAR_VITEST_RUN,) if vitest else ()
        gui: NodeProject | VitestRecorded = NodeProject(
            "-d", "gui", "gui", 15, ("npm ci", "npm run typecheck", *gui_vitest)
        )
        if vitest and vitest.recording:
            gui = VitestRecorded(gui, vitest.recording.events, vitest.recording.record)
        return cls(
            gui=gui,
            sidecar=NodeProject(
                "-f", "gui/sidecar/package-lock.json", "gui/sidecar", 15,
                ("npm ci", "npm run typecheck", "npm run typecheck:test", *sidecar_vitest),
            ),
            tree_sitter=NodeProject(
                "-f", "tree-sitter-reify/package-lock.json", "tree-sitter-reify", 10, ("npm ci",),
            ),
            vitest=vitest,
        )


def _infra_tier(role_policy: RolePolicy, decision: ScopeDecision) -> InfraTier:
    """The role's infra tier; a narrow merge gate runs the SELECTIVE tier whatever its role's."""
    return InfraTier.SELECTIVE if decision.narrow_merge_gate else role_policy.infra_tier


def _runs_selective_infra(
    families: Families, infra_tier: InfraTier, selection: Selection, infra_suite_active: bool
) -> bool:
    """A SELECTIVE run's test side runs its selected leaves, unless the infra suite is running."""
    return (
        infra_tier is InfraTier.SELECTIVE
        and families.test
        and bool(selection.leaves)
        and not infra_suite_active
    )


@dataclass(frozen=True)
class PlanInputs:
    """Everything the emitters read, already resolved: a plan's steps are a function of it.

    git_env_scrub_prefix is the `env -u …` text lib_git_env_scrub.sh's
    reify_git_env_scrub_prefix prints, held exactly when selective infra runs:
    only then is the lib asked for it.
    """

    families: Families
    include_infra: bool
    decision: ScopeDecision
    narrowing: Narrowing
    selection: Selection
    role_policy: RolePolicy
    cargo_prio: str
    walls: Walls
    heavy_filter: str
    node_lane: NodeLane | None
    infra_suite_active: bool
    git_env_scrub_prefix: str | None
    test_region: TestRegion | None
    caller_names_mesh_worker: bool

    def __post_init__(self):
        runs = _runs_selective_infra(
            self.families, self.infra_tier, self.selection, self.infra_suite_active
        )
        if runs != (self.git_env_scrub_prefix is not None):
            raise ValueError(
                "PlanInputs: the git-env scrub prefix is held exactly when selective infra runs "
                f"(runs={runs}, git_env_scrub_prefix={self.git_env_scrub_prefix!r})"
            )
        has_region = _has_test_region(self.families, self.decision)
        if has_region != (self.test_region is not None):
            held = "None" if self.test_region is None else "a TestRegion"
            plan = "has a test region" if has_region else "has no test region"
            raise ValueError(
                "PlanInputs: a test region is held exactly when the plan runs the test family "
                f"over RUN_RUST (the plan {plan}; test_region={held})"
            )

    @property
    def selector(self) -> Selector:
        return _selector(self.narrowing)

    @property
    def infra_tier(self) -> InfraTier:
        return _infra_tier(self.role_policy, self.decision)

    def static_infra(self, checks: tuple[tuple[str, str], ...]) -> tuple[tuple[str, str], ...]:
        """The static infra scripts of `checks` the run plans: all of them over the Rust crates; in a
        narrow merge gate, only the Rust-comment readers its delta selects."""
        if self.decision.narrow_merge_gate:
            if not selection.reads_rust_comments(self.decision):
                return ()
            return tuple(check for check in checks if check[0] in selection.RUST_COMMENT_STATIC_CHECKS)
        return checks if self.decision.run_rust else ()

    @property
    def lints_rust(self) -> bool:
        return self.families.lint and self.decision.run_rust

    @property
    def node_lane_defers_failure(self) -> bool:
        """A role that does not fail fast defers each node-lane step's red. Node-lane steps only:
        the test passes take theirs from testregion's runner (TestRunner.no_fail_fast), derived
        from the same role_policy.fail_fast."""
        return not self.role_policy.fail_fast


@dataclass(frozen=True)
class Emitter:
    name: str
    gate_paths: tuple[str, ...]
    emit: Callable[[PlanInputs], tuple[Step, ...]]


def _tool(phase: Phase, command, gate_path=None, guard_file=None, counted_by=None, defers_failure=False) -> Step:
    return Step(
        StepKind.TOOL, phase, command, gate_path, guard_file, defers_failure=defers_failure, counted_by=counted_by
    )


STATIC_GATES = (
    Script("scripts/check-infra-classification-manifest.sh"),
    Script("scripts/harness_layout.py", ("check-registration",), launcher=Launcher.PYTHON),
    Script("scripts/check-manifold-deps.sh"),
    Script("scripts/tree-sitter-generate.sh"),
    # A second producer of the placeholder: GUI_CRATE_GUARD.around runs this setup again in front of each gui
    # cargo pass. Keep the two in step when the placeholder's preconditions change.
    GUI_CRATE_GUARD.setup,
    Script("scripts/tree-sitter-freshness.sh", ("ensure",)),
)
FRESHNESS_CHECK = Script("scripts/tree-sitter-freshness.sh", ("check",))
DEP_INFO_CHECK = Script("scripts/harness_layout.py", ("check-dep-info",), launcher=Launcher.PYTHON)
LEXER_MODULE = "scripts/rust_lexed_source.py"
TEST_INFRA_CHECKS = (("tests/sync_comments_test.sh", "10m"),)
LINT_INFRA_CHECKS = (
    ("scripts/test_pm_standardization.sh", "10m"),
    ("scripts/check_event_inventory.sh", "5m"),
    ("scripts/check-nan-safe-ordering.sh", "5m"),
    ("scripts/check-compute-trampoline-registration.sh", "5m"),
)
_STATIC_INFRA_PATHS = frozenset(path for path, _ in (*TEST_INFRA_CHECKS, *LINT_INFRA_CHECKS))
_UNPLANNED_STATIC_CHECKS = tuple(
    check for check in selection.RUST_COMMENT_STATIC_CHECKS if check not in _STATIC_INFRA_PATHS
)
if _UNPLANNED_STATIC_CHECKS:
    raise ValueError(
        f"selection.RUST_COMMENT_STATIC_CHECKS names {_UNPLANNED_STATIC_CHECKS}, which neither "
        "TEST_INFRA_CHECKS nor LINT_INFRA_CHECKS plans"
    )
AUDIT_PACKAGE = "reify-audit"
RELEASE_PREBUILDS = (AUDIT_PACKAGE, "reify-cli")
AUDIT_MANIFEST = "crates/reify-audit/Cargo.toml"
AUDIT_BINARY_MISSING = ArtifactAssertion(
    AUDIT_MANIFEST,
    "target/release/reify-audit",
    "ERROR(#4624): reify-audit binary missing after pre-build step — PTODO gate will silently SKIP; "
    "restore the pre-step above or remove this check deliberately",
)
CLI_BINARY = "target/release/reify"
CLI_BINARY_STAMP = HeadStamp("target/.reify-bin-sha")
MESH_WORKER_PACKAGE = "reify-mesh-worker"
MESH_WORKER_MANIFEST = "crates/reify-mesh-worker/Cargo.toml"
MESH_WORKER_FEATURES = ("fault-injection",)
MESH_WORKER_ENV = "REIFY_MESH_WORKER"
RUN_ALL_POOL_ENV = (
    ("REIFY_AUDIT_NO_COLD_BUILD", "1"),
    ("REIFY_RUN_ALL_EXCLUDE_HOST_INFRA", "1"),
    ("REIFY_RUN_ALL_CONTENT_SKIP", "1"),
)
RUN_ALL_POOL_WALL = "60m"
INFRA_LEAF_UNSET = ("REIFY_VERIFY_EVENT_LOG",)


def _static_gates(inputs: PlanInputs) -> tuple[Step, ...]:
    if not inputs.decision.run_rust:
        return ()
    return tuple(_tool(Phase.PREFLIGHT, gate, gate.path) for gate in STATIC_GATES)


def _compile_gate(inputs: PlanInputs) -> tuple[Step, ...]:
    if not (inputs.decision.run_rust and (inputs.families.lint or inputs.families.typecheck)):
        return ()
    return (_tool(Phase.COMPILE_GATE, COMPILE_GATE, COMPILE_GATE.path),)


def _cargo_check(inputs: PlanInputs) -> tuple[Step, ...]:
    families = inputs.families
    if not (families.typecheck and not families.lint and inputs.decision.run_rust):
        return ()
    check = Cargo("check", inputs.selector, ("--tests",), inputs.walls.check, inputs.cargo_prio)
    return (Step(StepKind.CARGO, Phase.CARGO_CHECK, check, None, None),)


def _node_lane_start(inputs: PlanInputs) -> tuple[Step, ...]:
    lane = inputs.node_lane
    if not (inputs.lints_rust and lane):
        return ()
    start = NodeLaneStart(lane.projects)
    return (
        Step(
            StepKind.MAIN_SHELL, Phase.GUI_NODE_LAUNCH, start, lane.gui_gate_path, None,
            counted_by=lane.counted_by,
        ),
    )


def _clippy(inputs: PlanInputs) -> tuple[Step, ...]:
    if not inputs.lints_rust:
        return ()
    clippy = Cargo(
        "clippy", inputs.selector, ("--all-targets", "--", "-D", "warnings"),
        inputs.walls.clippy, inputs.cargo_prio,
    )
    return (Step(StepKind.CARGO, Phase.CLIPPY, clippy, None, None),)


def _gui_feature_check(inputs: PlanInputs) -> tuple[Step, ...]:
    if not inputs.lints_rust:
        return ()
    clippy = Cargo(
        "clippy", Packages((narrowing.GUI_CRATE,)), ("--features", "gui", "--all-targets", "--", "-D", "warnings"),
        inputs.walls.clippy, inputs.cargo_prio,
    )
    guard = GUI_CRATE_GUARD
    return (
        Step(
            StepKind.CARGO, Phase.GUI_FEATURE_CHECK, guard.around(clippy), guard.setup.path,
            guard.manifest,
        ),
    )


def _node_lane_join(inputs: PlanInputs) -> tuple[Step, ...]:
    if not (inputs.lints_rust and inputs.node_lane):
        return ()
    return (
        Step(
            StepKind.MAIN_SHELL, Phase.GUI_NODE_JOIN, NodeLaneJoin(), None, None,
            defers_failure=inputs.node_lane_defers_failure,
        ),
    )


def _node_lane_plain(inputs: PlanInputs) -> tuple[Step, ...]:
    """Without a clippy pass to overlap, the node projects run in the foreground, one step each."""
    lane = inputs.node_lane
    if lane is None or inputs.lints_rust:
        return ()
    defers = inputs.node_lane_defers_failure
    return (
        _tool(Phase.GUI_NODE, lane.gui, lane.gui_gate_path, counted_by=lane.counted_by, defers_failure=defers),
        _tool(Phase.GUI_NODE, lane.sidecar, counted_by=lane.counted_by, defers_failure=defers),
        _tool(Phase.GUI_NODE, lane.tree_sitter, defers_failure=defers),
    )


def _infra_check_gates(checks) -> tuple[str, ...]:
    """The gate paths of static `checks`: their scripts, and the runner that starts each."""
    return (*(path for path, _ in checks), TEST_UNIT_RUNNER.path)


def _infra_checks(checks, counted_by: CountedBy | None) -> tuple[Step, ...]:
    return tuple(
        _tool(
            Phase.INFRA_STATIC,
            Guarded(
                "-f", path, InfraCheck(Script(path, launcher=Launcher.BASH), wall),
                f"WARNING: {Path(path).name} not found, skipping",
            ),
            path,
            path,
            counted_by,
        )
        for path, wall in checks
    )


def _test_infra_checks(inputs: PlanInputs) -> tuple[Step, ...]:
    if not (inputs.include_infra and inputs.families.test):
        return ()
    return _infra_checks(inputs.static_infra(TEST_INFRA_CHECKS), CountedBy.INFRA_SCRIPT)


def _lint_infra_checks(inputs: PlanInputs) -> tuple[Step, ...]:
    if not (inputs.include_infra and inputs.families.lint):
        return ()
    return _infra_checks(inputs.static_infra(LINT_INFRA_CHECKS), None)


def _release_prebuild(inputs: PlanInputs, package: str) -> Step:
    manifest = f"crates/{package}/Cargo.toml"
    build = Cargo(
        "build", Packages((package,)), (), inputs.walls.prebuild, inputs.cargo_prio,
        release=True, stderr_to_stdout=True,
    )
    return Step(StepKind.CARGO, Phase.RELEASE_PREBUILD, Guarded("-f", manifest, build), None, manifest)


def _infra_pool(inputs: PlanInputs) -> tuple[Step, ...]:
    """The wholesale run_all.sh pool, after release pre-builds of the binaries its members drive."""
    if not (
        inputs.infra_tier is InfraTier.WHOLESALE
        and inputs.decision.run_rust
        and inputs.families.test
        and not inputs.infra_suite_active
    ):
        return ()
    audit, cli = (_release_prebuild(inputs, package) for package in RELEASE_PREBUILDS)
    run_all = Script(
        RUN_ALL.path, wall=RUN_ALL_POOL_WALL, launcher=Launcher.BASH, env=RUN_ALL_POOL_ENV,
        stderr_to_stdout=True,
    )
    return (
        audit,
        Step(StepKind.BUILTIN, Phase.BOOKKEEPING, AUDIT_BINARY_MISSING, None, AUDIT_MANIFEST),
        cli,
        _tool(Phase.BOOKKEEPING, Guarded("-f", CLI_BINARY, CLI_BINARY_STAMP), guard_file=CLI_BINARY),
        _tool(
            Phase.INFRA_POOL, Guarded("-f", RUN_ALL.path, run_all), RUN_ALL.path, RUN_ALL.path,
            CountedBy.RUN_ALL_EVENTS,
        ),
    )


def _narrow_audit_prebuild(inputs: PlanInputs) -> tuple[Step, ...]:
    """A narrow merge gate's Rust-comment leaves drive reify-audit (PTODO with its ratchet required,
    PLINECITE), so it is pre-built under the prebuild wall, as the wholesale pool does, and never built
    cold inside a leaf's INFRA_LEAF_WALL."""
    if inputs.git_env_scrub_prefix is None or not selection.reads_rust_comments(inputs.decision):
        return ()
    return (
        _release_prebuild(inputs, AUDIT_PACKAGE),
        Step(StepKind.BUILTIN, Phase.BOOKKEEPING, AUDIT_BINARY_MISSING, None, AUDIT_MANIFEST),
    )


def _selective_infra(inputs: PlanInputs) -> tuple[Step, ...]:
    """One loop per selected leaf glob, each member under the git-env scrub.

    PlanInputs holds the scrub prefix exactly when selective infra runs.
    """
    scrub_prefix = inputs.git_env_scrub_prefix
    if scrub_prefix is None:
        return ()
    return tuple(
        _tool(
            Phase.INFRA_SELECTIVE,
            InfraLeafLoop(leaf.glob, leaf.env, leaf.wall, scrub_prefix, INFRA_LEAF_UNSET),
            counted_by=CountedBy.INFRA_LEAF_GLOB,
        )
        for leaf in inputs.selection.leaves
    )


def dep_info_check_step(debug_spec: PassSpec, check: Script) -> Step:
    """The harness dep-info check step `check` over `debug_spec`'s build, refused unless it is safe.

    policy.refuse_partial_dep_info_check is the rule's one home: a check over
    a debug pass that does not cover the workspace must name that pass's
    left-out file. The refusal reads `check`'s own words for that, so it
    guards the step it returns: `--left-out` followed by any other path names
    none.
    """
    left_out = PassFiles(PASS_PHASES[(debug_spec.kind, debug_spec.profile)].name).left_out
    args = check.args
    names_left_out = any(word == "--left-out" and value == left_out for word, value in zip(args, args[1:]))
    policy.refuse_partial_dep_info_check(
        "the test region's harness dep-info check", isinstance(debug_spec.selector, Workspace), names_left_out
    )
    return _tool(Phase.POSTFLIGHT, check, check.path)


def _dep_info_check(inputs: PlanInputs, debug_spec: PassSpec) -> tuple[Step, ...]:
    """The harness dep-info check, right after the role's debug build and before anything lists or runs
    what it built (task 12926): it skips exactly the programs the debug pass's naming left out."""
    if not inputs.role_policy.harness_dep_info_check:
        return ()
    left_out = PassFiles(PASS_PHASES[(debug_spec.kind, debug_spec.profile)].name).left_out
    check = replace(DEP_INFO_CHECK, args=(*DEP_INFO_CHECK.args, "--left-out", left_out))
    return (dep_info_check_step(debug_spec, check),)


def _mesh_worker_prebuild(inputs: PlanInputs) -> tuple[Step, ...]:
    """Builds the worker the tests spawn, with its faults, in the debug profile for every pass."""
    if inputs.test_region is None or inputs.caller_names_mesh_worker:
        return ()
    build = Cargo(
        "build", Packages((MESH_WORKER_PACKAGE,)), ("--features", ",".join(MESH_WORKER_FEATURES)),
        inputs.walls.prebuild, inputs.cargo_prio, stderr_to_stdout=True,
    )
    return (
        Step(
            StepKind.CARGO, Phase.MESH_WORKER_PREBUILD, Guarded("-f", MESH_WORKER_MANIFEST, build), None,
            MESH_WORKER_MANIFEST,
        ),
    )


def _test_region(inputs: PlanInputs) -> tuple[Step, ...]:
    """The nextest passes and their semaphore region; PlanInputs holds one exactly when the plan has it."""
    region = inputs.test_region
    if region is None:
        return ()
    debug = [spec for spec in region.passes if isinstance(spec, PassSpec) and spec.profile is Profile.DEBUG]
    after = () if not debug else _dep_info_check(inputs, debug[0])
    return testregion.steps(region, after_debug_build=after)


def _freshness_check(inputs: PlanInputs) -> tuple[Step, ...]:
    families = inputs.families
    if not (inputs.decision.run_rust and (families.lint or families.typecheck or families.test)):
        return ()
    return (_tool(Phase.POSTFLIGHT, FRESHNESS_CHECK, FRESHNESS_CHECK.path),)


PREFLIGHT_EMITTERS = (
    Emitter("static gates", tuple(gate.path for gate in STATIC_GATES), _static_gates),
)
CHECK_EMITTERS = (
    Emitter("compile gate", (COMPILE_GATE.path,), _compile_gate),
    Emitter("cargo check", (), _cargo_check),
    Emitter("node lane start", (GUI_VITEST_RUN, VITEST_CONFIRM_RECORDER), _node_lane_start),
    Emitter("clippy", (), _clippy),
    Emitter("gui feature check", (GUI_CRATE_GUARD.setup.path,), _gui_feature_check),
    Emitter("node lane join", (), _node_lane_join),
    Emitter("node lane, plain", (GUI_VITEST_RUN, VITEST_CONFIRM_RECORDER), _node_lane_plain),
    Emitter("test infra checks", _infra_check_gates(TEST_INFRA_CHECKS), _test_infra_checks),
    Emitter("lint infra checks", _infra_check_gates(LINT_INFRA_CHECKS), _lint_infra_checks),
    Emitter("infra pool", (RUN_ALL.path,), _infra_pool),
    Emitter("narrow audit prebuild", (), _narrow_audit_prebuild),
    Emitter("selective infra", (TEST_UNIT_RUNNER.path,), _selective_infra),
)
TEST_REGION_EMITTERS = (
    Emitter("mesh worker prebuild", (), _mesh_worker_prebuild),
    Emitter("test region", (*testregion.GATE_PATHS, DEP_INFO_CHECK.path, LEXER_MODULE), _test_region),
)
POSTFLIGHT_EMITTERS = (
    Emitter("freshness check", (FRESHNESS_CHECK.path,), _freshness_check),
)
EMITTERS = (*PREFLIGHT_EMITTERS, *CHECK_EMITTERS, *TEST_REGION_EMITTERS, *POSTFLIGHT_EMITTERS)
# Why: docs/notes/verify-pipeline-design.md, "A background run takes its release pass first".
RELEASE_FIRST_EMITTERS = (*PREFLIGHT_EMITTERS, *TEST_REGION_EMITTERS, *CHECK_EMITTERS, *POSTFLIGHT_EMITTERS)


def emitter_order(role_policy: RolePolicy) -> tuple[Emitter, ...]:
    """Every emitter, in the order the role's plan runs them: the test region ahead of the checks in a
    release_first role, after them in any other."""
    return RELEASE_FIRST_EMITTERS if role_policy.release_first else EMITTERS


def build_steps(inputs: PlanInputs, emitters: tuple[Emitter, ...] | None = None) -> tuple[Step, ...]:
    """The steps of `emitters`, by default the inputs' role's emitter_order."""
    steps: list[Step] = []
    for emitter in emitter_order(inputs.role_policy) if emitters is None else emitters:
        for step in emitter.emit(inputs):
            if step.gate_path is not None and step.gate_path not in emitter.gate_paths:
                raise ValueError(
                    f"emitter {emitter.name!r} produced a step on gate path {step.gate_path!r}, "
                    f"which it does not declare (declared: {emitter.gate_paths})"
                )
            steps.append(step)
    return tuple(steps)
