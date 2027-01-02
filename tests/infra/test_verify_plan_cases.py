#!/usr/bin/env python3
"""
test_verify_plan_cases.py — what the gate plans, case by case (S18 ζ, task 9112;
PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md D8, D13).

Each case runs one scenario through scripts/verify.sh, executed as
dark-factory and the hooks execute it, in the shared clone of the tree under
test, and asserts the case's own expectations of the outcome: its exit code,
the start of its first stdout line, texts its stdout holds and lacks, and
texts its stderr holds (in this order) and lacks. A case states the shape it
is named for, so a planner change that stops reaching that shape reds here.
This module never imports reify_verify.

The cases began as the premises of the plan-parity members (S18 γ1/γ2, tasks
9098 and 9099), which checked them on bash's side before comparing bash's
plan with verify.py's byte for byte. The cutover made verify.sh a shim that
execs verify.py, so the comparison retired and the premises are the pins.
The scenario corpus lives in tests/infra/verify_scenarios.py.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_plan_cases.sh.
"""

import glob
import itertools
import json
import os
import re
import shlex
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import partial
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from scope_record_harness import (  # noqa: E402
    CONCURRENT_READS,
    NARROWING_HEADER,
    Clone,
    InClone,
    Outcome,
    discard_clone,
    header_fields,
    run_command,
)
from verify_scenarios import (  # noqa: E402
    CHANGED_PATH_FIXTURES,
    GRID_ROLES,
    NEXTEST_ABSENT_PROBE,
    PLAN_HEADER,
    Scenario,
    nextest_env,
    path_farm,
    prepared,
    shared_env,
    stage_written,
    toolchain_env,
    write_stub,
)
from infra_test_map import map_rows  # noqa: E402

PLAN_ACTIONS = ("lint", "typecheck")
TEST_ACTIONS = ("test", "all")
PROFILE_ARGS = ((), ("--profile", "debug"), ("--profile", "release"), ("--profile", "both"))
RUST_CHANGE = "crates/reify-doc/src/lib.rs"
GUI_CHANGE = "gui/src/editor/foo.ts"
DOCS_CHANGE = "docs/note.md"
EMPTY_PLAN = "# (no commands — nothing to verify for this action/scope)"
ENVIRONMENT_MARKER = "# --- environment"
COMMANDS_MARKER = "# --- commands"
LINT_ALL = ("lint", "--scope", "all", "--print-plan")
TEST_ALL_PLAN = ("test", "--scope", "all", "--print-plan")
RUN_ALL = "tests/infra/run_all.sh"
FAILED_ONLY = {"REIFY_VERIFY_RETRY_SCOPE": "failed_only"}


def tearDownModule():
    discard_clone()


def role_label(role) -> str:
    return role or "task"


# The profile each role plans when no --profile is given.
ROLE_DEFAULT_PROFILE = {None: "debug", "merge": "both", "offline": "both", "background": "both"}
WALL = re.compile(r"timeout --kill-after=60 (\S+) ")


def wall_of(stdout: str, command: str) -> str:
    """The outer wall of the one plan line that runs `command`: the last timeout ahead of it on that line,
    so a guard such as the gui-crate `if test -f …; then` may open the line."""
    walls = [
        found[-1]
        for line in stdout.splitlines()
        if command in line
        for found in [WALL.findall(line[: line.index(command)])]
        if found
    ]
    assert len(walls) == 1, f"{len(walls)} plan lines run {command!r}:\n{stdout}"
    return walls[0]


def plan(label: str, *argv: str, env=None, cwd=None) -> Scenario:
    """`<argv> --print-plan` under the env overrides."""
    return Scenario(label, (*argv, "--print-plan"), dict(env or {}), cwd)


def run_shim(clone: Clone, scenario: Scenario) -> Outcome:
    """`scenario` through the clone's scripts/verify.sh, executed from the scenario's cwd."""
    env, cwd = prepared(clone, scenario)
    shim = os.path.join(".", os.path.relpath(clone.root / "scripts" / "verify.sh", cwd))
    return run_command([shim, *scenario.argv], clone.child_env(env), cwd)


def listed(value: str) -> str:
    """An override's words, as the narrowing header lists them."""
    return ",".join(value.split())


def narrowing_headers(stdout: str) -> list[str]:
    return [line for line in stdout.splitlines() if line.startswith(NARROWING_HEADER)]


def plan_sections(stdout: str) -> dict[str, list[str]]:
    """{header, environment, commands}: stdout split at the two markers, each marker opening its own section."""
    sections = {"header": [], "environment": [], "commands": []}
    current = "header"
    for line in stdout.splitlines():
        if line.startswith(ENVIRONMENT_MARKER):
            current = "environment"
        elif line.startswith(COMMANDS_MARKER):
            current = "commands"
        sections[current].append(line)
    return sections


@dataclass(frozen=True)
class Case:
    """A scenario and what its outcome holds: the exit code, the start of the first stdout line, texts
    stdout holds and lacks, and texts stderr holds (in this order) and lacks."""

    scenario: Scenario
    stdout: tuple[str, ...] = ()
    absent: tuple[str, ...] = ()
    stderr: tuple[str, ...] = ()
    stderr_absent: tuple[str, ...] = ()
    first_line: str | None = None
    exit_code: int = 0


class PlanCases(InClone):
    """Cases checked in the clone's current state; each test has a scratch directory."""

    def setUp(self):
        super().setUp()
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)

    def outcomes(self, scenarios) -> list[Outcome]:
        """Each scenario's outcome, planned concurrently: a plan never mutates the clone."""
        with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
            return list(pool.map(partial(run_shim, self.clone), scenarios))

    def check(self, *cases: Case) -> list[Outcome]:
        outcomes = self.outcomes(case.scenario for case in cases)
        for case, outcome in zip(cases, outcomes):
            self.check_outcome(case, outcome)
        return outcomes

    def check_outcome(self, case: Case, outcome: Outcome):
        label = case.scenario.label
        with self.subTest(label):
            self.assertEqual(outcome.returncode, case.exit_code, f"exit code [{label}]\n{outcome.stderr}")
            if case.first_line is not None:
                first = next(iter(outcome.stdout.splitlines()), "")
                self.assertEqual(first[: len(case.first_line)], case.first_line, f"first stdout line [{label}]")
            for text in case.stdout:
                self.assertIn(text, outcome.stdout, f"[{label}]")
            for text in case.absent:
                self.assertNotIn(text, outcome.stdout, f"[{label}]")
            position = 0
            for text in case.stderr:
                found = outcome.stderr.find(text, position)
                self.assertNotEqual(found, -1, f"stderr holds {text!r}, in order [{label}]\n{outcome.stderr}")
                position = found + len(text)
            for text in case.stderr_absent:
                self.assertNotIn(text, outcome.stderr, f"stderr [{label}]")

    def each_action(self, label, argv, actions, env=None, **expect) -> tuple[Case, ...]:
        """One case per action: `<action> <argv> --print-plan` under `env`, each expecting `expect`."""
        return tuple(Case(plan(f"{label} ({action})", action, *argv, env=env), **expect) for action in actions)


# --- the environment section: cargo env, loader path, jobserver ---

TASK_FIFO = "REIFY_JOBSERVER_TASK_FIFO"
MERGE_FIFO = "REIFY_JOBSERVER_MERGE_FIFO"
BOOT_ID = Path("/proc/sys/kernel/random/boot_id")
FOREIGN_BOOT_ID = "00000000-0000-0000-0000-000000000000"
FIFO_EXPORTED = "export CARGO_MAKEFLAGS="
FIFO_STALE = "WARNING — stale jobserver FIFO"


def host_boot_id() -> str:
    return BOOT_ID.read_text(encoding="utf-8").strip()


def dead_pid() -> int:
    """A pid no process can hold: one above the kernel's pid_max."""
    return int(Path("/proc/sys/kernel/pid_max").read_text(encoding="utf-8")) + 1


class TestEnvironment(PlanCases):
    """The environment section a lint or typecheck plan prints, and the warnings beside it."""

    def check_env(self, label, env=None, stdout=(), stderr=()):
        self.check(*self.each_action(label, ("--scope", "all"), PLAN_ACTIONS, env, stdout=stdout, stderr=stderr))

    def home(self, name, cargo_env=None) -> dict:
        """A scratch HOME, with `cargo_env` as its ~/.cargo/env, and the real toolchain."""
        home = self.scratch / name
        home.mkdir()
        if cargo_env is not None:
            (home / ".cargo").mkdir()
            (home / ".cargo" / "env").write_text(cargo_env, encoding="utf-8")
        return {"HOME": str(home), **toolchain_env()}

    def fifo(self, name, stamp=None) -> str:
        fifo = self.scratch / name
        os.mkfifo(fifo)
        if stamp is not None:
            Path(f"{fifo}.owner").write_text(stamp, encoding="utf-8")
        return str(fifo)

    def test_pinned_missing_fifo(self):
        self.check_env("FIFO knobs pinned to a missing path", stdout=(" FIFO) — cargo uses its own job pool",))

    def test_home_without_cargo_env(self):
        self.check_env("no ~/.cargo/env", self.home("bare"), stdout=("# # ~/.cargo/env not found",))

    def test_cargo_env_delta_reaches_the_plan(self):
        bin_dir = self.scratch / "cargo-env-bin"
        bin_dir.mkdir()
        cargo_env = (
            "export REIFY_PARITY_CARGO_ENV_PROBE=sourced\n"
            f"export PATH=\"{bin_dir}:$PATH\"\n"
            f"export LD_LIBRARY_PATH=\"{self.scratch}/from-cargo-env\"\n"
        )
        env = self.home("cargo", cargo_env)
        self.check_env(
            "~/.cargo/env sourced",
            env,
            stdout=(f"# . {env['HOME']}/.cargo/env", f"AMBIENT_LD_LIBRARY_PATH={self.scratch}/from-cargo-env"),
        )

    def test_ambient_loader_path(self):
        ambient = f"{self.scratch}/ambient"
        self.check_env("ambient LD_LIBRARY_PATH", {"LD_LIBRARY_PATH": ambient}, stdout=(f":{ambient}\n",))

    def test_fifo_owner_stamps(self):
        boot = host_boot_id()
        live = os.getpid()
        exported, stale = {"stdout": (FIFO_EXPORTED,)}, {"stderr": (FIFO_STALE,)}
        cases = (
            ("no owner stamp", None, {}, exported),
            ("live owner", f"{live} {boot}\n", {}, exported),
            ("dead owner", f"{dead_pid()} {boot}\n", {}, stale),
            ("live owner of another boot", f"{live} {FOREIGN_BOOT_ID}\n", {}, stale),
            ("malformed pid", f"12x {boot}\n", {}, exported),
            ("stamp without a newline", f"{dead_pid()} {boot}", {}, exported),
            ("stale stamp, probe skipped", f"{dead_pid()} {boot}\n",
             {"REIFY_JOBSERVER_SKIP_LIVENESS_PROBE": "1"}, exported),
        )
        for n, (label, stamp, extra, expect) in enumerate(cases):
            fifo = self.fifo(f"fifo-{n}", stamp)
            self.check_env(f"task FIFO: {label}", {TASK_FIFO: fifo, **extra}, **expect)

    def test_merge_role_live_fifo(self):
        fifo = self.fifo("merge-fifo", f"{os.getpid()} {host_boot_id()}\n")
        self.check_env(
            "merge FIFO live",
            {"DF_VERIFY_ROLE": "merge", MERGE_FIFO: fifo},
            stdout=(f"export CARGO_MAKEFLAGS=--jobserver-auth=fifo:{fifo}",),
        )

    def test_offline_role(self):
        self.check_env("offline role", {"DF_VERIFY_ROLE": "offline"}, stdout=("(offline role — ",))

    def test_host_default_fifo(self):
        self.check_env("host default FIFO", {TASK_FIFO: None, MERGE_FIFO: None}, stdout=("/tmp/reify-jobserver-task",))


# --- lint and typecheck plans ---

INFRA_MAPPED_DOCS = "docs/notes/verify-pipeline-knobs.md"
POLICY_LEAF = "( for _vt in tests/infra/test_verify_policy.sh; do "
MEMBER_EXIT_ARM = (
    '|| { _vrc=$?; echo "verify.sh: infra member $_vt exited rc=$_vrc'
    '$(if [ "$_vrc" -gt 128 ] && _vsig=$(kill -l "$_vrc" 2>/dev/null); then printf " (signal %s)" "$_vsig"; fi)"'
    ' >&2 || true; exit "$_vrc"; }'
)


def _leaf_tail(secs: int) -> str:
    """How a leaf loop starts each member: the test-unit runner, given the loop's wall in seconds."""
    runner = f'bash scripts/run-test-unit.sh --class infra --unit "$_vt" --attempt 1 --limit {secs} -- bash "$_vt"'
    return f" -u REIFY_VERIFY_EVENT_LOG {runner} {MEMBER_EXIT_ARM}; done )"


LEAF_TAIL = _leaf_tail(600)
LONG_LEAF_TAIL = _leaf_tail(1800)
LD_SCRUB = 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; '
PLAIN_GUI_PROJECT = f"{LD_SCRUB}if test -d gui; then (cd gui && "
FULL_GUI_SUITE = "../scripts/gui-vitest-run.sh'); fi"
VALID_GUI_SPECS = "src/__tests__/a.test.ts src/__tests__/b.test.ts"
GUI_SPECS_REJECTED = "REIFY_GUI_RETRY_SPECS contains characters outside [A-Za-z0-9._/ -]"
GUI_FEATURE_CLIPPY = "cargo clippy -p reify-gui --features gui"
GUI_FEATURE_LINT = f"{GUI_FEATURE_CLIPPY} --all-targets -- -D warnings"
SIDECAR_PLACEHOLDER = "./scripts/ensure-gui-sidecar-placeholder.sh && "
LEGACY_GUI_FEATURE_CHECK = "cargo check -p reify-gui --features gui"


class TestCommands(PlanCases):
    """Lint and typecheck plans: scope, narrowing and the changed path decide the commands."""

    def test_scope_all_under_each_role(self):
        """Each role's header names the role, scope all and the role's default profile."""
        self.check(*(
            case
            for role in GRID_ROLES
            for case in self.each_action(
                f"--scope all role={role_label(role)}", ("--scope", "all", "--include-infra"), PLAN_ACTIONS,
                {"DF_VERIFY_ROLE": role},
                first_line=PLAN_HEADER,
                stdout=(
                    f" profile={ROLE_DEFAULT_PROFILE[role]} scope=all include_infra=1 ",
                    f" role={role_label(role)}\n",
                ),
            )
        ))

    def test_staged_rust_change(self):
        self.clone.stage(RUST_CHANGE)
        self.check(
            *self.each_action("staged rust change", ("--scope", "staged"), PLAN_ACTIONS, stdout=("NARROW_ACTIVE=0",)),
            *self.each_action(
                "staged rust change --narrow", ("--scope", "staged", "--narrow"), PLAN_ACTIONS,
                stdout=("NARROW_ACTIVE=1", " -p reify-doc"),
            ),
        )

    def test_branch_rust_change(self):
        self.clone.start_branch()
        self.clone.stage(RUST_CHANGE)
        self.check(*self.each_action("branch rust change", ("--scope", "branch"), PLAN_ACTIONS,
                                     stdout=("NARROW_ACTIVE=1",)))

    def test_affected_crates_overrides(self):
        self.clone.stage(RUST_CHANGE)
        self.check(*(
            case
            for value in ("reify-cli reify-eval", "reify-cli\nreify-eval", "ALL", "bad*name", "  ")
            for case in self.each_action(
                f"REIFY_AFFECTED_CRATES_OVERRIDE={value!r}", ("--scope", "staged", "--narrow"), PLAN_ACTIONS,
                {"REIFY_AFFECTED_CRATES_OVERRIDE": value},
                stdout=(f"affected={listed(value)} closure={listed(value)} from_diff=0",),
            )
        ))

    def test_the_narrowing_header_is_one_line(self):
        self.clone.stage(RUST_CHANGE)
        override = {"REIFY_AFFECTED_CRATES_OVERRIDE": "reify-cli\nreify-eval"}
        overridden, from_diff = self.check(
            Case(plan("newline-separated override", "lint", "--scope", "staged", "--narrow", env=override)),
            Case(plan("from-diff closure", "lint", "--scope", "staged", "--narrow")),
        )
        for label, outcome in (("override", overridden), ("from diff", from_diff)):
            with self.subTest(label):
                self.assertEqual(len(narrowing_headers(outcome.stdout)), 1, outcome.stdout)
                sections = plan_sections(outcome.stdout)
                bare = [line for line in sections["header"] + sections["environment"] if not line.startswith("#")]
                self.assertEqual(bare, [], "no bare continuation line above the commands")
        self.assertEqual(
            narrowing_headers(overridden.stdout),
            ["# narrowing — NARROW_ACTIVE=1 affected=reify-cli,reify-eval closure=reify-cli,reify-eval from_diff=0"],
        )

    def test_gui_only_change(self):
        self.clone.stage(GUI_CHANGE)
        self.check(*self.each_action("gui-only change", ("--scope", "staged"), PLAN_ACTIONS,
                                     stdout=("RUN_RUST=0 RUN_GUI=1",)))

    def test_docs_only_change(self):
        self.clone.stage(DOCS_CHANGE)
        self.check(*self.each_action("docs-only change", ("--scope", "staged"), PLAN_ACTIONS, stdout=(EMPTY_PLAN,)))

    def test_valid_timeout_knobs_reach_their_walls(self):
        lint, typecheck = self.check(*self.each_action(
            "valid timeout knobs", ("--scope", "all"), PLAN_ACTIONS,
            {"REIFY_VERIFY_CLIPPY_TIMEOUT": "7m", "REIFY_VERIFY_CHECK_TIMEOUT": "11m"},
            stderr_absent=("WARNING",),
        ))
        self.assertEqual(wall_of(lint.stdout, "cargo clippy --workspace"), "7m")
        self.assertEqual(wall_of(typecheck.stdout, "cargo check --workspace --tests"), "11m")

    def test_gui_feature_lint_pass_is_clippy(self):
        """The gui-feature static pass is clippy, so the `#[cfg(feature = "gui")]` code the workspace pass cannot
        see is linted, not only type-checked. It runs under the clippy knob's wall, and the test action plans none."""
        lint, everything, walled, _ = self.check(
            Case(plan("lint --scope all", "lint", "--scope", "all"), absent=(LEGACY_GUI_FEATURE_CHECK,)),
            Case(plan("all --scope all", "all", "--scope", "all"), absent=(LEGACY_GUI_FEATURE_CHECK,)),
            Case(plan("lint --scope all, clippy wall 7m", "lint", "--scope", "all",
                      env={"REIFY_VERIFY_CLIPPY_TIMEOUT": "7m"})),
            Case(plan("test --scope all", "test", "--scope", "all"), absent=(GUI_FEATURE_CLIPPY,)),
        )
        for label, outcome in (("lint", lint), ("all", everything)):
            with self.subTest(label):
                lines = [line for line in outcome.stdout.splitlines() if GUI_FEATURE_LINT in line]
                self.assertEqual(len(lines), 1, outcome.stdout)
                self.assertIn(SIDECAR_PLACEHOLDER, lines[0])
        self.assertEqual(wall_of(walled.stdout, GUI_FEATURE_CLIPPY), "7m")

    def test_test_only_knobs_leave_lint_unchanged(self):
        plain, heavy, threads = self.check(
            Case(plan("plain lint", "lint", "--scope", "all")),
            Case(plan("lint, heavy excluded", "lint", "--scope", "all", env={"REIFY_GATE_EXCLUDE_HEAVY": "1"})),
            Case(plan("lint --test-threads=3", "lint", "--scope", "all", "--test-threads=3")),
        )
        self.assertEqual(heavy.stdout, plain.stdout, "the heavy knob leaves lint alone")
        self.assertEqual(threads.stdout, plain.stdout, "--test-threads leaves lint alone")

    def test_each_changed_path_plans_one_staged_decision(self):
        """Each S22 B14 changed path, staged alone, plans scope=staged, and lint and test share its scope decision.

        What each path decides is test_verify_scope.sh's to pin, in its hermetic fixture.
        """
        for path in CHANGED_PATH_FIXTURES:
            self.clone.reset()
            stage_written(self.clone, path)
            lint, test = self.check(*(
                Case(plan(f"{action} staged {path}", action, "--scope", "staged", "--include-infra"),
                     first_line=PLAN_HEADER, stdout=(" scope=staged ",))
                for action in ("lint", "test")
            ))
            self.assertEqual(header_fields(lint.stdout), header_fields(test.stdout), f"scope decision [{path}]")


# --- test and all plans that hold no test region (RUN_RUST=0) ---


class TestRegionFree(PlanCases):
    """Test and all plans with no Rust to run: the empty plan, the node lane and the selective infra leaf."""

    def test_empty_diff_under_each_profile(self):
        self.clone.start_branch()
        self.check(*(
            Case(plan(f"{action} --scope {scope} {' '.join(profile)} role={role_label(role)}",
                      action, "--scope", scope, *profile, env={"DF_VERIFY_ROLE": role}),
                 stdout=("RUN_RUST=0", EMPTY_PLAN))
            for action, scope, role, profile in itertools.product(
                TEST_ACTIONS, ("staged", "branch"), (None, "offline"), PROFILE_ARGS
            )
        ))

    def test_gui_only_change_runs_the_plain_node_lane(self):
        self.clone.stage(GUI_CHANGE)
        cases = self.each_action("gui-only change", ("--scope", "staged"), TEST_ACTIONS,
                                 stdout=("RUN_RUST=0 RUN_GUI=1", FULL_GUI_SUITE))
        for case, outcome in zip(cases, self.check(*cases)):
            self.assertTrue(
                any(line.startswith(PLAIN_GUI_PROJECT) for line in outcome.stdout.splitlines()),
                f"[{case.scenario.label}] the gui project is a foreground step of its own",
            )

    def test_gui_retry_specs(self):
        self.clone.stage(GUI_CHANGE)
        self.check(
            *self.each_action(
                "valid REIFY_GUI_RETRY_SPECS", ("--scope", "staged"), TEST_ACTIONS,
                {"REIFY_GUI_RETRY_SPECS": VALID_GUI_SPECS},
                stdout=(f"../scripts/gui-vitest-run.sh {VALID_GUI_SPECS}'",),
            ),
            *(
                case
                for value in ("$(x)", "--run")
                for case in self.each_action(
                    f"rejected REIFY_GUI_RETRY_SPECS={value!r}", ("--scope", "staged"), TEST_ACTIONS,
                    {"REIFY_GUI_RETRY_SPECS": value}, stdout=(FULL_GUI_SUITE,), stderr=(GUI_SPECS_REJECTED,),
                )
            ),
        )

    def test_selective_infra_leaf(self):
        self.clone.stage(INFRA_MAPPED_DOCS)
        self.check(
            *self.each_action("infra-mapped docs path", ("--scope", "staged"), TEST_ACTIONS,
                              stdout=("RUN_RUST=0", POLICY_LEAF, LEAF_TAIL)),
            *self.each_action("infra-mapped docs path, offline role", ("--scope", "staged"), TEST_ACTIONS,
                              {"DF_VERIFY_ROLE": "offline"}, stdout=("RUN_RUST=0", POLICY_LEAF)),
            *self.each_action("infra-mapped docs path inside an infra suite", ("--scope", "staged"), TEST_ACTIONS,
                              {"REIFY_INFRA_SUITE_ACTIVE": "1"}, stdout=(EMPTY_PLAN,)),
        )

    def test_a_test_cache_session_changes_no_plan(self):
        session = {
            "DF_VERIFY_UNITS": "/nonexistent/client",
            "DF_VERIFY_UNITS_SESSION": "/nonexistent/session",
            "DF_VERIFY_UNITS_ON": "rust,infra",
        }
        for label, argv in (
            ("the merge gate", ("all", "--scope", "all", "--include-infra")),
            ("selected leaves", ("test", "--scope", "staged")),
        ):
            if argv[0] == "test":
                self.clone.stage(INFRA_MAPPED_DOCS)
            role = {"DF_VERIFY_ROLE": "merge" if argv[0] == "all" else "task"}
            without, within = self.check(
                Case(plan(label, *argv, env=role), stdout=("scripts/run-test-unit.sh",)),
                Case(plan(f"{label}, in a session", *argv, env={**role, **session})),
            )
            self.assertEqual(within.stdout, without.stdout, label)


# --- the lane outputs infra members read are made before any infra step ---

# The gitignored lane outputs verify_semaphore_e2e_lib.sh's require_lane_preflight_outputs reads, and never makes;
# test_verify_semaphore_e2e_slot.sh calls it.
LANE_PREFLIGHT_OUTPUTS = ("./scripts/tree-sitter-generate.sh", "./scripts/ensure-gui-sidecar-placeholder.sh")
SELECTIVE_LOOP = "( for _vt in "
# A source scripts/verify-pipeline-infra-tests.txt maps to that member.
SEMAPHORE_E2E_SOURCE = "tests/infra/verify_semaphore_e2e_lib.sh"
SEMAPHORE_E2E = "tests/infra/test_verify_semaphore_e2e_slot.sh"
STAGED_TEST_PLAN = ("test", "--scope", "staged", "--print-plan")


def map_sources_selecting(root: Path, member: str) -> dict[str, tuple[str, ...]]:
    """{source: its globs that select `member`}: each scripts/verify-pipeline-infra-tests.txt row whose glob,
    expanded under `root` as the selective loop expands it, names `member`. The rows are read through
    infra_test_map.map_rows, the planner's own row grammar, never parsed here."""
    sources: dict[str, list[str]] = {}
    for source, pattern in map_rows(root):
        if member in glob.glob(pattern, root_dir=root):
            sources.setdefault(source, []).append(pattern)
    return {source: tuple(patterns) for source, patterns in sources.items()}


class TestInfraAfterPreflight(PlanCases):
    """Every role's test and all plans make the lane preflight outputs before their first infra step."""

    def assert_outputs_precede_the_first_infra_step(self, label: str, stdout: str):
        commands = plan_sections(stdout)["commands"]
        infra = next(
            (index for index, line in enumerate(commands) if SELECTIVE_LOOP in line or RUN_ALL in line), None
        )
        self.assertIsNotNone(infra, f"[{label}] the plan holds an infra step\n{stdout}")
        for output in LANE_PREFLIGHT_OUTPUTS:
            first = next((index for index, line in enumerate(commands) if output in line), None)
            self.assertIsNotNone(first, f"[{label}] the plan runs {output}\n{stdout}")
            self.assertLess(
                first, infra,
                f"[{label}] {output} first runs at commands line {first}, after the first infra step"
                f" at line {infra}",
            )

    def assert_a_selective_loop_runs_the_member(self, label: str, patterns: tuple[str, ...], stdout: str):
        """`patterns` are the map globs that select the member: the plan prints the glob, not the member's path."""
        loops = tuple(f"{SELECTIVE_LOOP}{pattern}; do " for pattern in patterns)
        self.assertTrue(
            any(loop in stdout for loop in loops), f"[{label}] a selective loop runs one of {patterns}\n{stdout}"
        )

    def sources_selecting_the_member(self) -> dict[str, tuple[str, ...]]:
        sources = map_sources_selecting(self.clone.root, SEMAPHORE_E2E)
        self.assertIn(SEMAPHORE_E2E_SOURCE, sources, "premise: the map pairs the member with a known source")
        return sources

    def shim_reading_index(self, argv, env) -> Outcome:
        """`argv` through the clone's verify.sh, as run_shim runs a scenario, reading the index `env` names."""
        return run_shim(self.clone, Scenario("staged alone", tuple(argv), {"GIT_INDEX_FILE": env["GIT_INDEX_FILE"]}))

    def test_the_lane_preflight_outputs_precede_every_infra_step(self):
        patterns = self.sources_selecting_the_member()[SEMAPHORE_E2E_SOURCE]
        self.clone.start_branch()
        self.clone.stage(SEMAPHORE_E2E_SOURCE)
        cells = tuple(itertools.product(GRID_ROLES, TEST_ACTIONS))
        outcomes = self.check(*(
            Case(plan(f"{action} --scope branch --include-infra role={role_label(role)}",
                      action, "--scope", "branch", "--include-infra", env={"DF_VERIFY_ROLE": role}))
            for role, action in cells
        ))
        for (role, action), outcome in zip(cells, outcomes):
            label = f"role={role_label(role)} action={action}"
            with self.subTest(label):
                self.assert_outputs_precede_the_first_infra_step(label, outcome.stdout)
                if role is None:
                    self.assert_a_selective_loop_runs_the_member(label, patterns, outcome.stdout)

    def test_each_map_source_of_the_member_plans_the_outputs_first(self):
        """Each infra-map source that selects the member, staged alone, plans both outputs before its first infra
        step, so no inert source can select the member into a plan without the static gates."""
        sources = self.sources_selecting_the_member()
        outcomes = self.clone.read_each_staged_alone(sorted(sources), STAGED_TEST_PLAN, run=self.shim_reading_index)
        for source, outcome in outcomes.items():
            label = f"test --scope staged, {source} staged alone"
            with self.subTest(label):
                self.assertEqual(outcome.returncode, 0, f"exit code [{label}]\n{outcome.stderr}")
                self.assert_outputs_precede_the_first_infra_step(label, outcome.stdout)
                self.assert_a_selective_loop_runs_the_member(label, sources[source], outcome.stdout)


# --- what verify does before it plans ---

# _resolve_timeout_knob's call order.
TIMEOUT_KNOBS = (
    "REIFY_VERIFY_TEST_TIMEOUT",
    "REIFY_VERIFY_TEST_TIMEOUT_RELEASE",
    "REIFY_VERIFY_TEST_BUILD_TIMEOUT",
    "REIFY_VERIFY_PREBUILD_TIMEOUT",
    "REIFY_VERIFY_CLIPPY_TIMEOUT",
    "REIFY_VERIFY_GUI_FEATURE_TEST_TIMEOUT",
    "REIFY_VERIFY_CHECK_TIMEOUT",
)
NEXTEST_NOT_INSTALLED = "cargo-nextest is not installed"
NEXTEST_INSTALL_HINT = "cargo install cargo-nextest --locked"
# The present-but-failing stub prints these lines, then a blank one that $(…) strips.
STUB_PROBE_LINES = ("error: the stub nextest probe failed", "  caused by: a stub")
PROBE_EXHAUSTED = (
    "cargo-nextest is installed but the availability probe (`cargo nextest --version`) "
    "failed persistently across 3/3 retries (4 probes total, including the initial attempt; "
    "last retry rc=101)"
)


def not_found_next_to(lib, script="verify.sh", exit_code=1):
    """The load-time guard `script` holds for `lib`: its exit code and its not-found line."""
    return lib, exit_code, f"{script}: ERROR — {lib} not found next to {script}"


def slot_acquire_refusal(lib):
    """lib_slot_acquire.sh's guard: exit 1 and its line, which names the lib's absolute path."""
    return lib, 1, f"lib_slot_acquire.sh: required lib not found next to script: {{root}}/{lib}"


def bashcall_refusal(lib, function):
    """The planner's refusal when its call of `lib`'s `function` finds no `lib`."""
    return lib, 1, (
        f"verify.sh: ERROR — {lib}::{function} exited 1 "
        f"(bashcall: line 1: {{root}}/{lib}: No such file or directory"
    )


ENTRY_SCRIPT = "scripts/verify.sh"
# Each *.sh the planner declares (--print-gates) whose absence refuses the plan, transitive libs included:
# (deleted path, the exit code, the refusal line, with {root} the clone's physical root).
# Every other declared *.sh but the entry script, deleted, leaves the plan planning.
MISSING_LIB_REFUSALS = (
    not_found_next_to("scripts/occt-scope-lib.sh"),
    not_found_next_to("scripts/release-scope-lib.sh"),
    not_found_next_to("scripts/affected-crates-lib.sh", "release-scope-lib.sh", exit_code=2),
    not_found_next_to("scripts/lib_test_semaphore.sh"),
    not_found_next_to("scripts/lib_slot_acquire.sh", "lib_test_semaphore.sh"),
    slot_acquire_refusal("scripts/lib_clock_stop.sh"),
    slot_acquire_refusal("scripts/lib_event_log.sh"),
    not_found_next_to("scripts/cpu-admit.sh"),
    not_found_next_to("scripts/heavy-test-filter-lib.sh"),
    not_found_next_to("scripts/lib_git_env_scrub.sh"),
    bashcall_refusal("scripts/lib_native_ld_path.sh", "native_ld_path_dirs"),
)
HEAVY_FILTER_LIB = "scripts/heavy-test-filter-lib.sh"
HEAVY_FILTER_EXPORT = re.compile(r"^export REIFY_HEAVY_NEXTEST_FILTER=.*$", re.MULTILINE)
EMPTY_HEAVY_FILTER = (
    "verify.sh: ERROR — REIFY_HEAVY_NEXTEST_FILTER empty after sourcing heavy-test-filter-lib.sh"
)
PATH_ATTRIBUTION = "scripts/reify_path_attribution.py"
PATH_ATTRIBUTION_INTERNAL_ERROR = (
    "verify.sh: ERROR — internal: ModuleNotFoundError: No module named 'reify_path_attribution'"
)


def lint_all(label, env=None, argv=LINT_ALL, cwd=None) -> Scenario:
    return Scenario(label, argv, dict(env or {}), cwd)


def prio_warning(role, has_nice):
    """The CARGO_PRIO warning for `role` on a host without ionice (and, unless has_nice, without nice)."""
    if has_nice:
        return None if role == "merge" else f"WARNING — ionice not found; {role} role using nice only"
    missing = "nice" if role == "merge" else "nice/ionice"
    return f"WARNING — {missing} not found; {role} role running at normal priority"


def probe_failing_first(counter: Path, failures: int) -> str:
    """A nextest_env probe body that fails its first `failures` runs and then passes, counting runs in `counter`."""
    return (
        f'    n=$(($(cat "{counter}" 2>/dev/null || echo 0) + 1))\n'
        f'    echo "$n" > "{counter}"\n'
        f'    if [ "$n" -le {failures} ]; then echo "error: failing probe $n" >&2; exit 101; fi\n'
        "    echo 'cargo-nextest 0.9.0'\n    exit 0\n"
    )


def cargo_home(directory: Path, cargo_nextest: bool) -> str:
    """A scratch CARGO_HOME at `directory` whose bin/ holds a stub cargo-nextest iff `cargo_nextest`."""
    (directory / "bin").mkdir(parents=True)
    if cargo_nextest:
        write_stub(directory / "bin" / "cargo-nextest", "exit 0\n")
    return str(directory)


class TestStartup(PlanCases):
    """What verify does before it plans: knob and priority warnings, scope notices, the nextest availability
    probe (an absent or broken cargo-nextest refuses), and the load-time refusals."""

    def test_bogus_timeout_knobs(self):
        cases = []
        for role in ("task", "merge"):
            for knob in TIMEOUT_KNOBS:
                cases.append(Case(
                    lint_all(f"{knob}=bogus role={role}", {"DF_VERIFY_ROLE": role, knob: "bogus"}),
                    stderr=(f"WARNING: invalid {knob}=bogus; using default ",),
                ))
            cases.append(Case(
                lint_all(f"every timeout knob bogus role={role}",
                         {"DF_VERIFY_ROLE": role, **dict.fromkeys(TIMEOUT_KNOBS, "bogus")}),
                stderr=tuple(f"WARNING: invalid {knob}=bogus; using default " for knob in TIMEOUT_KNOBS),
            ))
        self.check(*cases)

    def test_priority_without_ionice_or_nice(self):
        farms = {True: path_farm(self.scratch, "ionice"), False: path_farm(self.scratch, "ionice", "nice")}
        cases = []
        for role, has_nice in itertools.product(GRID_ROLES, (True, False)):
            named = role_label(role)
            warning = prio_warning(named, has_nice)
            cases.append(Case(
                lint_all(f"no ionice{'' if has_nice else ', no nice'} role={named}",
                         {"DF_VERIFY_ROLE": role, "PATH": farms[has_nice]}),
                stderr=(warning,) if warning else (),
            ))
        self.check(*cases)

    def test_merge_head_forces_scope_all(self):
        self.clone.merge_head().write_text(f"{self.clone.base}\n", encoding="utf-8")
        self.check(Case(
            lint_all("MERGE_HEAD present", argv=("lint", "--scope", "staged", "--print-plan")),
            stderr=("MERGE_HEAD present — forcing --scope all",),
        ))

    def test_merge_head_from_a_foreign_cwd_plans_as_from_the_root(self):
        """PRD §2.4 defect 4's fix: the MERGE_HEAD force is decided against the repo, not the caller's cwd."""
        self.clone.merge_head().write_text(f"{self.clone.base}\n", encoding="utf-8")
        argv = ("lint", "--scope", "staged", "--print-plan")
        notice = ("MERGE_HEAD present — forcing --scope all",)
        from_root, from_scripts = self.check(
            Case(lint_all("MERGE_HEAD present, run from the root", argv=argv), stderr=notice),
            Case(lint_all("MERGE_HEAD present, run from scripts/", argv=argv, cwd="scripts"), stderr=notice),
        )
        self.assertEqual(from_scripts, from_root)

    def test_merge_role_forces_scope_all(self):
        self.check(Case(
            lint_all("merge role, --scope staged", {"DF_VERIFY_ROLE": "merge"},
                     ("lint", "--scope", "staged", "--print-plan")),
            stderr=("DF_VERIFY_ROLE=merge — forcing --scope all",),
        ))

    def test_branch_without_main_fails_wide(self):
        self.clone.git("branch", "-D", "main")
        self.check(Case(
            lint_all("no local main", argv=("lint", "--scope", "branch", "--print-plan")),
            stderr=("could not resolve 'git merge-base main HEAD'",),
        ))

    def test_an_absent_nextest_refuses_in_both_modes(self):
        env = {
            **nextest_env(self.scratch, "absent", NEXTEST_ABSENT_PROBE),
            "CARGO_HOME": cargo_home(self.scratch / "absent-cargo-home", cargo_nextest=False),
        }
        refused = {
            "exit_code": 1,
            "stderr": (NEXTEST_NOT_INSTALLED, NEXTEST_INSTALL_HINT),
            "absent": (PLAN_HEADER, "cargo test "),
        }
        self.check(*(
            Case(plan(f"{action} nextest absent role={role_label(role)}", action, "--scope", "all",
                      env={**env, "DF_VERIFY_ROLE": role}), **refused)
            for action, role in itertools.product(("lint", "test"), GRID_ROLES)
        ))
        ledger, tmpdir = self.scratch / "ledger", self.scratch / "tmp"
        ledger.mkdir()
        tmpdir.mkdir()
        self.check(Case(
            Scenario("execute, nextest absent", ("lint", "--scope", "staged"),
                     {**env, "REIFY_VERIFY_LEDGER_DIR": str(ledger), "TMPDIR": str(tmpdir)}),
            **refused,
        ))

    def test_nextest_probe(self):
        failing = nextest_env(
            self.scratch, "failing",
            f"    printf '%s\\n' {shlex.join(STUB_PROBE_LINES)} '' >&2\n    exit 101\n", cargo_nextest=True,
        )
        counter = self.scratch / "probe-count"
        flaky = nextest_env(self.scratch, "flaky", probe_failing_first(counter, 2), cargo_nextest=True)
        last_counter = self.scratch / "last-retry-count"
        last_retry = nextest_env(self.scratch, "last-retry", probe_failing_first(last_counter, 3), cargo_nextest=True)
        self.check(
            Case(
                lint_all("nextest present but failing", failing), exit_code=1,
                stderr=(PROBE_EXHAUSTED, "Last probe stderr: " + "\n".join(STUB_PROBE_LINES) + "\n"),
            ),
            Case(lint_all("nextest flaky", flaky), first_line=PLAN_HEADER),
            Case(lint_all("nextest recovers on the last retry", last_retry), first_line=PLAN_HEADER),
        )
        self.assertEqual(counter.read_text(encoding="utf-8").strip(), "3", "the flaky probe ran three times, failing twice")
        self.assertEqual(
            last_counter.read_text(encoding="utf-8").strip(), "4",
            "the last-retry probe ran four times: the initial attempt and three retries, the last one passing",
        )

    def test_a_cargo_nextest_off_path_where_cargo_looks_is_retried(self):
        """cargo finds `cargo-nextest` in $CARGO_HOME/bin (default $HOME/.cargo/bin) before PATH, so one there,
        off PATH, is installed: a probe that fails once is retried and plans, not refused as absent."""
        in_cargo_home, in_home = self.scratch / "cargo-home-count", self.scratch / "home-count"
        cargo_home_env = nextest_env(self.scratch, "cargo-home", probe_failing_first(in_cargo_home, 1))
        home_env = nextest_env(self.scratch, "home", probe_failing_first(in_home, 1))
        cargo_home(Path(home_env["HOME"]) / ".cargo", cargo_nextest=True)
        self.check(
            Case(lint_all("cargo-nextest only in $CARGO_HOME/bin, one failed probe", {
                **cargo_home_env, "CARGO_HOME": cargo_home(self.scratch / "cargo-home-only", cargo_nextest=True),
            }), first_line=PLAN_HEADER),
            Case(lint_all("cargo-nextest only in $HOME/.cargo/bin, CARGO_HOME unset, one failed probe",
                          {**home_env, "CARGO_HOME": None}), first_line=PLAN_HEADER),
        )
        for counter in (in_cargo_home, in_home):
            self.assertEqual(
                counter.read_text(encoding="utf-8").strip(), "2", f"{counter.name}: one failed probe, one passing retry",
            )

    def test_a_missing_declared_script_refuses_only_with_its_row(self):
        """A declared *.sh deleted refuses the plan as its MISSING_LIB_REFUSALS row says, or, rowless, does not.

        So a lib the planner starts to need at load reds here until it gains its row.
        """
        root = self.clone.root.resolve()
        (gates,) = self.outcomes([Scenario("print gates", ("--print-gates",))])
        self.assertEqual(gates.returncode, 0, gates.stderr)
        declared = [path for path in gates.stdout.split() if path.endswith(".sh") and path != ENTRY_SCRIPT]
        refusals = {lib: (exit_code, refusal) for lib, exit_code, refusal in MISSING_LIB_REFUSALS}
        self.assertLessEqual(refusals.keys(), set(declared), "every refusal row names a declared script")
        for path in declared:
            self.clone.reset()
            (self.clone.root / path).unlink()
            exit_code, refusal = refusals.get(path, (0, None))
            stderr = () if refusal is None else (refusal.format(root=root),)
            self.check(Case(lint_all(f"{path} deleted"), exit_code=exit_code, stderr=stderr))

    def test_internal_error_traceback_only_under_debug(self):
        """PRD D8: an internal error prints its one line, after its traceback only when REIFY_VERIFY_DEBUG=1."""
        (self.clone.root / PATH_ATTRIBUTION).unlink()
        debug, quiet = self.outcomes(
            lint_all(f"{PATH_ATTRIBUTION} deleted, debug={value}", {"REIFY_VERIFY_DEBUG": value}) for value in "10"
        )
        self.assertEqual((debug.returncode, debug.stdout), (1, ""), debug.stderr)
        self.assertTrue(debug.stderr.startswith("Traceback (most recent call last):"), debug.stderr)
        self.assertEqual(debug.stderr.splitlines()[-1], PATH_ATTRIBUTION_INTERNAL_ERROR)
        self.assertEqual((quiet.returncode, quiet.stdout, quiet.stderr), (1, "", f"{PATH_ATTRIBUTION_INTERNAL_ERROR}\n"))

    def test_empty_heavy_filter_is_refused(self):
        lib = self.clone.root / HEAVY_FILTER_LIB
        source, edits = HEAVY_FILTER_EXPORT.subn("export REIFY_HEAVY_NEXTEST_FILTER=''", lib.read_text(encoding="utf-8"))
        self.assertEqual(edits, 1, f"premise: {HEAVY_FILTER_LIB} exports the filter on one line")
        lib.write_text(source, encoding="utf-8")
        self.check(Case(lint_all("empty heavy filter"), exit_code=1, stderr=(EMPTY_HEAVY_FILTER,)))

    def test_c_locale_and_empty_role(self):
        c_locale, utf8_locale, _ = self.check(
            Case(lint_all("LC_ALL=C", {"LC_ALL": "C"})),
            Case(lint_all("LC_ALL=C.UTF-8", {"LC_ALL": "C.UTF-8"})),
            Case(lint_all("DF_VERIFY_ROLE=''", {"DF_VERIFY_ROLE": ""}), stdout=(" role=task",)),
        )
        self.assertEqual((c_locale.stdout, c_locale.stderr), (utf8_locale.stdout, utf8_locale.stderr),
                         "the C locale plans what a UTF-8 locale plans")

    def test_offline_warns_once_for_a_malformed_knob(self):
        """A PRD D8 listed divergence, the gate's contract since the cutover: one warning per malformed knob."""
        warning = "verify.sh: WARNING: invalid REIFY_VERIFY_TEST_TIMEOUT_RELEASE=bogus; using default "
        (outcome,) = self.check(Case(
            lint_all("offline role, bogus release test timeout",
                     {"DF_VERIFY_ROLE": "offline", "REIFY_VERIFY_TEST_TIMEOUT_RELEASE": "bogus"}),
            stderr=(warning,),
        ))
        warnings = [line for line in outcome.stderr.splitlines() if line.startswith(warning)]
        self.assertEqual(len(warnings), 1, outcome.stderr)


# --- the test region: knobs, narrowing, leaf walls ---

def pass_build(pass_name: str, selection: str) -> str:
    """A pass's build line, which since task 12926 names what the pass builds: `<script> <files> -- <selection>`."""
    files = f"target/reify-verify/{pass_name}"
    return (
        f"scripts/build-test-programs.py --programs {files}/programs.txt --binaries-metadata {files}/binaries.json "
        f"--cargo-metadata {files}/cargo-metadata.json -- {selection}"
    )


GUI_FEATURE_PASS = pass_build("debug+gui", "-p reify-gui --features gui")
PLACEHOLDER_NAME = "reify-nextest-occt.<print-plan-placeholder>"
HEAVY_HEADER = "# heavy partition — HEAVY="
# heavy_partition's answer under REIFY_GATE_EXCLUDE_HEAVY=1, per role.
HEAVY_EXCLUDED_BY_ROLE = {None: "excluded", "merge": "excluded", "offline": "only", "background": "included"}
CONFIRM_OVERRIDES = {
    "REIFY_VERIFY_CONFIRM_MANIFEST_DEBUG": "target/plan-cases/manifest-debug.txt",
    "REIFY_VERIFY_CONFIRM_MANIFEST_RELEASE": "target/plan-cases/manifest-release.txt",
    "REIFY_VERIFY_CONFIRM_SIDECAR_DEBUG": "target/plan-cases/sidecar-debug.json",
    "REIFY_VERIFY_CONFIRM_SIDECAR_RELEASE": "target/plan-cases/sidecar-release.json",
    "REIFY_VERIFY_CONFIRM_JUNIT": "target/plan-cases/confirm.xml",
}
GUI_CONFIRM_OVERRIDES = {
    "REIFY_VERIFY_CONFIRM_RECORD_GUI": "target/plan-cases/record-gui.json",
    "REIFY_VERIFY_CONFIRM_EVENTS_GUI": "target/plan-cases/events-gui.jsonl",
}
GUI_CONFIRM_RECORDER = "scripts/vitest-confirm-record.py"
CALLER_CONFIG = "/nonexistent/plan-cases/caller-nextest.toml"
REGION_TIMEOUT_KNOBS = (
    "REIFY_VERIFY_TEST_TIMEOUT",
    "REIFY_VERIFY_TEST_TIMEOUT_RELEASE",
    "REIFY_VERIFY_TEST_BUILD_TIMEOUT",
    "REIFY_VERIFY_GUI_FEATURE_TEST_TIMEOUT",
)
TREE_SITTER_CHANGE = "tree-sitter-reify/build_support.rs"
GENERATE_SCRIPT_CHANGE = "scripts/tree-sitter-generate.sh"


def _leaf_prefix(member: str, wall: str) -> str:
    return '( for _vt in ' + member + '; do [ -f "$_vt" ] || continue; timeout --kill-after=60 ' + wall + ' '


BUILD_RS_LEAF_WALL = _leaf_prefix("tests/infra/test_tree_sitter_build_rs.sh", "30m")
ABI_PIN_LEAF_WALL = _leaf_prefix("tests/infra/test_tree_sitter_abi_pin.sh", "10m")
GENERATE_STAMP_LEAF_WALL = _leaf_prefix("tests/infra/test_tree_sitter_generate_stamp.sh", "30m")
INFRA_MAP = "scripts/verify-pipeline-infra-tests.txt"
WILDCARD_PROBE = "scripts/plan-cases-leaf-wall-probe.txt"
TREE_SITTER_WILDCARD = "tests/infra/test_tree_sitter_*.sh"
WILDCARD_LEAF_WALL = _leaf_prefix(TREE_SITTER_WILDCARD, "30m")
CPU_ADMIT_CHANGE = "scripts/cpu-admit.sh"
VERIFY_FAMILY_LEAF_WALL = _leaf_prefix("tests/infra/test_verify_*.sh", "30m")
CPU_ADMIT_LEAF_WALL = _leaf_prefix("tests/infra/test_cpu_admit.sh", "10m")
VERIFY_SCOPE_LIB = "tests/infra/verify_scope_fixture_lib.sh"
VERIFY_SCOPE_LEAF_WALL = _leaf_prefix("tests/infra/test_verify_scope*.sh", "30m")
SEMAPHORE_E2E_LEAF_WALL = _leaf_prefix("tests/infra/test_verify_semaphore_e2e*.sh", "30m")
FRESHNESS_LEAF_WALL = _leaf_prefix("tests/infra/test_tree_sitter_freshness.sh", "10m")
CARGO_METADATA_REPLAY = "tests/infra/cargo_metadata_replay.py"
PLAN_CASES_LEAF_WALL = _leaf_prefix("tests/infra/test_verify_plan_cases.sh", "30m")
CARGO_METADATA_REPLAY_LEAF_WALL = _leaf_prefix("tests/infra/test_cargo_metadata_replay.sh", "10m")
UNITS_STAND_IN = "tests/infra/units_client_stand_in.py"
TEST_UNITS_LEAF_WALL = _leaf_prefix("tests/infra/test_verify_test_units.sh", "30m")
OCCT_UNITS_LEAF_WALL = _leaf_prefix("tests/infra/test_run_with_occt_units.sh", "10m")


class TestRegionKnobs(PlanCases):
    """The knobs the region reads, each reaching the plan it changes."""

    def test_heavy_partition_under_each_role(self):
        self.check(*(
            Case(
                plan(f"{action} heavy excluded role={role_label(role)}", action, "--scope", "all",
                     env={"DF_VERIFY_ROLE": role, "REIFY_GATE_EXCLUDE_HEAVY": "1"}),
                stdout=(f"{HEAVY_HEADER}{HEAVY_EXCLUDED_BY_ROLE[role]}",),
            )
            for action, role in itertools.product(TEST_ACTIONS, GRID_ROLES)
        ))

    def test_the_heavy_flag_is_the_exact_string_one(self):
        self.check(*(
            Case(
                plan(f"REIFY_GATE_EXCLUDE_HEAVY={value!r}", "test", "--scope", "all",
                     env={"REIFY_GATE_EXCLUDE_HEAVY": value}),
                stdout=(f"{HEAVY_HEADER}included",),
            )
            for value in ("0", "true", " 1")
        ))

    def test_cli_test_threads_both_spellings(self):
        self.check(*(
            Case(plan(f"{action} {' '.join(flag)}", action, "--scope", "all", *flag), stdout=(" --test-threads=3",))
            for action, flag in itertools.product(TEST_ACTIONS, (("--test-threads=3",), ("--test-threads", "3")))
        ))

    def test_offline_confirm_paths(self):
        overrides = {**CONFIRM_OVERRIDES, **GUI_CONFIRM_OVERRIDES}
        (outcome,) = self.check(Case(
            plan("offline --profile both, every confirm path overridden", "test", "--scope", "all",
                 "--profile", "both", env={"DF_VERIFY_ROLE": "offline", **overrides}),
            stdout=tuple(f'"{path}"' for path in overrides.values()),
        ))
        gui_lines = [line for line in outcome.stdout.splitlines() if GUI_CONFIRM_RECORDER in line]
        self.assertEqual(len(gui_lines), 1, outcome.stdout)
        for path in GUI_CONFIRM_OVERRIDES.values():
            self.assertIn(f'"{path}"', gui_lines[0])

    def test_a_quoted_gui_confirm_path_refuses_only_the_offline_plan(self):
        """The gui recorder renders its paths inside double quotes; only the offline role records."""
        cases = []
        for knob in GUI_CONFIRM_OVERRIDES:
            value = 'target/plan-cases/a"b'
            cases += [
                Case(
                    plan(f"offline, {knob} quoted", "test", "--scope", "all",
                         env={"DF_VERIFY_ROLE": "offline", knob: value}),
                    stderr=(f"verify.sh: ERROR — {knob}={value} holds a double quote",),
                    exit_code=1,
                ),
                Case(
                    plan(f"task, {knob} quoted", "test", "--scope", "all", env={knob: value}),
                    absent=(GUI_CONFIRM_RECORDER,),
                ),
            ]
        self.check(*cases)

    def test_tmpdir_names_the_placeholder_directory(self):
        self.check(
            Case(plan("TMPDIR scratch", "test", "--scope", "all", env={"TMPDIR": str(self.scratch)}),
                 stdout=(f"--config-file {self.scratch}/{PLACEHOLDER_NAME}",)),
            Case(plan("TMPDIR empty", "test", "--scope", "all", env={"TMPDIR": ""}),
                 stdout=(f"--config-file /tmp/{PLACEHOLDER_NAME}",)),
        )

    def test_nextest_config_override(self):
        """The caller's REIFY_VERIFY_NEXTEST_CONFIG reaches every pass, the gui-feature pass included (PRD §12)."""
        self.check(
            Case(plan("offline, caller-owned nextest config", "test", "--scope", "all",
                      env={"DF_VERIFY_ROLE": "offline", "REIFY_VERIFY_NEXTEST_CONFIG": CALLER_CONFIG}),
                 stdout=(f"--config-file {CALLER_CONFIG}",), absent=(PLACEHOLDER_NAME,)),
            Case(plan("task, caller-owned nextest config", "test", "--scope", "all",
                      env={"REIFY_VERIFY_NEXTEST_CONFIG": CALLER_CONFIG}),
                 stdout=(f"{GUI_FEATURE_PASS} --config-file {CALLER_CONFIG}",), absent=(PLACEHOLDER_NAME,)),
        )

    def test_merge_attempt_sidecar_override(self):
        self.check(Case(
            plan("merge, attempt sidecar overridden", "test", "--scope", "all",
                 env={"DF_VERIFY_ROLE": "merge", "REIFY_VERIFY_ATTEMPT_SIDECAR": "target/plan-cases/attempt.json"}),
            stdout=('> "target/plan-cases/attempt.json"',),
        ))

    def test_merge_active_infra_suite_drops_the_pool(self):
        self.check(*(
            Case(
                plan(f"{action} merge, infra suite active", action, "--scope", "all", "--include-infra",
                     env={"DF_VERIFY_ROLE": "merge", "REIFY_INFRA_SUITE_ACTIVE": "1"}),
                absent=(RUN_ALL,),
            )
            for action in TEST_ACTIONS
        ))

    def test_bogus_region_timeouts(self):
        self.check(*(
            Case(
                plan(f"{knob}=bogus role={role}", "test", "--scope", "all",
                     env={"DF_VERIFY_ROLE": role, knob: "bogus"}),
                stderr=(f"WARNING: invalid {knob}=bogus; using default ",),
            )
            for role, knob in itertools.product(("task", "merge"), REGION_TIMEOUT_KNOBS)
        ))

    def test_task_priority_without_ionice(self):
        self.check(Case(
            plan("no ionice, task", "test", "--scope", "all", env={"PATH": path_farm(self.scratch, "ionice")}),
            stderr=("WARNING — ionice not found; task role using nice only",),
        ))


class TestRegionNarrowing(PlanCases):
    """The debug pass's selector and the gui-feature pass's gate follow the narrowing."""

    def test_narrowed_staged_and_branch_scopes(self):
        self.clone.start_branch()
        self.clone.stage(RUST_CHANGE)
        self.check(*(
            case
            for action in TEST_ACTIONS
            for case in (
                Case(plan(f"{action} staged --narrow", action, "--scope", "staged", "--narrow"),
                     stdout=("NARROW_ACTIVE=1", " -p reify-doc")),
                Case(plan(f"{action} branch", action, "--scope", "branch"), stdout=("NARROW_ACTIVE=1",)),
            )
        ))

    def test_affected_crates_overrides(self):
        self.clone.stage(RUST_CHANGE)
        reaches_gui = {"reify-gui reify-eval": True, "reify-doc": False}
        self.check(*(
            Case(
                plan(f"REIFY_AFFECTED_CRATES_OVERRIDE={value!r}", "test", "--scope", "staged", "--narrow",
                     env={"REIFY_AFFECTED_CRATES_OVERRIDE": value}),
                stdout=(
                    f"affected={listed(value)} closure={listed(value)} from_diff=0",
                    *((GUI_FEATURE_PASS,) if reaches_gui.get(value) else ()),
                ),
                absent=(GUI_FEATURE_PASS,) if reaches_gui.get(value) is False else (),
            )
            for value in ("reify-gui reify-eval", "reify-doc", "ALL", "bad*name", "  ")
        ))

    def test_task_override_without_a_gui_feature_pass(self):
        self.clone.stage(RUST_CHANGE)
        self.check(Case(
            plan("task staged reify-doc, caller-owned nextest config", "test", "--scope", "staged", "--narrow",
                 env={"REIFY_VERIFY_NEXTEST_CONFIG": CALLER_CONFIG}),
            stdout=(f"--config-file {CALLER_CONFIG}",), absent=(GUI_FEATURE_PASS, PLACEHOLDER_NAME),
        ))


class TestSelectiveInfraLeafWalls(PlanCases):
    """Each selective-infra leaf runs under its own wall (task 10313).

    A leaf whose glob selects a long-wall member, by exact path or by wildcard,
    takes that member's wall.
    """

    def test_the_build_rs_member_outlasts_its_sibling(self):
        self.clone.stage(TREE_SITTER_CHANGE)
        self.check(Case(
            plan(f"test staged {TREE_SITTER_CHANGE}", "test", "--scope", "staged"),
            stdout=(BUILD_RS_LEAF_WALL, ABI_PIN_LEAF_WALL),
        ))

    def test_the_generate_stamp_member_outlasts_its_siblings(self):
        self.clone.stage(GENERATE_SCRIPT_CHANGE)
        self.check(Case(
            plan(f"test staged {GENERATE_SCRIPT_CHANGE}", "test", "--scope", "staged"),
            stdout=(GENERATE_STAMP_LEAF_WALL, ABI_PIN_LEAF_WALL),
        ))

    def test_the_plan_cases_member_outlasts_its_sibling(self):
        self.clone.stage(CARGO_METADATA_REPLAY)
        self.check(Case(
            plan(f"test staged {CARGO_METADATA_REPLAY}", "test", "--scope", "staged"),
            stdout=(PLAN_CASES_LEAF_WALL, CARGO_METADATA_REPLAY_LEAF_WALL),
        ))

    def test_the_test_units_member_outlasts_its_sibling(self):
        self.clone.stage(UNITS_STAND_IN)
        self.check(Case(
            plan(f"test staged {UNITS_STAND_IN}", "test", "--scope", "staged"),
            stdout=(TEST_UNITS_LEAF_WALL, OCCT_UNITS_LEAF_WALL, LEAF_TAIL, LONG_LEAF_TAIL),
        ))

    def test_a_wildcard_row_selecting_the_build_rs_member_carries_its_wall(self):
        self.clone.append(INFRA_MAP, f"{WILDCARD_PROBE}    {TREE_SITTER_WILDCARD}\n")
        self.clone.stage(WILDCARD_PROBE)
        self.check(Case(
            plan(f"test staged {WILDCARD_PROBE} via {TREE_SITTER_WILDCARD}", "test", "--scope", "staged"),
            stdout=(WILDCARD_LEAF_WALL,),
            absent=(BUILD_RS_LEAF_WALL,),
        ))

    def test_the_verify_family_loop_carries_its_long_members_wall(self):
        """The glob selects several long-wall members; any one's 30m is enough."""
        self.clone.stage(CPU_ADMIT_CHANGE)
        self.check(Case(
            plan(f"test staged {CPU_ADMIT_CHANGE}", "test", "--scope", "staged"),
            stdout=(VERIFY_FAMILY_LEAF_WALL, CPU_ADMIT_LEAF_WALL),
        ))

    def test_the_verify_scope_member_carries_its_wall_into_its_partition_loop(self):
        self.clone.stage(VERIFY_SCOPE_LIB)
        self.check(Case(
            plan(f"test staged {VERIFY_SCOPE_LIB}", "test", "--scope", "staged"),
            stdout=(VERIFY_SCOPE_LEAF_WALL,),
        ))

    def test_the_semaphore_slot_member_carries_its_wall_into_its_family_loop(self):
        self.clone.stage(SEMAPHORE_E2E_SOURCE)
        self.check(Case(
            plan(f"test staged {SEMAPHORE_E2E_SOURCE}", "test", "--scope", "staged"),
            stdout=(SEMAPHORE_E2E_LEAF_WALL, FRESHNESS_LEAF_WALL),
        ))


# --- the merge role's release-delta skip and the declared release set ---

RELEASE_SKIP_MARKER = "echo 'RELEASE-PASS: skipped (delta-clean)'"
RELEASE_PASS = " --release --config-file "
SKIPPED = {"stdout": (RELEASE_SKIP_MARKER,), "absent": (RELEASE_PASS,)}
KEPT = {"stdout": (RELEASE_PASS,), "absent": (RELEASE_SKIP_MARKER,)}
DELTA_SKIP_MERGE = {"DF_VERIFY_ROLE": "merge", "REIFY_RELEASE_DELTA_SKIP": "1"}
NAMED_PROFILES = {"implicit": (), "release": ("--profile", "release"), "debug": ("--profile", "debug")}
DELTA_DOCS_CHANGE = "docs/plan-cases-release-delta.md"
EVAL_CHANGE = "crates/reify-eval/src/cache.rs"
RELEASE_SENSITIVE = "release_sensitive"
DOC_MANIFEST = "crates/reify-doc/Cargo.toml"
BOGUS_CLIPPY_TIMEOUT = {"REIFY_VERIFY_CLIPPY_TIMEOUT": "bogus"}
CLIPPY_WARNING = "WARNING: invalid REIFY_VERIFY_CLIPPY_TIMEOUT=bogus; using default "


def merge_all(label, action="test", env=None) -> Scenario:
    return plan(label, action, "--scope", "all", env={**DELTA_SKIP_MERGE, **(env or {})})


class TestReleaseDelta(PlanCases):
    """The merge role's release-delta skip, decided at load for every action, and the declared release set.

    Each clone state is set up, then planned, one at a time.
    """

    def commit_aside(self, path) -> str:
        """A commit on top of HEAD that changes `path`; HEAD stays where it was."""
        self.clone.commit_change(path)
        aside = self.clone.git("rev-parse", "HEAD")
        self.clone.git("reset", "-q", "--hard", "HEAD^")
        return aside

    def parents(self) -> list[str]:
        return self.clone.git("rev-list", "--parents", "-n1", "HEAD").split()[1:]

    def test_affected_crates_override_decides(self):
        cases = []
        for value, profile in itertools.product(("reify-doc", "reify-eval", "ALL"), NAMED_PROFILES):
            # The merge role widens --profile debug to both (R436), so every named profile plans a release pass.
            verdict = SKIPPED if value == "reify-doc" else KEPT
            cases.append(Case(
                plan(f"merge skip override={value!r} profile={profile}", "test", "--scope", "all",
                     *NAMED_PROFILES[profile], env={**DELTA_SKIP_MERGE, "REIFY_AFFECTED_CRATES_OVERRIDE": value}),
                **verdict,
            ))
        self.check(*cases)

    def test_a_linear_head_is_underivable(self):
        self.clone.commit("plan cases release delta: a linear HEAD")
        self.assertEqual(len(self.parents()), 1, "premise: HEAD has one parent")
        self.check(Case(merge_all("linear HEAD, no MERGE_HEAD"), **KEPT))

    def test_merge_head_delta(self):
        for path, verdict in ((DELTA_DOCS_CHANGE, SKIPPED), (EVAL_CHANGE, KEPT)):
            self.clone.reset()
            self.clone.merge_head().write_text(f"{self.commit_aside(path)}\n", encoding="utf-8")
            self.check(
                Case(merge_all(f"MERGE_HEAD changes {path}"), **verdict),
                Case(merge_all(f"lint, MERGE_HEAD changes {path}", action="lint")),
            )

    def test_a_merge_commit_head_diffs_its_first_parent(self):
        head = self.clone.git("rev-parse", "HEAD")
        side = self.commit_aside(DELTA_DOCS_CHANGE)
        self.clone.git("merge", "-q", "--no-ff", "-m", f"plan cases release delta: merge {DELTA_DOCS_CHANGE}", side)
        self.assertEqual(self.parents(), [head, side], "premise: HEAD is a two-parent merge")
        self.check(Case(merge_all(f"HEAD merges a branch changing {DELTA_DOCS_CHANGE}"), **SKIPPED))

    def test_only_the_merge_role_and_knob_value_one_decide(self):
        override = {"REIFY_AFFECTED_CRATES_OVERRIDE": "reify-doc"}
        cases = [
            Case(plan(f"role={role_label(role)} skip knob=1", "test", "--scope", "all", "--profile", "both",
                      env={"DF_VERIFY_ROLE": role, "REIFY_RELEASE_DELTA_SKIP": "1", **override}), **KEPT)
            for role in (None, "background")
        ]
        cases += [
            Case(merge_all(f"merge skip knob={value!r}", env={"REIFY_RELEASE_DELTA_SKIP": value, **override}), **KEPT)
            for value in ("0", "true")
        ]
        self.check(*cases)

    def test_the_declaring_crates_are_the_release_pass(self):
        self.clone.declare_scope_class(RELEASE_SENSITIVE, "reify-doc", "reify-ir")
        self.check(
            *(
                Case(plan(f"role={role_label(role)}, reify-doc and reify-ir declare", "test", "--scope", "all",
                          "--profile", "both", env={"DF_VERIFY_ROLE": role}),
                     stdout=(pass_build("release", "-p reify-doc -p reify-ir --release"),))
                for role in (None, "merge")
            ),
            Case(merge_all("merge skip override=reify-doc, reify-doc declares",
                           env={"REIFY_AFFECTED_CRATES_OVERRIDE": "reify-doc"}), **KEPT),
        )

    def test_no_declaring_crate_refuses(self):
        self.clone.declare_scope_class(RELEASE_SENSITIVE)
        self.check(
            *(
                Case(plan(f"{action}, no crate declares", action, "--scope", "all", env=BOGUS_CLIPPY_TIMEOUT),
                     exit_code=1, stderr=(CLIPPY_WARNING, RELEASE_SENSITIVE))
                for action in ("lint", "test")
            ),
            Case(plan("test --profile release, no crate declares", "test", "--profile", "release"),
                 exit_code=1, stderr=(RELEASE_SENSITIVE,)),
            Case(plan("merge skip override=reify-eval, no crate declares", "test", "--scope", "all",
                      "--profile", "both",
                      env={**DELTA_SKIP_MERGE, "REIFY_AFFECTED_CRATES_OVERRIDE": "reify-eval"}),
                 exit_code=1, absent=(RELEASE_SKIP_MARKER,), stderr=(RELEASE_SENSITIVE,)),
        )

    def test_an_unreadable_declaration_refuses(self):
        def refused(shape, *names):
            return (
                Case(plan(f"{action}, {shape}", action, "--scope", "all", env=BOGUS_CLIPPY_TIMEOUT),
                     exit_code=1, stderr=(CLIPPY_WARNING, *names))
                for action in ("lint", "test")
            )

        (self.clone.root / DOC_MANIFEST).unlink()
        self.check(*refused(f"{DOC_MANIFEST} deleted", DOC_MANIFEST))
        self.clone.reset()
        self.clone.declare_scope_class("release_sensitve", "reify-doc")
        self.check(*refused("a misspelt key", "reify-doc", "release_sensitve"))


# --- the failed_only retry ---

TREE = "plan-cases-retry-tree"
WANTED = "plan-cases-wanted-tree"
REFUSED = "verify.sh: retry refused: "
DRIFT = f"{REFUSED}tree drift — sidecar tree_oid "
MARKER = "@@REIFY_RETRY_SCOPE=failed_only@@ "
FILTER = "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE"
ALPHA, BETA = "reify_doc::tests::alpha", "reify_doc::tests::beta"
SUBSET = f"test(={ALPHA}) | test(={BETA})"
ANY_SUBSET = "-E 'test(="
ATTEMPT_STAMP = 'printf \'{"tree_oid":"%s"'
GUI_SPECS = "src/__tests__/a.test.ts src/__tests__/b.test.ts"
TEST_ALL = ("test", "--scope", "all")
LINT_ALL_SCOPE = ("lint", "--scope", "all")
BOTH = ("--profile", "both")
NO_CEILING_WARNING = "verify.sh: WARNING: invalid REIFY_VERIFY_RETRY_MAX_SUBSET=abc; applying no subset ceiling"


def marker(debug=0, release=0, run_all=0, gui=0) -> str:
    return f"{MARKER}nextest_debug={debug} nextest_release={release} run_all={run_all} gui={gui}"


def no_subset(path: str, profile: str) -> str:
    return f"{REFUSED}no subset — filter file {path} absent/empty/unreadable (profile={profile}, full verify)"


class RetryCases(PlanCases):
    """A retry narrows each nextest profile pass to the exact test ids DF lists, but only when the attempt-0
    sidecar's tree_oid is the tree DF retries; whenever it cannot narrow it says why on stderr and runs that
    pass in full. The @@REIFY_RETRY_SCOPE@@ marker opens stdout iff some suite really narrowed."""

    def scratch_file(self, name: str, text: str) -> str:
        path = self.scratch / name
        path.write_bytes(text.encode("utf-8"))
        return str(path)

    def sidecar(
        self, text: str = f'{{"tree_oid":"{TREE}","profiles":"debug","timestamp":"t"}}\n', name="attempt.json"
    ) -> dict:
        """A failed_only retry whose attempt sidecar is the scratch file `name` holding `text`."""
        return {**FAILED_ONLY, "REIFY_VERIFY_ATTEMPT_SIDECAR": self.scratch_file(name, text)}

    def eligible(self, **env) -> dict:
        """A retry whose sidecar's tree_oid is the tree it retries, filtered by the base file of ALPHA and BETA."""
        base = self.scratch_file("filter.txt", f"{ALPHA}\n{BETA}\n")
        return {**self.sidecar(), "REIFY_VERIFY_RETRY_TREE_OID": TREE, FILTER: base, **env}


class TestRetryEligibility(RetryCases):
    """A retry narrows only when the attempt sidecar's tree_oid is REIFY_VERIFY_RETRY_TREE_OID."""

    def test_no_sidecar_and_no_tree_oid(self):
        self.check(Case(
            plan("no sidecar, tree oid unset", *TEST_ALL, env=FAILED_ONLY),
            first_line=PLAN_HEADER,
            stderr=(f"{DRIFT}<absent> != REIFY_VERIFY_RETRY_TREE_OID <unset> (full verify)",),
        ))

    def test_a_mismatched_tree_oid(self):
        self.check(Case(
            plan("sidecar tree_oid != the retried tree", *TEST_ALL,
                 env=self.eligible(REIFY_VERIFY_RETRY_TREE_OID=WANTED)),
            first_line=PLAN_HEADER, absent=(ANY_SUBSET,),
            stderr=(f"{DRIFT}{TREE} != REIFY_VERIFY_RETRY_TREE_OID {WANTED} (full verify)",),
        ))

    def test_a_sidecar_at_the_overridden_path(self):
        self.check(Case(
            plan("sidecar at REIFY_VERIFY_ATTEMPT_SIDECAR", *TEST_ALL, env=self.eligible()),
            first_line=marker(debug=2), stdout=(f"-E '{SUBSET}'",), stderr_absent=(REFUSED,),
        ))

    def test_the_tree_oid_extractor(self):
        shapes = (
            ("the key twice on one line", '{"tree_oid":"first","x":1,"tree_oid":"second"}\n', "second"),
            ("the key on a second line", '{"profiles":"debug",\n"tree_oid":"line-two"}\n', "line-two"),
            ("spaces around the colon", '{"tree_oid" : "spaced"}\n', "spaced"),
            ("an empty value", '{"tree_oid":""}\n', "<absent>"),
            ("not JSON", "not json at all\n", "<absent>"),
        )
        self.check(*(
            Case(
                plan(f"sidecar: {label}", *TEST_ALL,
                     env={**self.sidecar(text, f"attempt-{n}.json"), "REIFY_VERIFY_RETRY_TREE_OID": WANTED}),
                first_line=PLAN_HEADER,
                stderr=(f"{DRIFT}{extracted} != REIFY_VERIFY_RETRY_TREE_OID {WANTED} (full verify)",),
            )
            for n, (label, text, extracted) in enumerate(shapes)
        ))


class TestRetrySubsets(RetryCases):
    """Each profile pass narrows to its filter file's exact ids, or refuses and runs in full."""

    def test_the_base_file_under_both_profiles(self):
        self.check(
            *(
                Case(plan(f"{role} --profile both, base filter file", *TEST_ALL, *BOTH,
                          env=self.eligible(DF_VERIFY_ROLE=role)),
                     first_line=marker(debug=2, release=2), stdout=(f"-E '{SUBSET}'",), absent=(ATTEMPT_STAMP,))
                for role in ("task", "merge")
            ),
            Case(plan("merge, not a retry", *TEST_ALL, env={"DF_VERIFY_ROLE": "merge"}), stdout=(ATTEMPT_STAMP,)),
            Case(plan("all --scope all, base filter file", "all", "--scope", "all", env=self.eligible()),
                 first_line=marker(debug=2), stdout=(f"-E '{SUBSET}'",)),
        )

    def test_per_profile_files_override_the_base(self):
        debug = self.scratch_file("debug.txt", "reify_doc::tests::gamma\n")
        release = self.scratch_file("release.txt", "a::d\na::e\na::f\n")
        self.check(Case(
            plan("per-profile filter files", *TEST_ALL, *BOTH,
                 env=self.eligible(**{f"{FILTER}_DEBUG": debug, f"{FILTER}_RELEASE": release})),
            first_line=marker(debug=1, release=3), absent=(SUBSET,),
            # The release pass is a Packages pass, so its ids join its package() terms (task 12926).
            stdout=("-E 'test(=reify_doc::tests::gamma)'", " & (test(=a::d) | test(=a::e) | test(=a::f))'"),
        ))

    def test_an_empty_profile_variable_falls_back_to_the_base(self):
        self.check(Case(
            plan("empty per-profile filter variables", *TEST_ALL, *BOTH,
                 env=self.eligible(**{f"{FILTER}_DEBUG": "", f"{FILTER}_RELEASE": ""})),
            first_line=marker(debug=2, release=2), stdout=(f"-E '{SUBSET}'",),
        ))

    def test_blank_padded_and_crlf_lines(self):
        ragged = self.scratch_file("ragged.txt", f"\n   \n  {ALPHA}\t\r\n\r\n{BETA}")
        self.check(Case(
            plan("blank, whitespace-only and CRLF lines, no final newline", *TEST_ALL,
                 env=self.eligible(**{FILTER: ragged})),
            first_line=marker(debug=2), stdout=(f"-E '{SUBSET}'",),
        ))

    def test_no_subset(self):
        empty = self.scratch_file("empty.txt", "")
        missing = str(self.scratch / "missing.txt")
        self.check(
            Case(plan("an empty filter file", *TEST_ALL, env=self.eligible(**{FILTER: empty})),
                 first_line=PLAN_HEADER, absent=(ANY_SUBSET,), stderr=(no_subset(empty, "debug"),)),
            Case(plan("a missing filter file", *TEST_ALL, env=self.eligible(**{FILTER: missing})),
                 first_line=PLAN_HEADER, stderr=(no_subset(missing, "debug"),)),
            Case(plan("every filter variable unset", *TEST_ALL, *BOTH, env=self.eligible(**{FILTER: None})),
                 first_line=PLAN_HEADER,
                 stderr=(no_subset("<unset>", "debug"), no_subset("<unset>", "release"))),
        )

    def test_a_subset_over_the_ceiling(self):
        self.check(Case(
            plan("REIFY_VERIFY_RETRY_MAX_SUBSET=1, two ids", *TEST_ALL,
                 env=self.eligible(REIFY_VERIFY_RETRY_MAX_SUBSET="1")),
            first_line=PLAN_HEADER, absent=(ANY_SUBSET,),
            stderr=(f"{REFUSED}subset too large — 2 > ceiling 1 (profile=debug, full verify)",),
        ))

    def test_a_ceiling_that_is_not_an_integer_applies_none(self):
        """A PRD D8 listed divergence (#9099), the gate's contract since the cutover: it warns and narrows."""
        self.check(Case(
            plan("REIFY_VERIFY_RETRY_MAX_SUBSET=abc", *TEST_ALL, env=self.eligible(REIFY_VERIFY_RETRY_MAX_SUBSET="abc")),
            first_line=marker(debug=2), stdout=(f"-E '{SUBSET}'",), stderr=(NO_CEILING_WARNING,),
        ))

    def test_the_subset_meets_the_heavy_filter(self):
        self.check(
            Case(plan("task, heavy excluded", *TEST_ALL, env=self.eligible(REIFY_GATE_EXCLUDE_HEAVY="1")),
                 first_line=marker(debug=2), stdout=("-E '(not (", f") & ({SUBSET})'"), absent=('-E "not (',)),
            Case(plan("offline --profile release", *TEST_ALL, "--profile", "release",
                      env=self.eligible(DF_VERIFY_ROLE="offline")),
                 first_line=marker(release=2),
                 stdout=(" --run-ignored all --no-fail-fast -E '((", f")) & ({SUBSET})'", "_confirm_rc"),
                 absent=('-E "(',)),
        )

    def test_the_subset_follows_test_threads(self):
        self.check(Case(
            plan("--test-threads=4", *TEST_ALL, "--test-threads=4", env=self.eligible()),
            first_line=marker(debug=2), stdout=(f" --test-threads=4 -E '{SUBSET}' --config-file ",),
        ))


class TestRetryAcrossTheRun(RetryCases):
    """What else a retry meets: the merge role, other scopes, actions and suites."""

    def test_a_skipped_release_pass_resolves_no_subset(self):
        env = self.eligible(**{
            "DF_VERIFY_ROLE": "merge", "REIFY_RELEASE_DELTA_SKIP": "1",
            "REIFY_AFFECTED_CRATES_OVERRIDE": "reify-doc", FILTER: None,
            f"{FILTER}_DEBUG": self.scratch_file("debug.txt", f"{ALPHA}\n{BETA}\n"),
        })
        self.check(Case(
            plan("merge, delta-clean release skip", *TEST_ALL, *BOTH, env=env),
            first_line=marker(debug=2), stdout=(RELEASE_SKIP_MARKER,), stderr_absent=("profile=release",),
        ))

    def test_a_full_retry_scope(self):
        self.check(Case(
            plan("REIFY_VERIFY_RETRY_SCOPE=full", *TEST_ALL, env=self.eligible(REIFY_VERIFY_RETRY_SCOPE="full")),
            first_line=PLAN_HEADER, absent=(ANY_SUBSET,), stderr_absent=(REFUSED,),
        ))

    def test_lint_has_no_test_region(self):
        self.check(Case(
            plan("lint under failed_only", *LINT_ALL_SCOPE, env=FAILED_ONLY),
            first_line=PLAN_HEADER, stderr_absent=(REFUSED,),
        ))

    def test_the_marker_counts_every_suite(self):
        self.check(
            Case(plan("nextest and run_all subsets", *TEST_ALL,
                      env=self.eligible(REIFY_RUN_ALL_MEMBER_SUBSET="test_verify_policy.sh nope.sh")),
                 first_line=marker(debug=2, run_all=1)),
            Case(plan("nextest and gui subsets", *TEST_ALL, env=self.eligible(REIFY_GUI_RETRY_SPECS=GUI_SPECS)),
                 first_line=marker(debug=2, gui=2)),
            Case(plan("tree drift, gui subset only", *TEST_ALL,
                      env={**FAILED_ONLY, "REIFY_GUI_RETRY_SPECS": GUI_SPECS}),
                 first_line=marker(gui=2), stderr=(DRIFT,)),
        )

    def test_run_all_subset(self):
        self.check(
            Case(plan("a matched and a stale member", *LINT_ALL_SCOPE,
                      env={**FAILED_ONLY, "REIFY_RUN_ALL_MEMBER_SUBSET": "test_verify_policy.sh nope.sh"}),
                 first_line=marker(run_all=1)),
            Case(plan("stale members only", *LINT_ALL_SCOPE,
                      env={**FAILED_ONLY, "REIFY_RUN_ALL_MEMBER_SUBSET": "nope.sh gone.sh"}),
                 first_line=PLAN_HEADER),
            Case(plan("a full retry", *LINT_ALL_SCOPE,
                      env={"REIFY_VERIFY_RETRY_SCOPE": "full", "REIFY_RUN_ALL_MEMBER_SUBSET": "test_verify_policy.sh"}),
                 first_line=PLAN_HEADER),
        )

    def test_gui_specs_alone(self):
        self.clone.stage(GUI_CHANGE)
        self.check(
            Case(plan("valid gui specs", "test", "--scope", "staged",
                      env={**FAILED_ONLY, "REIFY_GUI_RETRY_SPECS": VALID_GUI_SPECS}),
                 first_line=marker(gui=2)),
            Case(plan("rejected gui specs", "test", "--scope", "staged",
                      env={**FAILED_ONLY, "REIFY_GUI_RETRY_SPECS": "$(x)"}),
                 first_line=PLAN_HEADER),
        )

    def test_run_all_missing_counts_words(self):
        (self.clone.root / RUN_ALL).unlink()
        self.check(Case(
            plan("run_all.sh missing", *LINT_ALL_SCOPE,
                 env={**FAILED_ONLY, "REIFY_RUN_ALL_MEMBER_SUBSET": "first.sh second.sh"}),
            first_line=marker(run_all=2),
        ))


# --- the JSON plan ---

JSON_PLAN = "--print-plan=json"
RECORD_SEQUENCE = re.compile(r"(retry_scope )?header scope narrowing (heavy_partition )?(env )*(step )*")
NOT_RECORD_FIELDS = ("v", "record")
# label, the path staged first (None: none), argv before the plan flag, env.
JSON_CASES = (
    ("lint merge all", None, ("lint", "--scope", "all"), {"DF_VERIFY_ROLE": "merge"}),
    ("lint task staged --narrow, crate change", RUST_CHANGE, ("lint", "--scope", "staged", "--narrow"), {}),
    ("typecheck task all", None, ("typecheck", "--scope", "all"), {}),
    ("test gui-only staged, retry specs", GUI_CHANGE, ("test", "--scope", "staged"),
     {**FAILED_ONLY, "REIFY_GUI_RETRY_SPECS": VALID_GUI_SPECS}),
    ("lint docs-only, empty plan", DOCS_CHANGE, ("lint", "--scope", "staged"), {}),
    ("all merge all, both profiles: a test region", None,
     ("all", "--scope", "all", "--profile", "both"), {"DF_VERIFY_ROLE": "merge"}),
    ("test merge all, --profile debug widened to both", None,
     ("test", "--scope", "all", "--profile", "debug"), {"DF_VERIFY_ROLE": "merge"}),
)
# Ground truth, not read from the policy: the roles that widen a narrower --profile to both (R436).
PROFILE_FORCING_ROLES = {"merge"}
NARROWER_PROFILES = {"debug", "release"}
# The renders of a test region's sentinels, in order: each pass's two test-unit cache calls (task 12929)
# between the semaphore's own two.
SENTINEL_RENDERS = (
    r"(?:@@SEMAPHORE_ACQUIRE@@ (?:@@TEST_UNITS_BEGIN (\S+)@@ @@TEST_UNITS_OPEN \1@@ )*@@SEMAPHORE_RELEASE@@)?"
)


def fields_of(record) -> dict:
    return {name: value for name, value in record.items() if name not in NOT_RECORD_FIELDS}


class TestJsonPlan(PlanCases):
    """`--print-plan=json` (PRD D7) is the text plan's typed twin: its records carry what the text says."""

    def shim(self, argv, env):
        outcome = self.clone.shim(argv, shared_env(self.clone, env))
        self.assertEqual(outcome.returncode, 0, f"verify.sh {' '.join(argv)}\n{outcome.stderr}")
        return outcome.stdout

    def test_json_records_match_the_text_plan(self):
        for label, staged, argv, env in JSON_CASES:
            with self.subTest(label):
                self.clone.reset()
                if staged is not None:
                    self.clone.stage(staged)
                records = [json.loads(line) for line in self.shim((*argv, JSON_PLAN), env).splitlines()]
                text = plan_sections(self.shim((*argv, "--print-plan"), env))
                scope_record = json.loads(self.shim((*argv, "--print-scope"), env))
                self.check_records(label, records, text, scope_record, argv, env)

    def check_records(self, label, records, text, scope_record, argv, env):
        self.assertTrue(all(record.get("v") == 1 for record in records), records)
        names = [record["record"] for record in records]
        self.assertRegex(f"{' '.join(names)} ", f"^{RECORD_SEQUENCE.pattern}$")
        by_name = {record["record"]: record for record in records}
        if "retry_scope" in by_name:
            self.assertEqual(text["header"][0].split()[0], "@@REIFY_RETRY_SCOPE=failed_only@@")
        self.check_header(by_name["header"], text["header"], argv, env)
        for name in ("scope", "narrowing"):
            self.assertEqual(fields_of(by_name[name]), scope_record[name], f"{label}: {name}")
        envs = [record for record in records if record["record"] == "env"]
        self.assertEqual([record["render"] for record in envs], text["environment"][1:])
        steps = [record for record in records if record["record"] == "step"]
        self.check_steps(label, steps, text["commands"])

    def check_header(self, header, text_header, argv, env):
        line = next(line for line in text_header if line.startswith(PLAN_HEADER))
        tokens = dict(token.split("=", 1) for token in line[len(PLAN_HEADER):].split())
        fields = fields_of(header)
        profiles = fields.pop("profiles")
        self.assertIn("profile_widened", fields)
        profile_widened = fields.pop("profile_widened")
        asked = argv[argv.index("--profile") + 1] if "--profile" in argv else None
        widened = env.get("DF_VERIFY_ROLE") in PROFILE_FORCING_ROLES and asked in NARROWER_PROFILES
        self.assertEqual(profile_widened, "role_forces_both" if widened else None)
        self.assertEqual({name: str(value) for name, value in fields.items()}, tokens)
        both = tokens["profile"] == "both"
        self.assertEqual(profiles, ["debug", "release"] if both else [tokens["profile"]])

    def check_steps(self, label, steps, text_commands):
        """A sentinel's text is its annotation, so only the other steps' renders are text lines."""
        self.assertEqual(
            [step["render"] for step in steps if step["kind"] != "sentinel"],
            [line for line in text_commands[1:] if not line.startswith("#")],
        )
        self.assertEqual([step["index"] for step in steps], list(range(len(steps))))
        sentinels = [step["render"] for step in steps if step["kind"] == "sentinel"]
        self.assertRegex(" ".join(sentinels), f"^{SENTINEL_RENDERS}$", f"{label}: a region's sentinels, in order")
        for step in steps:
            self.assertIn("type", step["command"])
            self.assertEqual(step["scrub"], step["kind"] == "tool", step)
            self.assertEqual(step["render"].startswith(LD_SCRUB), step["scrub"], step)
            executes = "structural" if step["kind"] in ("main_shell", "sentinel") else "render"
            self.assertEqual(step["executes"], executes, step)
        gate_paths = sorted({step["gate_path"] for step in steps if step["gate_path"] is not None})
        if gate_paths:
            tracked = self.clone.git("ls-files", "--", *gate_paths).splitlines()
            self.assertEqual(sorted(tracked), gate_paths, f"{label}: every gate path is a tracked file")


if __name__ == "__main__":
    unittest.main(verbosity=2)
