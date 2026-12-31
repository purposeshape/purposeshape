"""nextest — the one nextest-pass emitter and the config file every pass names (PRD D1, §12).

emit_steps builds every test pass, the gui-feature pass included, as eight
steps: naming its programs, describing them (begin), asking the test-unit
cache which to build, building them, listing their tests, describing what was
built (open), telling the cache, and running them (task 12926; the two
describe steps task 12928; the two calls task 12929). What varies per pass is its PassSpec, and what the role sets
for all of them is the TestRunner. A spec's PassKind and profile say which
pass it is (PASS_PHASES): its name, which fixes the files its steps share
(programs.PassFiles), the ledger phases of its build, listing and run, and
whether it records failing ids for --confirm-failed.

generate_config is the package's only call of gen-nextest-config.sh.
nextest_config_path calls it in execute mode: the test region asks once per
plan and hands the value to every pass, so the file is generated once, and
only when a pass will name it. The --confirm-failed runner asks once per
profile it re-runs.
"""

import re
from collections.abc import Mapping
from dataclasses import dataclass
from enum import Enum
from pathlib import Path
from types import MappingProxyType

from reify_verify import bashcall, knobs
from reify_verify.bashcall import ScriptCall
from reify_verify.diagnostics import ERROR
from reify_verify.gatepaths import CrateGuard
from reify_verify.phase import Phase
from reify_verify.plan import (
    BUILD_PROGRAMS,
    CONFIRM_RECORDER,
    DESCRIBE_PROGRAMS,
    NAME_PROGRAMS,
    ConfirmRecorded,
    CountedBy,
    DescribeBegin,
    DescribeOpen,
    Guarded,
    NameTestPrograms,
    NextestBuild,
    NextestFlags,
    NextestList,
    NextestRun,
    Packages,
    Refused,
    Selector,
    SlotFdClosed,
    Step,
    StepKind,
    TestUnitsBegin,
    TestUnitsOpen,
    unquotable_knob,
)
from reify_verify.programs import PassFiles, PassName
from reify_verify.policy import (
    PROFILE_TABLE,
    HeavyPartition,
    Profile,
    refuse_fail_fast_recording,
)

GEN_NEXTEST_CONFIG = ScriptCall("scripts/gen-nextest-config.sh")
CLI_TEST_THREADS = "REIFY_NEXTEST_CLI_TEST_THREADS"
JUNIT_NAME = "REIFY_NEXTEST_JUNIT_NAME"
# The JUnit report's file name: generate_config hands it to the generator, confirm_report composes its path.
CONFIRM_REPORT_NAME = "reify-confirm.xml"
PLACEHOLDER_NAME = "reify-nextest-occt.<print-plan-placeholder>"


class ConfigOrigin(Enum):
    """Who owns the config file: the caller, nobody (print mode), or the executor's cleanup."""

    OVERRIDE = "override"
    PLACEHOLDER = "placeholder"
    GENERATED = "generated"


@dataclass(frozen=True)
class NextestConfig:
    """The config file, plus the lines its generator printed while succeeding."""

    path: str
    origin: ConfigOrigin
    diagnostics: tuple[str, ...] = ()

    def discard(self) -> None:
        """Remove a generated file no plan will name; the caller's file and the placeholder stay."""
        if self.origin is ConfigOrigin.GENERATED:
            Path(self.path).unlink(missing_ok=True)


def confirm_report(env: Mapping[str, str]) -> str:
    """The JUnit report every recording and confirm pass writes, from the repo root.

    nextest resolves a profile's reports under <target dir>/nextest/<profile>/,
    and every pass runs the default profile, so the report is
    target/nextest/default/CONFIRM_REPORT_NAME. The REIFY_VERIFY_CONFIRM_JUNIT
    test seam, when set, replaces the path the readers take; it never moves
    where nextest writes.
    """
    seam = knobs.resolve(knobs.CONFIRM_REPORT_TEST_SEAM, env).value
    return str(seam) if seam else f"target/nextest/default/{CONFIRM_REPORT_NAME}"


def nextest_config_path(
    executing: bool,
    raw_env: Mapping[str, str],
    planning_env: Mapping[str, str],
    test_threads: int | None,
    repo_root: Path,
) -> NextestConfig | Refused:
    """The --config-file every nextest pass of the plan names.

    The caller's REIFY_VERIFY_NEXTEST_CONFIG wins, read from the raw env at
    load. Print mode names a placeholder and runs nothing. Execute mode
    generates the file.
    """
    override = knobs.resolve(knobs.NEXTEST_CONFIG, raw_env).value
    if override:
        return NextestConfig(str(override), ConfigOrigin.OVERRIDE)
    if not executing:
        tmpdir = planning_env.get("TMPDIR") or "/tmp"
        return NextestConfig(f"{tmpdir}/{PLACEHOLDER_NAME}", ConfigOrigin.PLACEHOLDER)
    return generate_config(planning_env, test_threads, repo_root)


def generate_config(
    planning_env: Mapping[str, str], test_threads: int | None, repo_root: Path
) -> NextestConfig | Refused:
    """A new config file, which the caller removes, or the generator's refusal as verify reports it.

    It is generated under the planning env, the CLI --test-threads reaching
    the generator alone: an exported value would reach every nested infra
    suite.
    """
    generator_env = {
        **planning_env,
        CLI_TEST_THREADS: str(test_threads) if test_threads else "",
        JUNIT_NAME: CONFIRM_REPORT_NAME,
    }
    result = bashcall.run_script(GEN_NEXTEST_CONFIG, (), repo_root, generator_env)
    if result.returncode != 0:
        return Refused(
            (
                *result.stderr_lines,
                f"{ERROR}{Path(GEN_NEXTEST_CONFIG.path).name} refused to generate "
                f"the nextest config (exit {result.returncode}); its diagnostic is immediately above",
            ),
            result.returncode,
        )
    return NextestConfig(
        result.stdout.rstrip("\n"), ConfigOrigin.GENERATED, tuple(result.stderr_lines)
    )


_PERIOD_PART = re.compile(r"(\d+)(ms|s|m|h|d)", re.ASCII)
_PERIOD_UNIT_SECS = MappingProxyType({"ms": 0.001, "s": 1, "m": 60, "h": 3600, "d": 86400})


def smallest_test_limit(decoded: Mapping) -> float | None:
    """The shortest time, in seconds, after which a decoded nextest configuration ends any test; None when it ends none.

    An entry's limit is its slow-timeout's period times terminate-after, over the default profile, which every
    pass runs, and its overrides. An entry without terminate-after ends no test. A period this cannot read is a
    ValueError naming it.
    """
    default = decoded.get("profile", {}).get("default", {})
    entries = (default, *default.get("overrides", ()))
    limits = [
        _period_secs(slow["period"]) * slow["terminate-after"]
        for slow in (entry.get("slow-timeout") for entry in entries)
        if isinstance(slow, Mapping) and "terminate-after" in slow
    ]
    return min(limits, default=None)


def _period_secs(period: object) -> float:
    """The seconds of a period as nextest writes one: `120s`, `1h 30m`."""
    text = "".join(period.split()) if isinstance(period, str) else ""
    parts = _PERIOD_PART.findall(text)
    if not parts or "".join(f"{count}{unit}" for count, unit in parts) != text:
        raise ValueError(f"smallest_test_limit: period {period!r} is no length of time this reads")
    return sum(int(count) * _PERIOD_UNIT_SECS[unit] for count, unit in parts)


class PassKind(Enum):
    """Which pass a spec is: a profile's own test pass, or the gui-feature pass beside them."""

    PROFILE = "profile"
    GUI_FEATURE = "gui_feature"

    @property
    def records(self) -> bool:
        """Only a profile's pass records its failing ids, into that profile's confirm manifest."""
        return self is PassKind.PROFILE


@dataclass(frozen=True)
class PassPhases:
    """A pass's name (which fixes its files) and the ledger phases of its build, listing and run."""

    name: PassName
    build: Phase
    list: Phase
    run: Phase


PASS_PHASES: Mapping[tuple[PassKind, Profile], PassPhases] = MappingProxyType(
    {
        (PassKind.PROFILE, Profile.DEBUG): PassPhases(
            PassName.DEBUG, Phase.DEBUG_NEXTEST_BUILD, Phase.DEBUG_NEXTEST_LIST, Phase.DEBUG_NEXTEST
        ),
        (PassKind.PROFILE, Profile.RELEASE): PassPhases(
            PassName.RELEASE, Phase.RELEASE_NEXTEST_BUILD, Phase.RELEASE_NEXTEST_LIST, Phase.RELEASE_NEXTEST
        ),
        (PassKind.GUI_FEATURE, Profile.DEBUG): PassPhases(
            PassName.DEBUG_GUI,
            Phase.GUI_FEATURE_NEXTEST_BUILD,
            Phase.GUI_FEATURE_NEXTEST_LIST,
            Phase.GUI_FEATURE_NEXTEST,
        ),
    }
)


@dataclass(frozen=True)
class PassSpec:
    """What one test pass runs: the facts that vary from pass to pass.

    wall is the run's wall, build_wall the build's and list_wall the
    listing's: every pass builds and lists as steps of their own (task 12926),
    so every spec carries all three. The gui-feature pass never carries a
    filter: one would narrow away the gui-gated tests it exists to run. A pass
    of a recording kind carries no guard; _refuse_guard_on_claimed_gate_path
    says why.
    """

    kind: PassKind
    profile: Profile
    selector: Selector
    wall: str
    build_wall: str
    list_wall: str
    features: tuple[str, ...] = ()
    heavy: HeavyPartition = HeavyPartition.INCLUDED
    run_ignored: bool = False
    retry_ids: tuple[str, ...] = ()
    guard: CrateGuard | None = None

    def __post_init__(self):
        for field in ("build_wall", "list_wall"):
            if not isinstance(getattr(self, field), str):
                raise ValueError(
                    f"PassSpec: every pass builds and lists under walls of its own, so {field} is a duration "
                    f"({field}={getattr(self, field)!r})"
                )
        if (self.kind, self.profile) not in PASS_PHASES:
            raise ValueError(
                f"PassSpec: no {self.kind.value} pass runs the {self.profile.value} profile (PASS_PHASES)"
            )
        filtered = self.heavy is not HeavyPartition.INCLUDED or self.run_ignored or self.retry_ids
        if self.kind is PassKind.GUI_FEATURE and filtered:
            raise ValueError(
                f"PassSpec: the gui-feature pass carries no filter "
                f"(heavy={self.heavy.value}, run_ignored={self.run_ignored}, retry_ids={self.retry_ids!r})"
            )
        if self.kind.records:
            _refuse_guard_on_claimed_gate_path(
                f"PassSpec(kind={self.kind.value})", CONFIRM_RECORDER, self.guard
            )


def _refuse_guard_on_claimed_gate_path(
    owner: str, claimed_gate_path: str | None, guard: CrateGuard | None
) -> None:
    """A step names one gate path, so a guard may not take one its pass has already claimed."""
    if claimed_gate_path is not None and guard is not None:
        raise ValueError(
            f"{owner}: the step names one gate path, which is claimed by {claimed_gate_path}, "
            f"so the pass carries no guard to claim it for {guard.setup.path}"
        )


@dataclass(frozen=True)
class ConfirmPaths:
    manifest: str
    sidecar: str


@dataclass(frozen=True)
class ConfirmRecording:
    """Where a recording run's passes write their failing ids, for a later --confirm-failed."""

    junit: str
    per_profile: tuple[tuple[Profile, ConfirmPaths], ...]

    @classmethod
    def resolve(
        cls, raw_env: Mapping[str, str], profiles: tuple[Profile, ...]
    ) -> "ConfirmRecording | Refused":
        """The paths `profiles`' passes record to, read at load from the raw env.

        A path the recorder's quotes cannot hold refuses the plan.
        """
        read = {knobs.CONFIRM_REPORT_TEST_SEAM.name: confirm_report(raw_env)}
        for profile in profiles:
            policy = PROFILE_TABLE[profile]
            for knob in (policy.confirm_manifest, policy.confirm_sidecar):
                read[knob.name] = str(knobs.resolve(knob, raw_env).value)
        refused = unquotable_knob(read.items(), ConfirmRecorded.PATH_QUOTE)
        if refused is not None:
            return refused
        return cls(
            read[knobs.CONFIRM_REPORT_TEST_SEAM.name],
            tuple(
                (
                    profile,
                    ConfirmPaths(
                        read[PROFILE_TABLE[profile].confirm_manifest.name],
                        read[PROFILE_TABLE[profile].confirm_sidecar.name],
                    ),
                )
                for profile in profiles
            ),
        )

    def paths(self, profile: Profile) -> ConfirmPaths:
        return dict(self.per_profile)[profile]


@dataclass(frozen=True)
class TestRunner:
    """What the role sets for every pass alike.

    config is the file every nextest pass names, None when no pass will name one.
    """

    prio: str
    test_threads: int | None
    config: NextestConfig | None
    heavy_filter: str
    no_fail_fast: bool
    confirm: ConfirmRecording | None

    def __post_init__(self):
        refuse_fail_fast_recording("TestRunner", self.confirm is not None, not self.no_fail_fast)


def emit_steps(spec: PassSpec, runner: TestRunner) -> tuple[Step, ...]:
    """The pass `spec` describes, run as `runner` runs every pass: its naming, describe begin, begin call, build,
    listing, describe open, open call and run.

    - Naming (TOOL, bookkeeping) writes the pass's programs and the
      workspace's programs it leaves out; it defers nothing, since every step
      after it reads what it wrote.
    - Describe begin (TOOL, bookkeeping) writes the pass's A8.4 begin
      document from the naming's programs: their names, the pass's selection
      (the run's heavy term and --run-ignored, never a package() term or a
      retry id), facts and launch.
    - The begin call (SENTINEL, bookkeeping) asks the test-unit cache which
      of them to build, when a session is set (testunits). It never fails.
    - The build (CARGO, the pass's build phase) builds exactly those programs
      under build_wall and writes the binaries and cargo metadata the listing
      and run read; no run-only flag reaches it.
    - The listing (CARGO, the pass's list phase) lists the tests the run's
      filter selects, under list_wall, into the pass's tests.json.
    - Describe open (TOOL, bookkeeping) writes the pass's open document from
      the begin document, the build's two files and the listing.
    - Neither describe step defers its failure, and their script exits 0
      whenever it cannot describe, writing no document.
    - The open call (SENTINEL, bookkeeping) tells the cache what was built.
      It fails only with a build it had to run again, so it defers as the
      build does.
    - The run (CARGO, the pass's run phase) runs them under wall, counted
      from its JUnit report. A recording runner wraps a recording kind's run,
      and only its run, in the confirm recorder.

    A Packages pass's packages are package() terms of the listing's and run's
    one filter, since neither names a selector. The build, listing and run
    run without the semaphore slot's descriptor, and on a runner that does not
    fail fast each defers its failure. A pass names the runner's config, so a
    runner holding none is refused. A guarded pass's cargo steps run behind
    its guard, and its naming and describe steps behind the guard's manifest
    alone. The calls carry no guard: each does nothing without the document the
    describe step before it writes.
    """
    _refuse_configless("emit_steps", spec, runner)
    phases = PASS_PHASES[(spec.kind, spec.profile)]
    files = PassFiles(phases.name)
    release = bool(PROFILE_TABLE[spec.profile].cargo_release_flag)
    packages = spec.selector.names if isinstance(spec.selector, Packages) else ()
    flags = NextestFlags(
        spec.heavy,
        runner.heavy_filter,
        spec.run_ignored,
        runner.no_fail_fast,
        runner.test_threads,
        spec.retry_ids,
        packages,
    )
    config = runner.config.path
    naming = NameTestPrograms(files, spec.selector, release, spec.features)
    begin = DescribeBegin(
        files, spec.selector, release, spec.features, spec.heavy, runner.heavy_filter, spec.run_ignored, config
    )
    opened = DescribeOpen(files)
    build = NextestBuild(files, spec.selector, release, spec.features, spec.build_wall, runner.prio, config)
    listing = NextestList(files, flags, spec.list_wall, runner.prio, config)
    run = NextestRun(files, flags, spec.wall, runner.prio, config)
    run_gate = None
    if runner.confirm is not None and spec.kind.records:
        paths = runner.confirm.paths(spec.profile)
        run = ConfirmRecorded(run, runner.confirm.junit, paths.manifest, paths.sidecar, spec.profile)
        run_gate = CONFIRM_RECORDER
    defers = runner.no_fail_fast
    guard = spec.guard
    guard_file = None if guard is None else guard.manifest
    begin_call = Step(
        StepKind.SENTINEL, Phase.BOOKKEEPING, TestUnitsBegin(files), None, guard_file, _begin_annotation(files)
    )
    open_call = Step(
        StepKind.SENTINEL, Phase.BOOKKEEPING, TestUnitsOpen(files), None, guard_file, _open_annotation(files),
        defers_failure=defers,
    )
    if guard is None:
        return (
            Step(StepKind.TOOL, Phase.BOOKKEEPING, naming, NAME_PROGRAMS.path, None),
            Step(StepKind.TOOL, Phase.BOOKKEEPING, begin, DESCRIBE_PROGRAMS.path, None),
            begin_call,
            Step(StepKind.CARGO, phases.build, SlotFdClosed(build), BUILD_PROGRAMS.path, None, defers_failure=defers),
            Step(StepKind.CARGO, phases.list, SlotFdClosed(listing), None, None, defers_failure=defers),
            Step(StepKind.TOOL, Phase.BOOKKEEPING, opened, DESCRIBE_PROGRAMS.path, None),
            open_call,
            Step(
                StepKind.CARGO, phases.run, SlotFdClosed(run), run_gate, None,
                defers_failure=defers, counted_by=CountedBy.NEXTEST_JUNIT,
            ),
        )
    owner = f"emit_steps(kind={spec.kind.value}, profile={spec.profile.value})"
    _refuse_guard_on_claimed_gate_path(owner, run_gate, guard)

    def guarded(phase: Phase, body, counted_by: CountedBy | None = None) -> Step:
        return Step(
            StepKind.CARGO, phase, SlotFdClosed(guard.around(body)), guard.setup.path, guard.manifest,
            defers_failure=defers, counted_by=counted_by,
        )

    def behind_manifest(body, gate_path: str) -> Step:
        return Step(StepKind.TOOL, Phase.BOOKKEEPING, Guarded("-f", guard.manifest, body), gate_path, guard.manifest)

    return (
        behind_manifest(naming, NAME_PROGRAMS.path),
        behind_manifest(begin, DESCRIBE_PROGRAMS.path),
        begin_call,
        guarded(phases.build, build),
        guarded(phases.list, listing),
        behind_manifest(opened, DESCRIBE_PROGRAMS.path),
        open_call,
        guarded(phases.run, run, CountedBy.NEXTEST_JUNIT),
    )


def _begin_annotation(files: PassFiles) -> tuple[str, ...]:
    return (
        f"# test-unit cache, begin ({files.pass_name.value}): with a session set, verify asks which programs of "
        f"{files.begin_document}",
        f"#     to build, and leaves the others out of {files.programs} into {files.left_out}",
    )


def _open_annotation(files: PassFiles) -> tuple[str, ...]:
    return (
        f"# test-unit cache, open ({files.pass_name.value}): with a session set, verify tells it what was built "
        f"({files.open_document})",
        f"#     and writes {files.run_args}; when a program left out has to run after all, it restores "
        f"{files.programs}",
        f"#     and {files.left_out}, and builds the pass again",
    )


def _refuse_configless(owner: str, spec: PassSpec, runner: TestRunner) -> None:
    if runner.config is None:
        raise ValueError(
            f"{owner}: a nextest runner names its --config-file, and this one holds none "
            f"(spec kind={spec.kind.value}, profile={spec.profile.value})"
        )
