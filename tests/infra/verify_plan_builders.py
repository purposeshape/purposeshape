"""
verify_plan_builders.py — the records and inputs the in-process verify plan members build
(task 12926; PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md D2).

test_verify_plan_model.py (the plan model's invariants) and
test_verify_pass_split.py (a Rust test pass's naming, build, listing and run)
both build a test pass's records, a runner, a pass spec and a test region's
inputs, and neither imports the other: both import these.

Each builder takes keyword overrides of its record's fields. The defaults are
the debug pass's files, a fail-open filter ("H", heavy included), the caller's
nextest config and walls that differ from one another, so a test can tell from
a rendered line which wall reached it.

lint_inputs resolves the PlanInputs of `verify.sh lint --scope all
--include-infra` over the real tree, as the stages resolve them, for a member
that composes whole plans with build.build_steps.

It holds no test case; run_all.sh never runs it.
"""

import shutil
import sys
from pathlib import Path
from types import MappingProxyType

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
for _path in (str(INFRA_DIR), str(REPO_ROOT / "scripts")):
    if _path not in sys.path:
        sys.path.insert(0, _path)
from scope_record_harness import base_env  # noqa: E402

from reify_verify import (  # noqa: E402
    bashcall,
    build,
    cli,
    environment,
    narrowing,
    policy,
    scope,
    selection,
    testregion,
)
from reify_verify.nextest import (  # noqa: E402
    ConfigOrigin,
    ConfirmPaths,
    ConfirmRecording,
    NextestConfig,
    PassKind,
    PassSpec,
    TestRunner,
)
from reify_verify.plan import (  # noqa: E402
    NextestBuild,
    NextestFlags,
    NextestRun,
    Packages,
    Refused,
    Workspace,
)
from reify_verify.policy import HeavyPartition, Profile, Role  # noqa: E402
from reify_verify.programs import PassFiles, PassName  # noqa: E402

LINT_ALL_INFRA = ["lint", "--scope", "all", "--include-infra", "--print-plan"]
GUI_CRATE = Packages((narrowing.GUI_CRATE,))
OVERRIDE_CONFIG = NextestConfig("/caller/nextest.toml", ConfigOrigin.OVERRIDE)
RECORDING = ConfirmRecording("j.xml", ((Profile.DEBUG, ConfirmPaths("m.txt", "s.json")),))
DEBUG_FILES = PassFiles(PassName.DEBUG)

# The region_inputs walls, each distinct, so a rendered step names the wall it took.
REGION_WALLS = MappingProxyType(
    {
        "profile": MappingProxyType({Profile.DEBUG: "60m", Profile.RELEASE: "90m"}),
        "build": MappingProxyType({Profile.DEBUG: "41m", Profile.RELEASE: "42m"}),
        "gui_feature": "30m",
        "gui_feature_build": "43m",
        "list": "11m",
    }
)


def flags(**overrides) -> NextestFlags:
    """A pass's flags: heavy included over the filter "H", no ids, nothing ignored, fail-fast."""
    fields = dict(
        heavy=HeavyPartition.INCLUDED, heavy_filter="H", run_ignored=False, no_fail_fast=False,
        test_threads=None, retry_ids=(),
    )
    fields.update(overrides)
    return NextestFlags(**fields)


def nextest_run(**overrides) -> NextestRun:
    """The run of the debug pass's built programs."""
    fields = dict(files=DEBUG_FILES, flags=flags(), wall="60m", prio="", config_file="c.toml")
    fields.update(overrides)
    return NextestRun(**fields)


def nextest_build(**overrides) -> NextestBuild:
    """The build of the debug pass's named programs over the workspace."""
    fields = dict(
        files=DEBUG_FILES, selector=Workspace(), release=False, features=(), wall="60m", prio="",
        config_file="c.toml",
    )
    fields.update(overrides)
    return NextestBuild(**fields)


def debug_spec(**overrides) -> PassSpec:
    """The debug profile pass over one package, under its run, build and list walls."""
    fields = dict(
        kind=PassKind.PROFILE, profile=Profile.DEBUG, selector=Packages(("reify-doc",)),
        wall="60m", build_wall="45m", list_wall="10m",
    )
    fields.update(overrides)
    return PassSpec(**fields)


def recording_runner(**overrides) -> TestRunner:
    """The offline lane's runner: --no-fail-fast, recording its failing ids, on the caller's config."""
    fields = dict(
        prio="", test_threads=None, config=OVERRIDE_CONFIG, heavy_filter="H",
        no_fail_fast=True, confirm=RECORDING,
    )
    fields.update(overrides)
    return TestRunner(**fields)


def region_walls(**overrides) -> testregion.PassWalls:
    """REGION_WALLS as the region's PassWalls, with `overrides`."""
    fields = dict(REGION_WALLS)
    fields.update(overrides)
    return testregion.PassWalls(**fields)


def region_inputs(role: Role, raw_env=None, **overrides) -> testregion.RegionInputs:
    """A print-mode region over both profiles that reaches reify-gui, under `raw_env` as both envs."""
    env = base_env() if raw_env is None else raw_env
    fields = dict(
        role_policy=policy.ROLE_TABLE[role],
        profiles=(Profile.DEBUG, Profile.RELEASE),
        debug_selector=Workspace(),
        release_declared=("reify-doc",),
        release_delta_skips=False,
        reaches_gui=True,
        walls=region_walls(),
        prio="",
        test_threads=None,
        heavy_filter="H",
        executing=False,
        raw_env=env,
        planning_env=env,
        repo_root=REPO_ROOT,
    )
    fields.update(overrides)
    return testregion.RegionInputs(**fields)


def lint_inputs(env) -> build.PlanInputs:
    """PlanInputs for `verify.sh lint --scope all --include-infra`, resolved as the stages resolve them.

    A lint plan has no test region. The role must not be SELECTIVE: its
    selected leaves would need the git-env scrub prefix, which build resolves
    privately.
    """
    invocation = cli.parse_invocation(list(LINT_ALL_INFRA), env)
    if invocation.action is None:
        raise AssertionError("LINT_ALL_INFRA names no action")
    role_policy = policy.ROLE_TABLE[invocation.role]
    if role_policy.infra_tier is policy.InfraTier.SELECTIVE:
        raise AssertionError(f"role {invocation.role.value} is SELECTIVE")
    planning = environment.build(invocation.role, role_policy, env, REPO_ROOT).planning
    decision, _ = scope.decide(invocation, REPO_ROOT, env)
    selected, _ = selection.select_infra(decision, REPO_ROOT, planning)
    narrowed, _ = narrowing.narrow(decision, invocation.narrow, REPO_ROOT, planning)
    families = build.Families.of(invocation.action)
    arm = build.VitestArm.of(families, narrowed, planning, role_policy, env)
    if isinstance(arm, Refused):
        raise AssertionError(f"premise: the vitest arm resolves\n{arm.lines}")
    vitest, _ = arm
    walls, _ = build.Walls.resolve(role_policy, env)
    prio = policy.resolve_prio(
        role_policy,
        invocation.role.value,
        shutil.which("nice", path=env.get("PATH")) is not None,
        shutil.which("ionice", path=env.get("PATH")) is not None,
    )
    return build.PlanInputs(
        families=families,
        include_infra=invocation.include_infra,
        decision=decision,
        narrowing=narrowed,
        selection=selected,
        role_policy=role_policy,
        cargo_prio=prio.prefix,
        walls=walls,
        heavy_filter=bashcall.read_export(build.HEAVY_FILTER, REPO_ROOT, env),
        node_lane=build.NodeLane.compose(families, decision, vitest),
        infra_suite_active=False,
        git_env_scrub_prefix=None,
        test_region=None,
        caller_names_mesh_worker=False,
    )
