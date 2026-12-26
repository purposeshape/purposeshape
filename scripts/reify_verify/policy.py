"""policy — the verify roles and profiles, one table each (PRD D3, D4).

A Role is parsed once from DF_VERIFY_ROLE. Every consumer reads one named field
of the role's RolePolicy, or of a Profile's ProfilePolicy, instead of comparing
the role or profile name. The resolution functions at the end are pure: they
take the env and host facts they need as arguments.
"""

from collections.abc import Mapping
from dataclasses import dataclass
from enum import Enum
from types import MappingProxyType

from reify_verify import knobs
from reify_verify.diagnostics import WARNING
from reify_verify.phase import Phase


class Role(Enum):
    TASK = "task"
    MERGE = "merge"
    OFFLINE = "offline"
    BACKGROUND = "background"


class UnknownRoleError(ValueError):
    def __init__(self, raw: str):
        wanted = "|".join(role.value for role in Role)
        super().__init__(f"unknown DF_VERIFY_ROLE '{raw}' (want {wanted})")


def parse_role(raw: str | None) -> Role:
    """None or empty is task."""
    if not raw:
        return Role.TASK
    try:
        return Role(raw)
    except ValueError:
        raise UnknownRoleError(raw) from None


class Profile(Enum):
    DEBUG = "debug"
    RELEASE = "release"


class ProfileSelection(Enum):
    """The --profile argument, and a role's default_profile."""

    DEBUG = "debug"
    RELEASE = "release"
    BOTH = "both"

    @property
    def profiles(self) -> tuple[Profile, ...]:
        """The profiles to test, debug before release."""
        if self is ProfileSelection.BOTH:
            return (Profile.DEBUG, Profile.RELEASE)
        return (Profile(self.value),)


class JobserverPool(Enum):
    TASK = "task"
    MERGE = "merge"
    NONE = "none"


class HeavyFilter(Enum):
    """What the nextest passes do with the heavy filterset."""

    EXCLUDE_ELIGIBLE = "exclude-eligible"
    ONLY = "only"
    NONE = "none"


class ReleaseSelector(Enum):
    RELEASE_SENSITIVE = "release-sensitive"
    WORKSPACE = "workspace"


class InfraTier(Enum):
    SELECTIVE = "selective"
    WHOLESALE = "wholesale"


@dataclass(frozen=True)
class PrioClass:
    """A CARGO_PRIO prefix, and its form on a host without ionice."""

    name: str
    prefix: str
    nice_only_prefix: str
    uses_ionice: bool


TASK_PRIO = PrioClass("task", "nice -n 15 ionice -c 2 -n 7 ", "nice -n 15 ", True)
MERGE_PRIO = PrioClass("merge", "nice -n 5 ", "nice -n 5 ", False)
IDLE_PRIO = PrioClass("idle", "nice -n 19 ionice -c3 ", "nice -n 19 ", True)


def refuse_fail_fast_recording(owner: str, records: bool, fail_fast: bool) -> None:
    """A fail-fast pass stops at its first failure and exits as a full failing run does, so
    its manifest would name one failing id as if it were all of them (the manifest's write
    gate, which PRD D3 splits over two role fields)."""
    if records and fail_fast:
        raise ValueError(
            f"{owner}: a run that records a confirm manifest runs --no-fail-fast "
            f"(records={records}, fail_fast={fail_fast})"
        )


def refuse_unscoped_run_ignored(owner: str, heavy_only: bool, run_ignored: bool) -> None:
    """Ignored tests run only in a heavy-only pass: the heavy filterset names the #[ignore]d
    studies the offline lane exists to run, and anywhere else `--run-ignored all` would run
    every ignored test in the workspace."""
    if run_ignored and not heavy_only:
        raise ValueError(
            f"{owner}: ignored tests run only in a heavy-only pass "
            f"(heavy_only={heavy_only}, run_ignored={run_ignored})"
        )


def refuse_partial_dep_info_check(owner: str, covers_workspace: bool, names_left_out: bool) -> None:
    """The harness dep-info check reads every harness unit's dep-info, which a debug pass makes fresh
    only for the programs it builds. A check whose debug pass does not cover the whole workspace must
    name the programs that pass left out (`check-dep-info --left-out`), or it would red on the units the
    pass skipped (task 12926)."""
    if not covers_workspace and not names_left_out:
        raise ValueError(
            f"{owner}: the harness dep-info check of a debug pass that does not cover the whole workspace "
            f"names the programs it left out (covers_workspace={covers_workspace}, "
            f"names_left_out={names_left_out})"
        )


def refuse_unforced_default_profile(
    owner: str, force_profile_both: bool, default_profile: ProfileSelection
) -> None:
    """A role that widens every narrower --profile to both runs both when it is given none, too:
    otherwise the forced profile would hang on whether the caller passed the flag."""
    if force_profile_both and default_profile is not ProfileSelection.BOTH:
        raise ValueError(
            f"{owner}: a role that forces both profiles defaults to both "
            f"(force_profile_both={force_profile_both}, default_profile={default_profile.value})"
        )


@dataclass(frozen=True)
class RolePolicy:
    default_profile: ProfileSelection
    prio_class: PrioClass
    force_scope_all: bool
    force_profile_both: bool
    jobserver: JobserverPool
    heavy: HeavyFilter
    runs_ignored_in: tuple[Profile, ...]
    fail_fast: bool
    records_confirm_manifest: bool
    test_wall_default: str | None
    release_selector: ReleaseSelector
    infra_tier: InfraTier
    attempt_sidecar: bool
    release_delta_skip_eligible: bool
    sweep_ledger: bool
    gui_feature_test_pass: bool
    admission_exempt: bool
    harness_dep_info_check: bool

    def __post_init__(self):
        if self.test_wall_default is not None and not knobs.is_duration(self.test_wall_default):
            raise ValueError(
                f"RolePolicy.test_wall_default {self.test_wall_default!r} "
                "is not a duration"
            )
        refuse_fail_fast_recording("RolePolicy", self.records_confirm_manifest, self.fail_fast)
        refuse_unscoped_run_ignored(
            "RolePolicy", self.heavy is HeavyFilter.ONLY, bool(self.runs_ignored_in)
        )
        if self.harness_dep_info_check:
            refuse_partial_dep_info_check("RolePolicy", self.force_scope_all, False)
        refuse_unforced_default_profile("RolePolicy", self.force_profile_both, self.default_profile)


@dataclass(frozen=True)
class ProfilePolicy:
    """build_wall_knob and build_phase are one opt-in, set together or not at all.

    Set, the knob walls the pass's build as its own step, which the ledger logs
    under build_phase: a cargo-bearing phase that is no nextest phase, so the
    build counts no test and takes no JUnit split. Both None keep one wall over
    the pass's build and run. Only the debug profile opts in today; another
    profile opts in by setting both cells, its build phase added to phase.py.
    """

    cargo_release_flag: str
    wall_knob: knobs.Knob
    build_wall_knob: knobs.Knob | None
    build_phase: Phase | None
    narrowable: bool
    confirm_manifest: knobs.Knob
    confirm_sidecar: knobs.Knob
    retry_filter_env: knobs.Knob
    confirm_id_suffix: str

    def __post_init__(self):
        knob = None if self.build_wall_knob is None else self.build_wall_knob.name
        phase = None if self.build_phase is None else self.build_phase.value
        if (knob is None) != (phase is None):
            raise ValueError(
                "ProfilePolicy: a build wall knob and a build phase are set together or not at all "
                f"(build_wall_knob={knob}, build_phase={phase})"
            )
        if self.build_phase is not None and (not self.build_phase.cargo_bearing or self.build_phase.nextest):
            raise ValueError(
                "ProfilePolicy: a build phase bears cargo and is no nextest phase, since a build "
                f"runs cargo and no test (build_phase={phase})"
            )


ROLE_TABLE: Mapping[Role, RolePolicy] = MappingProxyType(
    {
        Role.TASK: RolePolicy(
            default_profile=ProfileSelection.DEBUG,
            prio_class=TASK_PRIO,
            force_scope_all=False,
            force_profile_both=False,
            jobserver=JobserverPool.TASK,
            heavy=HeavyFilter.EXCLUDE_ELIGIBLE,
            runs_ignored_in=(),
            fail_fast=True,
            records_confirm_manifest=False,
            test_wall_default=None,
            release_selector=ReleaseSelector.RELEASE_SENSITIVE,
            infra_tier=InfraTier.SELECTIVE,
            attempt_sidecar=False,
            release_delta_skip_eligible=False,
            sweep_ledger=False,
            gui_feature_test_pass=True,
            admission_exempt=False,
            harness_dep_info_check=False,
        ),
        Role.MERGE: RolePolicy(
            default_profile=ProfileSelection.BOTH,
            prio_class=MERGE_PRIO,
            force_scope_all=True,
            force_profile_both=True,
            jobserver=JobserverPool.MERGE,
            heavy=HeavyFilter.EXCLUDE_ELIGIBLE,
            runs_ignored_in=(),
            fail_fast=True,
            records_confirm_manifest=False,
            test_wall_default=None,
            release_selector=ReleaseSelector.RELEASE_SENSITIVE,
            infra_tier=InfraTier.WHOLESALE,
            attempt_sidecar=True,
            release_delta_skip_eligible=True,
            sweep_ledger=False,
            gui_feature_test_pass=True,
            admission_exempt=True,
            harness_dep_info_check=True,
        ),
        Role.OFFLINE: RolePolicy(
            default_profile=ProfileSelection.BOTH,
            prio_class=IDLE_PRIO,
            force_scope_all=False,
            force_profile_both=False,
            jobserver=JobserverPool.NONE,
            heavy=HeavyFilter.ONLY,
            runs_ignored_in=(Profile.RELEASE,),
            fail_fast=False,
            records_confirm_manifest=True,
            test_wall_default="13h",
            release_selector=ReleaseSelector.WORKSPACE,
            infra_tier=InfraTier.SELECTIVE,
            attempt_sidecar=False,
            release_delta_skip_eligible=False,
            sweep_ledger=False,
            gui_feature_test_pass=False,
            admission_exempt=False,
            harness_dep_info_check=False,
        ),
        Role.BACKGROUND: RolePolicy(
            default_profile=ProfileSelection.BOTH,
            prio_class=IDLE_PRIO,
            force_scope_all=True,
            force_profile_both=False,
            jobserver=JobserverPool.TASK,
            heavy=HeavyFilter.NONE,
            runs_ignored_in=(),
            fail_fast=True,
            records_confirm_manifest=False,
            test_wall_default=None,
            release_selector=ReleaseSelector.RELEASE_SENSITIVE,
            infra_tier=InfraTier.WHOLESALE,
            attempt_sidecar=False,
            release_delta_skip_eligible=False,
            sweep_ledger=True,
            gui_feature_test_pass=True,
            admission_exempt=False,
            harness_dep_info_check=True,
        ),
    }
)

PROFILE_TABLE: Mapping[Profile, ProfilePolicy] = MappingProxyType(
    {
        Profile.DEBUG: ProfilePolicy(
            cargo_release_flag="",
            wall_knob=knobs.TEST_TIMEOUT,
            build_wall_knob=knobs.TEST_BUILD_TIMEOUT,
            build_phase=Phase.DEBUG_NEXTEST_BUILD,
            narrowable=True,
            confirm_manifest=knobs.CONFIRM_MANIFEST_DEBUG,
            confirm_sidecar=knobs.CONFIRM_SIDECAR_DEBUG,
            retry_filter_env=knobs.RETRY_NEXTEST_FILTER_FILE_DEBUG,
            confirm_id_suffix=" (debug profile)",
        ),
        Profile.RELEASE: ProfilePolicy(
            cargo_release_flag="--release",
            wall_knob=knobs.TEST_TIMEOUT_RELEASE,
            build_wall_knob=None,
            build_phase=None,
            narrowable=False,
            confirm_manifest=knobs.CONFIRM_MANIFEST_RELEASE,
            confirm_sidecar=knobs.CONFIRM_SIDECAR_RELEASE,
            retry_filter_env=knobs.RETRY_NEXTEST_FILTER_FILE_RELEASE,
            confirm_id_suffix="",
        ),
    }
)


def _check_keys(table: Mapping, enum: type[Enum], name: str) -> None:
    missing = sorted(member.value for member in set(enum) - set(table))
    extra = sorted(str(key) for key in set(table) - set(enum))
    if missing or extra:
        raise ValueError(f"{name} keys differ from {enum.__name__}: missing {missing}, extra {extra}")


_check_keys(ROLE_TABLE, Role, "ROLE_TABLE")
_check_keys(PROFILE_TABLE, Profile, "PROFILE_TABLE")


class ProfileWidening(Enum):
    """Why a run tests more profiles than its --profile named."""

    ROLE_FORCES_BOTH = "role_forces_both"


@dataclass(frozen=True)
class ResolvedProfile:
    """The profiles a run actually tests, why they widened (None: they did not), and the notices saying so."""

    selection: ProfileSelection
    widened: ProfileWidening | None
    notices: tuple[str, ...]

    def __post_init__(self):
        if self.widened is not None and self.selection is not ProfileSelection.BOTH:
            raise ValueError(f"ResolvedProfile: a widened profile is both ({self!r})")


def resolve_profile(role: Role, profile_arg: ProfileSelection | None) -> ResolvedProfile:
    """The --profile argument, or the role's default_profile; a force_profile_both role widens a
    narrower argument to both, as a force_scope_all role widens a narrower scope."""
    role_policy = ROLE_TABLE[role]
    if profile_arg is None:
        return ResolvedProfile(role_policy.default_profile, None, ())
    if role_policy.force_profile_both and profile_arg is not ProfileSelection.BOTH:
        notice = (
            f"verify.sh: DF_VERIFY_ROLE={role.value} — forcing --profile both "
            f"(was --profile {profile_arg.value})"
        )
        return ResolvedProfile(ProfileSelection.BOTH, ProfileWidening.ROLE_FORCES_BOTH, (notice,))
    return ResolvedProfile(profile_arg, None, ())


def test_wall(role_policy: RolePolicy, profile: Profile, env: Mapping[str, str]) -> knobs.Resolution:
    """A test pass's outer wall: the profile's knob, whose default the role's test_wall_default replaces."""
    return knobs.resolve(PROFILE_TABLE[profile].wall_knob, env, role_policy.test_wall_default)


def test_build_wall(
    role_policy: RolePolicy, profile: Profile, env: Mapping[str, str]
) -> knobs.Resolution | None:
    """A test pass's build wall, resolved as test_wall resolves the run's; None for a profile that
    walls its build and run together."""
    knob = PROFILE_TABLE[profile].build_wall_knob
    return None if knob is None else knobs.resolve(knob, env, role_policy.test_wall_default)


@dataclass(frozen=True)
class PrioResolution:
    prefix: str
    warning: str | None


def resolve_prio(
    role_policy: RolePolicy, role_label: str, has_nice: bool, has_ionice: bool
) -> PrioResolution:
    """CARGO_PRIO with or without nice and ionice; `role_label` names the role in a warning."""
    prio = role_policy.prio_class
    if has_nice and (has_ionice or not prio.uses_ionice):
        return PrioResolution(prio.prefix, None)
    if has_nice:
        return PrioResolution(
            prio.nice_only_prefix,
            f"{WARNING}ionice not found; {role_label} role using nice only (no IO throttle)",
        )
    missing = "nice/ionice" if prio.uses_ionice else "nice"
    return PrioResolution(
        "", f"{WARNING}{missing} not found; {role_label} role running at normal priority"
    )


JOBSERVER_FIFO_KNOB: Mapping[JobserverPool, knobs.Knob] = MappingProxyType(
    {
        JobserverPool.TASK: knobs.JOBSERVER_TASK_FIFO,
        JobserverPool.MERGE: knobs.JOBSERVER_MERGE_FIFO,
    }
)


def jobserver_fifo(role_policy: RolePolicy, env: Mapping[str, str]) -> str | None:
    """The FIFO the role's jobserver pool names; whether it exists is a runtime question."""
    knob = JOBSERVER_FIFO_KNOB.get(role_policy.jobserver)
    return None if knob is None else knobs.resolve(knob, env).value


class HeavyPartition(Enum):
    """Which heavy tests the nextest passes receive."""

    INCLUDED = "included"
    EXCLUDED = "excluded"
    ONLY = "only"


def heavy_partition(role_policy: RolePolicy, env: Mapping[str, str]) -> HeavyPartition:
    if role_policy.heavy is HeavyFilter.ONLY:
        return HeavyPartition.ONLY
    if (
        role_policy.heavy is HeavyFilter.EXCLUDE_ELIGIBLE
        and knobs.resolve(knobs.GATE_EXCLUDE_HEAVY, env).value
    ):
        return HeavyPartition.EXCLUDED
    return HeavyPartition.INCLUDED
