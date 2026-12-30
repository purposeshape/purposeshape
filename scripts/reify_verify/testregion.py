"""testregion — the test region's inputs, resolved once per plan, and its steps in run order (PRD D1, D2).

A plan has a test region when it runs the test family over the Rust crates.
resolve takes the plan-level facts build has already resolved, as one
RegionInputs, and reads every knob the region needs at its tier: the raw env
for what is read at load, the planning env for what is read while planning.
steps is a pure function of the TestRegion it returns.

A release pass the run skips (RegionInputs.release_delta_skips) is the
RELEASE_SKIP_MARKER line in its place.

policy.pass_order gives the order of the profile passes. steps places each
pass's steps (nextest.emit_steps: naming, describe begin, build, listing,
describe open, run) in that order inside the semaphore region, the gui-feature
pass last, and a caller's after_debug_build steps right after the debug profile
pass's build, found by its build phase (PASS_PHASES), before anything lists or
runs what it built (task 12926), and nowhere when the region has no debug pass.

On a failed_only retry the region also decides, through retry, whether each
nextest profile pass narrows to its subset, and collects the lines each
refusal prints.
"""

from collections.abc import Mapping
from dataclasses import dataclass, replace
from pathlib import Path
from types import MappingProxyType

from reify_verify import knobs, retry
from reify_verify.gatepaths import COMPILE_GATE, GUI_CRATE_GUARD, VERIFY_SH
from reify_verify.narrowing import GUI_CRATE
from reify_verify.nextest import (
    PASS_PHASES,
    ConfirmRecording,
    PassKind,
    PassSpec,
    TestRunner,
    emit_steps,
    nextest_config_path,
)
from reify_verify.phase import Phase
from reify_verify.plan import (
    BUILD_PROGRAMS,
    CONFIRM_RECORDER,
    DESCRIBE_PROGRAMS,
    NAME_PROGRAMS,
    AttemptStamp,
    Guarded,
    Marker,
    Packages,
    Refused,
    Script,
    Selector,
    SemaphoreAcquire,
    SemaphoreRelease,
    Step,
    StepKind,
    Workspace,
    unquotable_knob,
)
from reify_verify.policy import HeavyPartition, Profile, ReleaseSelector, RolePolicy, heavy_partition, pass_order
from reify_verify.retry import NO_NEXTEST_SUBSETS, NextestSubsetsApplied

RELEASE_SKIP_MARKER = Marker("RELEASE-PASS: skipped (delta-clean)")
PSI_GATE = Script(VERIFY_SH, ("psi-gate",))
GUI_FEATURES = ("gui",)
ATTEMPT_STAMP_DIR = "target"
GATE_PATHS = (
    VERIFY_SH, CONFIRM_RECORDER, GUI_CRATE_GUARD.setup.path, NAME_PROGRAMS.path, DESCRIBE_PROGRAMS.path,
    BUILD_PROGRAMS.path,
)

PSI_GATE_ANNOTATION = (
    "# PSI gate: contended wait emits @@REIFY_CLOCK_STOP@@/HEARTBEAT/START@@ markers (reason=psi_pressure);",
    "#   the clock-stop span is excluded from verify_command_timeout_secs by dark_factory:1916 (task 4838).",
)
REGION_BEGINS = (
    "# >>> test-run semaphore: ACQUIRE held slot — clock-stop region BEGINS "
    "(TEST-EXECUTION gated, held in verify.sh)",
    "#     A contended wait emits @@REIFY_CLOCK_STOP@@/@@REIFY_CLOCK_HEARTBEAT@@/@@REIFY_CLOCK_START@@ markers",
    "#     to stderr (reason=test_slot_starvation). dark_factory:1916 excludes the marked wait span",
    "#     from verify_command_timeout_secs. REIFY_TEST_SEMAPHORE_WAIT=unlimited activates",
    "#     continuous blocking wait (clock-stop mode); task 4838 activates the DF seam.",
)
REGION_ENDS = (
    "# <<< test-run semaphore: RELEASE held slot — clock-stop region ENDS "
    "(TEST-EXECUTION gated region finished)",
)


@dataclass(frozen=True)
class PassWalls:
    """The outer wall of each profile pass's run and of its build, keyed by Profile, of the gui-feature
    pass's run and build, and of every pass's listing."""

    profile: Mapping[Profile, str]
    build: Mapping[Profile, str]
    gui_feature: str
    gui_feature_build: str
    list: str


@dataclass(frozen=True)
class RegionInputs:
    """The plan-level facts the region reads, resolved by the stages before it.

    raw_env is the env read at load; planning_env the step env the region is
    planned under. executing is false in print mode, which generates nothing.
    """

    role_policy: RolePolicy
    profiles: tuple[Profile, ...]
    debug_selector: Selector
    release_declared: tuple[str, ...]
    release_delta_skips: bool
    reaches_gui: bool
    walls: PassWalls
    prio: str
    test_threads: int | None
    heavy_filter: str
    executing: bool
    raw_env: Mapping[str, str]
    planning_env: Mapping[str, str]
    repo_root: Path


@dataclass(frozen=True)
class TestRegion:
    """The region's passes and how they run; heavy_header is what the plan header reports.

    A profile whose pass the release-delta decision skips holds its Marker.
    retry_applied is what the retry marker reports; diagnostics are the lines
    resolving the region prints.
    """

    attempt_stamp: AttemptStamp | None
    passes: tuple[PassSpec | Marker, ...]
    gui_feature: PassSpec | None
    runner: TestRunner
    heavy_header: HeavyPartition
    retry_applied: NextestSubsetsApplied
    diagnostics: tuple[str, ...]

    def discard_config(self) -> None:
        """Remove the nextest config execute mode generated, for a plan that will not run."""
        if self.runner.config is not None:
            self.runner.config.discard()


def resolve(inputs: RegionInputs) -> TestRegion | Refused:
    """The region; a refusal when a path knob holds a quote its step renders it inside, or when
    execute mode cannot generate the nextest config.

    The config is resolved last, once, and only when a nextest pass will name
    it, so no refusal here leaves a generated file behind. Its lines still
    print in this order: the retry's tree-drift line first, then the
    generator's, then each pass's subset lines.
    """
    role_policy = inputs.role_policy
    stamp = _attempt_stamp(inputs)
    if isinstance(stamp, Refused):
        return stamp
    confirm = None
    if role_policy.records_confirm_manifest:
        confirm = ConfirmRecording.resolve(inputs.raw_env, inputs.profiles)
        if isinstance(confirm, Refused):
            return confirm
    heavy = heavy_partition(role_policy, inputs.raw_env)
    passes = tuple(
        RELEASE_SKIP_MARKER if profile is Profile.RELEASE and inputs.release_delta_skips
        else _profile_pass(profile, inputs, heavy)
        for profile in pass_order(role_policy, inputs.profiles)
    )
    gui_feature = None
    if role_policy.gui_feature_test_pass and inputs.reaches_gui:
        gui_feature = _gui_feature_pass(inputs.walls)
    eligible, drift = False, ()
    if retry.is_retry(inputs.planning_env):
        sidecar = inputs.repo_root / str(knobs.resolve(knobs.ATTEMPT_SIDECAR, inputs.raw_env).value)
        eligible, drift = retry.eligibility(sidecar, inputs.planning_env)
    applied, subset_lines = NO_NEXTEST_SUBSETS, ()
    if eligible:
        passes, applied, subset_lines = _narrow(passes, inputs)
    runner = TestRunner(
        prio=inputs.prio,
        test_threads=inputs.test_threads,
        config=None,
        heavy_filter=inputs.heavy_filter,
        no_fail_fast=not role_policy.fail_fast,
        confirm=confirm,
    )
    config_lines = ()
    if any(isinstance(spec, PassSpec) for spec in passes) or gui_feature:
        config = nextest_config_path(
            inputs.executing, inputs.raw_env, inputs.planning_env, inputs.test_threads, inputs.repo_root
        )
        if isinstance(config, Refused):
            return Refused((*drift, *config.lines), config.exit_code)
        runner, config_lines = replace(runner, config=config), config.diagnostics
    return TestRegion(
        attempt_stamp=stamp,
        passes=passes,
        gui_feature=gui_feature,
        runner=runner,
        heavy_header=heavy,
        retry_applied=applied,
        diagnostics=(*drift, *config_lines, *subset_lines),
    )


def _narrow(
    passes: tuple[PassSpec | Marker, ...], inputs: RegionInputs
) -> tuple[tuple[PassSpec | Marker, ...], NextestSubsetsApplied, tuple[str, ...]]:
    """An eligible retry's profile passes, each narrowed to its subset where it can be.

    Returns the passes, the subset sizes applied and the lines resolving the
    subsets prints, in pass order; a skipped pass resolves nothing.
    """
    max_subset = str(knobs.resolve(knobs.RETRY_MAX_SUBSET, inputs.raw_env).value)
    narrowed, applied, lines = [], {}, []
    for spec in passes:
        if isinstance(spec, PassSpec):
            ids, printed = retry.subset(spec.profile, inputs.planning_env, max_subset, inputs.repo_root)
            lines.extend(printed)
            if ids:
                spec = replace(spec, retry_ids=ids)
                applied[spec.profile] = len(ids)
        narrowed.append(spec)
    return tuple(narrowed), MappingProxyType(applied), tuple(lines)


def _profile_pass(profile: Profile, inputs: RegionInputs, heavy: HeavyPartition) -> PassSpec:
    """The debug pass takes the narrowed selector; the release pass the role's release selector.

    Each runs ignored tests when the role names its profile.
    """
    run_ignored = profile in inputs.role_policy.runs_ignored_in
    if profile is Profile.DEBUG:
        selector = inputs.debug_selector
    elif inputs.role_policy.release_selector is ReleaseSelector.WORKSPACE:
        selector = Workspace()
    else:
        selector = Packages(inputs.release_declared)
    return PassSpec(
        PassKind.PROFILE, profile, selector, inputs.walls.profile[profile],
        build_wall=inputs.walls.build[profile], list_wall=inputs.walls.list,
        heavy=heavy, run_ignored=run_ignored,
    )


def _gui_feature_pass(walls: PassWalls) -> PassSpec:
    """-p reify-gui --features gui behind the gui crate's guard, never filtered."""
    return PassSpec(
        PassKind.GUI_FEATURE,
        Profile.DEBUG,
        Packages((GUI_CRATE,)),
        walls.gui_feature,
        build_wall=walls.gui_feature_build,
        list_wall=walls.list,
        features=GUI_FEATURES,
        guard=GUI_CRATE_GUARD,
    )


def _attempt_stamp(inputs: RegionInputs) -> AttemptStamp | Refused | None:
    """The attempt sidecar a stamping role writes, except on the failed_only retry that reads it.

    A path the stamp's quotes cannot hold refuses the plan.
    """
    if not inputs.role_policy.attempt_sidecar or retry.is_retry(inputs.planning_env):
        return None
    path = str(knobs.resolve(knobs.ATTEMPT_SIDECAR, inputs.raw_env).value)
    refused = unquotable_knob(((knobs.ATTEMPT_SIDECAR.name, path),), AttemptStamp.PATH_QUOTE)
    return AttemptStamp(path, inputs.profiles) if refused is None else refused


def steps(region: TestRegion, after_debug_build: tuple[Step, ...] = ()) -> tuple[Step, ...]:
    """The stamp, the psi and compile gates, then the passes inside the semaphore region: each pass's
    naming, describe begin, build, listing, describe open and run, after_debug_build right after the debug
    profile pass's build, and the gui-feature pass last."""
    stamp = () if region.attempt_stamp is None else (
        Step(
            StepKind.TOOL, Phase.BOOKKEEPING, Guarded("-d", ATTEMPT_STAMP_DIR, region.attempt_stamp),
            None, None,
        ),
    )
    gui_feature = () if region.gui_feature is None else emit_steps(region.gui_feature, region.runner)
    return (
        *stamp,
        Step(StepKind.TOOL, Phase.PSI_GATE, PSI_GATE, VERIFY_SH, None, PSI_GATE_ANNOTATION),
        Step(StepKind.TOOL, Phase.COMPILE_GATE, COMPILE_GATE, VERIFY_SH, None),
        Step(StepKind.SENTINEL, Phase.TEST_SLOT_ACQUIRE, SemaphoreAcquire(), None, None, REGION_BEGINS),
        *(step for spec in region.passes for step in _pass_steps(spec, region.runner, after_debug_build)),
        *gui_feature,
        Step(StepKind.SENTINEL, Phase.TEST_SLOT_RELEASE, SemaphoreRelease(), None, None, REGION_ENDS),
    )


def _pass_steps(spec: PassSpec | Marker, runner: TestRunner, after_debug_build: tuple[Step, ...]) -> tuple[Step, ...]:
    """A skipped pass's marker, or the pass's steps with after_debug_build spliced after the debug build.

    The splice follows the step in the pass's build phase, not a position, so a
    step added before the build cannot move it.
    """
    if isinstance(spec, Marker):
        return (Step(StepKind.BUILTIN, Phase.RELEASE_SKIP_MARKER, spec, None, None),)
    emitted = emit_steps(spec, runner)
    if spec.profile is not Profile.DEBUG or not after_debug_build:
        return emitted
    build_phase = PASS_PHASES[(spec.kind, spec.profile)].build
    (at,) = [index for index, step in enumerate(emitted) if step.phase is build_phase]
    return (*emitted[: at + 1], *after_debug_build, *emitted[at + 1 :])
