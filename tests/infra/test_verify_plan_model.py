#!/usr/bin/env python3
"""
test_verify_plan_model.py — the Python verify package's plan model, in
process: the invariants its records and build_steps enforce, and the seams no
--print-plan reaches (S18 γ1 task 9098, γ2 task 9099; PRD
docs/prds/v0_6/verify-structured-plan-and-role-table.md D2, D8, D12).

test_verify_plan_cases.py checks whole plans through the scripts/verify.sh
shim and never imports reify_verify. What is out of its reach is here:

- the invariants, each stated by the test class that pins it;
- the region's refusal of a quote-bearing path knob for every path it
  renders, of which the plan cases assert one (the attempt sidecar), and the retry
  subset's own lines;
- nextest.nextest_config_path's generate arm, which only the executor reaches,
  and the removal of a generated config when planning fails after it, a real
  failure: a scratch clone whose git-env scrub lib fails;
- the mesh worker the gate builds for the tests and names to each of them:
  the generated nextest config's wrapper script, and the prebuild step;
- bashcall.source_delta over a scratch ~/.cargo/env, and the shell options
  the lib seams run under, over a scratch lib;
- bashcall.ask's NotCalled for a function that never ran, over a scratch
  lib, and release_declared's refusal of it, and verify.py's exit status for
  that refusal, over the shared clone;
- policy's unknown-role refusal text, which no CLI run shows bare because the
  CLI always prefixes it;
- diagnostics' internal-error line (PRD D8) for a multi-line message, which no
  --print-plan run can provoke, and that verify.py's boundary imports only
  leaf modules ahead of its try.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_plan_model.sh.
"""

import dataclasses
import json
import shlex
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from types import MappingProxyType
from unittest import mock

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from scope_record_harness import InClone, base_env, discard_clone  # noqa: E402

from reify_verify import (  # noqa: E402
    bashcall,
    build,
    cli,
    diagnostics,
    environment,
    gatepaths,
    jsondata,
    knobs,
    narrowing,
    nextest,
    policy,
    releasescope,
    render,
    retry,
    scope,
    selection,
    testregion,
)
from reify_verify.bashcall import BashCallError, SourcedFile  # noqa: E402
from reify_verify.invocation import Action, Scope  # noqa: E402
from reify_verify.nextest import (  # noqa: E402
    ConfigOrigin,
    ConfirmPaths,
    ConfirmRecording,
    NextestConfig,
    PassKind,
    PassSpec,
    TestRunner,
)
from reify_verify.phase import Phase  # noqa: E402
from reify_verify.plan import (  # noqa: E402
    CONFIRM_RECORDER,
    COUNTED_COMMANDS,
    ArtifactAssertion,
    AttemptStamp,
    Cargo,
    Chain,
    ConfirmRecorded,
    CountedBy,
    Guarded,
    InfraLeafLoop,
    Launcher,
    Marker,
    NextestBuild,
    NextestFlags,
    NextestRun,
    NodeLaneJoin,
    NodeLaneStart,
    NodeProject,
    Packages,
    Plan,
    PlanHeader,
    Refused,
    Script,
    SemaphoreAcquire,
    SemaphoreRelease,
    SlotFdClosed,
    Step,
    StepKind,
    VitestRecorded,
    Workspace,
)
from reify_verify.policy import HeavyPartition, Profile, ProfileSelection, Role  # noqa: E402
from reify_verify.selection import SelectedLeaf, Selection  # noqa: E402

LINT_ALL_INFRA = ["lint", "--scope", "all", "--include-infra", "--print-plan"]
GUI_CRATE = Packages((narrowing.GUI_CRATE,))
OVERRIDE_CONFIG = NextestConfig("/caller/nextest.toml", ConfigOrigin.OVERRIDE)
RECORDING = ConfirmRecording("j.xml", ((Profile.DEBUG, ConfirmPaths("m.txt", "s.json")),))
GENERATED_CONFIG_PREFIX = "reify-nextest-occt."
RELEASE_NEVER_RAN_LINE = "verify.sh: ERROR — scripts/release-scope-lib.sh::release_declared_set never ran (exited 0): refusing to plan without the release-sensitive crate list"


def tearDownModule():
    discard_clone()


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


class TestStepInvariants(unittest.TestCase):
    def test_a_kind_refuses_a_command_it_cannot_hold(self):
        with self.assertRaises(ValueError) as raised:
            Step(StepKind.BUILTIN, Phase.BOOKKEEPING, Script("scripts/x.sh"), None, None)
        message = str(raised.exception)
        for part in ("builtin", "Script", "ArtifactAssertion"):
            self.assertIn(part, message)

    def test_a_kind_holds_a_command_it_allows(self):
        step = Step(StepKind.TOOL, Phase.PREFLIGHT, Script("scripts/x.sh"), None, None)
        self.assertEqual(render.render_step(step), f"{render.LD_SCRUB}./scripts/x.sh")

    def test_a_cargo_step_refuses_a_phase_that_bears_no_cargo(self):
        with self.assertRaises(ValueError) as raised:
            Step(
                StepKind.CARGO, Phase.PREFLIGHT, Cargo("clippy", Workspace(), (), "45m", ""), None, None
            )
        message = str(raised.exception)
        for part in ("Step", "cargo", "preflight"):
            self.assertIn(part, message)

    def test_a_cargo_bearing_phase_is_refused_on_any_other_kind(self):
        with self.assertRaises(ValueError) as raised:
            Step(StepKind.TOOL, Phase.CLIPPY, Script("scripts/x.sh"), None, None)
        message = str(raised.exception)
        for part in ("tool", "clippy"):
            self.assertIn(part, message)


class TestScriptLauncher(unittest.TestCase):
    """A Script's launcher is one axis: exec it, run it under bash, or run it under an isolated python3."""

    def test_exec_is_the_default(self):
        self.assertEqual(render.render_command(Script("scripts/x.sh")), "./scripts/x.sh")

    def test_bash(self):
        self.assertEqual(
            render.render_command(Script("scripts/x.sh", launcher=Launcher.BASH, wall="5m")),
            f"{render.KILL_AFTER} 5m bash scripts/x.sh",
        )

    def test_python(self):
        script = Script("scripts/x.py", ("check-registration",), launcher=Launcher.PYTHON)
        self.assertEqual(
            render.render_command(script), "python3 -I -B scripts/x.py check-registration"
        )

    def test_the_tagged_json_names_the_launcher(self):
        script = Script("scripts/x.py", ("check-registration",), launcher=Launcher.PYTHON)
        step = Step(StepKind.TOOL, Phase.PREFLIGHT, script, None, None)
        data = jsondata.to_data(step.command, tagged=True)
        self.assertEqual(data["type"], "Script")
        self.assertEqual(data["launcher"], "python")


class TestRefusedInvariant(unittest.TestCase):
    """A refusal is a failure, so Refused never carries exit code 0, and a producer that would build one fails closed."""

    def test_a_refusal_with_exit_code_0_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            Refused(("gave-up",), 0)
        message = str(raised.exception)
        self.assertIn("Refused", message)
        self.assertIn("gave-up", message)

    def test_a_refusal_with_a_failure_status_is_built(self):
        self.assertEqual(Refused(("x",), 2).exit_code, 2)


class TestEmitterGateDeclarations(unittest.TestCase):
    """build_steps keeps each emitter's declared gate paths the complete list (PRD D12)."""

    @classmethod
    def setUpClass(cls):
        cls.inputs = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))

    def emitter(self, declared):
        step = Step(StepKind.TOOL, Phase.PREFLIGHT, Script("scripts/named.sh"), "scripts/named.sh", None)
        return build.Emitter("probe emitter", declared, lambda _inputs: (step,))

    def test_an_undeclared_gate_path_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            build.build_steps(self.inputs, (self.emitter(("scripts/other.sh",)),))
        message = str(raised.exception)
        self.assertIn("'probe emitter'", message)
        self.assertIn("'scripts/named.sh'", message)

    def test_a_declared_gate_path_is_kept(self):
        steps = build.build_steps(self.inputs, (self.emitter(("scripts/named.sh",)),))
        self.assertEqual([step.gate_path for step in steps], ["scripts/named.sh"])


class TestQuotedTextRecords(unittest.TestCase):
    """A record whose text renders inside single quotes refuses a single quote."""

    def test_guarded_else_warning(self):
        with self.assertRaises(ValueError):
            Guarded("-f", "a.sh", Script("a.sh"), "it's missing")

    def test_artifact_assertion_error(self):
        with self.assertRaises(ValueError):
            ArtifactAssertion("Cargo.toml", "target/x", "don't skip")

    def test_node_project_command(self):
        with self.assertRaises(ValueError):
            NodeProject("-d", "gui", "gui", 15, ("npm run 'typecheck'",))

    def test_node_project_command_is_never_a_compound(self):
        with self.assertRaises(ValueError):
            NodeProject("-d", "gui", "gui", 15, ("npm ci && npm test",))

    def test_node_project_wraps_only_several_commands(self):
        one = NodeProject("-f", "t/package-lock.json", "t", 10, ("npm ci",))
        two = NodeProject("-f", "t/package-lock.json", "t", 10, ("npm ci", "npm test"))
        self.assertEqual(
            render.render_command(one),
            "if test -f t/package-lock.json; then (cd t && timeout --kill-after=60 10m npm ci); fi",
        )
        self.assertIn("bash -c 'npm ci && npm test'", render.render_command(two))

    def test_vitest_recorded_paths(self):
        project = NodeProject("-d", "gui", "gui", 15, ("npm ci",))
        for field in ("events", "record"):
            paths = {"events": "e.jsonl", "record": "r.json", field: 'a"b'}
            with self.subTest(field=field), self.assertRaises(ValueError) as raised:
                VitestRecorded(project, **paths)
            self.assertIn(field, str(raised.exception))

    def test_vitest_recorded_records_after_the_project_and_keeps_its_status(self):
        project = NodeProject("-d", "gui", "gui", 15, ("npm ci",))
        text = render.render_command(VitestRecorded(project, "t/e.jsonl", "t/r.json"))
        self.assertEqual(
            text,
            '( export REIFY_VITEST_CONFIRM_EVENTS="$(realpath -m "t/e.jsonl")"; '
            'rm -f "t/r.json"; mkdir -p "$(dirname "$REIFY_VITEST_CONFIRM_EVENTS")"; '
            f': > "$REIFY_VITEST_CONFIRM_EVENTS"; {render.render_command(project)}; _confirm_rc=$?; '
            'python3 -I -B scripts/vitest-confirm-record.py --step-rc "$_confirm_rc" '
            '--events "t/e.jsonl" --record "t/r.json" >&2 || true; exit $_confirm_rc )',
        )


class TestSourceDelta(unittest.TestCase):
    """bashcall.source_delta over a scratch $HOME/.cargo/env."""

    def delta_of(self, text, **env):
        with tempfile.TemporaryDirectory() as home:
            (Path(home) / ".cargo").mkdir()
            (Path(home) / ".cargo" / "env").write_text(text, encoding="utf-8")
            return bashcall.source_delta(
                SourcedFile(".cargo/env"), REPO_ROOT, base_env(HOME=home, **env)
            )

    def test_assignments_and_removals(self):
        delta = self.delta_of(
            "export DELTA_SET=one\nunset DELTA_GONE\n", DELTA_GONE="x", DELTA_KEPT="y"
        )
        self.assertEqual(delta.assigned, (("DELTA_SET", "one"),))
        self.assertEqual(delta.removed, ("DELTA_GONE",))

    def test_the_files_own_stdout_is_not_an_environment_record(self):
        delta = self.delta_of("printf 'noise without a newline'\nexport DELTA_SET=one\n")
        self.assertEqual(delta.assigned, (("DELTA_SET", "one"),))
        self.assertEqual(delta.removed, ())

    def test_a_file_that_ends_the_shell_is_an_error_not_an_empty_environment(self):
        with self.assertRaises(BashCallError) as raised:
            self.delta_of("exit 0\n")
        self.assertIn("ended before", str(raised.exception))

    def test_a_failing_file_is_an_error(self):
        with self.assertRaises(BashCallError):
            self.delta_of("return 3\n")


class TestSeamShellOptions(unittest.TestCase):
    """bashcall's lib seams run under the shell options verify.sh's call sites run under.

    verify.sh runs under `set -euo pipefail` and calls lib functions inside
    `$(...)` or under `||`, where errexit does not reach: so nounset and
    pipefail hold in a call and errexit does not. A lib whose sourcing ends
    in a failing pipeline is not sourced.
    """

    LIB = "lib.sh"
    FUNCTIONS = (
        "piped(){ false | true; }\n"
        'unbound(){ echo "${B1_SEAM_UNSET_VAR}"; }\n'
        "continues(){ false; echo after; }\n"
    )

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo_root = Path(scratch.name)
        self.env = base_env()
        self.env.pop("B1_SEAM_UNSET_VAR", None)

    def write_lib(self, text):
        (self.repo_root / self.LIB).write_text(text, encoding="utf-8")

    def ask(self, function):
        self.write_lib(self.FUNCTIONS)
        return bashcall.ask(bashcall.BashCall(self.LIB, function), (), self.repo_root, self.env)

    def test_a_failing_pipeline_stage_fails_the_call(self):
        self.assertNotEqual(self.ask("piped").returncode, 0)
        with self.assertRaises(BashCallError):
            bashcall.run(bashcall.BashCall(self.LIB, "piped"), (), self.repo_root, self.env)

    def test_an_unset_variable_fails_the_call(self):
        result = self.ask("unbound")
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(
            any("B1_SEAM_UNSET_VAR: unbound variable" in line for line in result.stderr_lines),
            result.stderr_lines,
        )

    def test_a_failing_command_does_not_end_the_call(self):
        result = self.ask("continues")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.lines, ("after",))

    def test_a_lib_whose_top_level_pipeline_fails_is_not_sourced(self):
        self.write_lib("B1_EXPORTED=x; export B1_EXPORTED; false | true\n")
        with self.assertRaises(BashCallError):
            bashcall.read_export(bashcall.BashExport(self.LIB, "B1_EXPORTED"), self.repo_root, self.env)


class TestNotCalled(unittest.TestCase):
    """bashcall.ask reports a function that never ran as a NotCalled, never as a status.

    bash's `source` exits 1 for a lib it cannot read, which is also the answer
    a status-as-answer predicate gives, so only a CallResult carries the
    function's own status.
    """

    LIB = "lib.sh"
    CALL = bashcall.BashCall(LIB, "f")

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo_root = Path(scratch.name)
        self.env = base_env()

    def ask(self, lib_text, call=CALL):
        if lib_text is not None:
            (self.repo_root / self.LIB).write_text(lib_text, encoding="utf-8")
        return bashcall.ask(call, (), self.repo_root, self.env)

    def assert_not_called(self, answer, status):
        self.assertIsInstance(answer, bashcall.NotCalled)
        self.assertEqual(answer.result.returncode, status, answer.result.stderr)

    def assert_called(self, answer):
        self.assertNotIsInstance(answer, bashcall.NotCalled)

    def test_a_missing_lib_is_not_called(self):
        answer = self.ask(None, bashcall.BashCall("absent.sh", "f"))
        self.assert_not_called(answer, 1)
        self.assertIn("absent.sh", answer.result.stderr)

    def test_a_lib_whose_sourcing_returns_1_is_not_called(self):
        self.assert_not_called(self.ask("return 1\nf(){ :; }\n"), 1)

    def test_a_lib_that_ends_the_shell_with_0_is_not_called(self):
        self.assert_not_called(self.ask("exit 0\nf(){ echo out; }\n"), 0)

    def test_a_lib_with_a_syntax_error_is_not_called(self):
        self.assert_not_called(self.ask("if then\n"), 2)

    def test_a_lib_without_the_function_is_not_called(self):
        answer = self.ask("g(){ :; }\n")
        self.assert_not_called(answer, 127)
        self.assertIn("f: not a function", answer.result.stderr)

    def test_bash_that_cannot_start_is_not_called(self):
        no_bash = self.repo_root / "no-bash"
        no_bash.mkdir()
        self.env["PATH"] = str(no_bash)
        self.assert_not_called(self.ask("f(){ :; }\n"), 127)

    def test_the_functions_1_is_its_answer(self):
        answer = self.ask("f(){ echo out; echo err >&2; return 1; }\n")
        self.assert_called(answer)
        self.assertEqual(answer.returncode, 1)
        self.assertEqual(answer.lines, ("out",))
        self.assertEqual(answer.stderr_lines, ("err",))

    def test_load_time_stderr_is_kept_byte_for_byte(self):
        answer = self.ask("printf 'loading' >&2\nf(){ echo err >&2; }\n")
        self.assert_called(answer)
        self.assertEqual(answer.stderr, "loadingerr\n")

    def test_a_lib_shadowing_printf_is_still_called(self):
        answer = self.ask("printf(){ :; }\nf(){ return 1; }\n")
        self.assert_called(answer)
        self.assertEqual(answer.returncode, 1)

    def test_run_raises_for_a_function_that_never_ran(self):
        (self.repo_root / self.LIB).write_text("exit 0\nf(){ echo out; }\n", encoding="utf-8")
        with self.assertRaises(BashCallError) as raised:
            bashcall.run(self.CALL, (), self.repo_root, self.env)
        self.assertEqual(raised.exception.result.returncode, 0)


class TestReleaseDeclaredNotCalled(unittest.TestCase):
    """releasescope.release_declared refuses when release_declared_set never ran.

    bash's top-level `source` under `set -e` ends the run with the shell's
    status and stderr. For a non-zero status the port keeps both, as the
    missing-lib (1) and return-2 cases pin. For a 0, which in bash ends the
    run as a success having planned nothing, the port keeps the stderr and
    refuses with 1 (PRD D8, listed divergence).
    """

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo_root = Path(scratch.name)
        (self.repo_root / "scripts").mkdir()

    def declared(self, lib_text):
        if lib_text is not None:
            (self.repo_root / "scripts" / "release-scope-lib.sh").write_text(lib_text, encoding="utf-8")
        return releasescope.release_declared(self.repo_root, base_env())

    def test_a_lib_that_ends_the_shell_with_0_is_refused_with_1_not_0(self):
        declared = self.declared("echo gave-up >&2\nexit 0\nrelease_declared_set(){ echo some-crate; }\n")
        self.assertEqual(declared, Refused(("gave-up", RELEASE_NEVER_RAN_LINE), 1))

    def test_a_missing_lib_is_refused_with_1(self):
        declared = self.declared(None)
        self.assertIsInstance(declared, Refused)
        self.assertEqual(declared.exit_code, 1)

    def test_a_lib_whose_sourcing_returns_2_is_refused_with_2(self):
        declared = self.declared("return 2\n")
        self.assertIsInstance(declared, Refused)
        self.assertEqual(declared.exit_code, 2)

    def test_control_a_sourced_lib_answers_its_declared_set(self):
        self.assertEqual(self.declared("release_declared_set(){ echo some-crate; }\n"), ("some-crate",))


class TestReleaseLibEndingTheShellWithZero(InClone):
    """verify.py refuses, rather than exiting 0 with no plan, when the clone's scripts/release-scope-lib.sh ends the shell with 0 while sourced."""

    def setUp(self):
        super().setUp()
        self.clone.append(releasescope.RELEASE_DECLARED_SET.lib, "\necho gave-up >&2\nexit 0\n")

    def test_verify_py_refuses_with_1_and_prints_no_plan(self):
        outcome = self.clone.py(["lint", "--scope", "all", "--print-plan"], base_env())
        self.assertEqual(outcome.returncode, 1, outcome.stderr)
        self.assertEqual(outcome.stdout, "")
        self.assertEqual(outcome.stderr.splitlines()[-2:], ["gave-up", RELEASE_NEVER_RAN_LINE])


class TestNextestConfigPath(unittest.TestCase):
    """nextest.nextest_config_path's three arms.

    No --print-plan reaches the generate arm (it is the executor's, from ε),
    so this class drives the function itself, in the repo checkout.
    """

    PLACEHOLDER_NAME = "reify-nextest-occt.<print-plan-placeholder>"
    DIE_LINE = (
        "verify.sh: ERROR — gen-nextest-config.sh refused to generate the nextest "
        "config (exit 64); its diagnostic is immediately above"
    )

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.tmpdir = Path(scratch.name)

    def config_files(self) -> set[Path]:
        return set(self.tmpdir.glob(f"{GENERATED_CONFIG_PREFIX}*"))

    def generator_stderr(self, env, test_threads) -> list[str]:
        """What gen-nextest-config.sh itself prints on stderr under `env` and the CLI thread count."""
        run = subprocess.run(
            [str(REPO_ROOT / nextest.GEN_NEXTEST_CONFIG.path)],
            cwd=REPO_ROOT,
            env={**env, nextest.CLI_TEST_THREADS: str(test_threads)},
            capture_output=True,
            text=True,
        )
        if run.returncode == 0:
            Path(run.stdout.rstrip("\n")).unlink(missing_ok=True)
        return run.stderr.splitlines()

    def config_path(self, executing, raw_env, planning_env=None, test_threads=None):
        return nextest.nextest_config_path(
            executing,
            raw_env,
            raw_env if planning_env is None else planning_env,
            test_threads,
            REPO_ROOT,
        )

    def test_an_override_is_the_callers_file_in_both_modes(self):
        env = base_env(REIFY_VERIFY_NEXTEST_CONFIG="/some/caller.toml", TMPDIR=str(self.tmpdir))
        for executing in (False, True):
            with self.subTest(executing=executing):
                config = self.config_path(executing, env)
                self.assertEqual(
                    config, nextest.NextestConfig("/some/caller.toml", nextest.ConfigOrigin.OVERRIDE)
                )
        self.assertEqual(self.config_files(), set())

    def test_the_override_is_read_from_the_raw_env(self):
        raw = base_env(TMPDIR=str(self.tmpdir))
        planning = dict(raw, REIFY_VERIFY_NEXTEST_CONFIG="/planning/only.toml")
        config = self.config_path(False, raw, planning)
        self.assertEqual(config.origin, nextest.ConfigOrigin.PLACEHOLDER)

    def test_print_mode_names_the_placeholder_under_the_planning_tmpdir(self):
        raw = base_env(TMPDIR="/raw/tmp")
        planning = dict(raw, TMPDIR=str(self.tmpdir))
        config = self.config_path(False, raw, planning)
        self.assertEqual(
            config,
            nextest.NextestConfig(
                f"{self.tmpdir}/{self.PLACEHOLDER_NAME}", nextest.ConfigOrigin.PLACEHOLDER
            ),
        )
        self.assertEqual(self.config_files(), set())

    def test_an_unset_or_empty_tmpdir_falls_back_to_tmp(self):
        unset = {k: v for k, v in base_env().items() if k != "TMPDIR"}
        for label, env in (("unset", unset), ("empty", dict(unset, TMPDIR=""))):
            with self.subTest(tmpdir=label):
                config = self.config_path(False, env)
                self.assertEqual(config.path, f"/tmp/{self.PLACEHOLDER_NAME}")
                self.assertEqual(config.origin, nextest.ConfigOrigin.PLACEHOLDER)

    def test_execute_mode_generates_one_file_the_executor_owns(self):
        env = base_env(TMPDIR=str(self.tmpdir), REIFY_NEXTEST_TEST_THREADS="2")
        config = self.config_path(True, env)
        self.assertIsInstance(config, nextest.NextestConfig)
        self.addCleanup(Path(config.path).unlink, missing_ok=True)
        self.assertEqual(config.origin, nextest.ConfigOrigin.GENERATED)
        self.assertEqual(config.diagnostics, ())
        self.assertFalse(config.path.endswith("\n"), config.path)
        self.assertEqual(self.config_files(), {Path(config.path)})
        self.assertTrue(Path(config.path).is_file())

    def test_a_generated_config_carries_the_generators_success_note(self):
        env = base_env(TMPDIR=str(self.tmpdir), REIFY_NEXTEST_TEST_THREADS="2")
        config = self.config_path(True, env, test_threads=1)
        self.assertIsInstance(config, nextest.NextestConfig)
        self.addCleanup(Path(config.path).unlink, missing_ok=True)
        self.assertEqual(config.origin, nextest.ConfigOrigin.GENERATED)
        expected = self.generator_stderr(env, 1)
        self.assertTrue(expected, "premise: a CLI cap under the pool makes the generator print a note")
        self.assertEqual(list(config.diagnostics), expected)

    def test_a_cli_thread_count_above_the_pool_is_the_generators_refusal(self):
        env = base_env(TMPDIR=str(self.tmpdir), REIFY_NEXTEST_TEST_THREADS="2")
        before = dict(env)
        refused = self.config_path(True, env, test_threads=8)
        self.assertIsInstance(refused, Refused)
        self.assertEqual(refused.exit_code, 64)
        self.assertEqual(refused.lines[-1], self.DIE_LINE)
        expected = self.generator_stderr(env, 8)
        self.assertTrue(expected, "premise: the generator prints why it refuses")
        self.assertEqual(list(refused.lines[:-1]), expected)
        self.assertEqual(env, before)
        self.assertNotIn("REIFY_NEXTEST_CLI_TEST_THREADS", env)
        self.assertEqual(self.config_files(), set())

    def generate(self, env) -> subprocess.CompletedProcess:
        return subprocess.run(
            [str(REPO_ROOT / nextest.GEN_NEXTEST_CONFIG.path)],
            cwd=REPO_ROOT,
            env=env,
            capture_output=True,
            text=True,
        )

    def generated_config(self, env) -> dict:
        """The config gen-nextest-config.sh writes under `env`, parsed as TOML."""
        run = self.generate(env)
        self.assertEqual(run.returncode, 0, run.stderr)
        path = Path(run.stdout.rstrip("\n"))
        self.addCleanup(path.unlink, missing_ok=True)
        return tomllib.loads(path.read_text())

    def mesh_worker_wrapper(self, config) -> list[str]:
        """The command of the one wrapper script every test runs under."""
        self.assertIn("wrapper-scripts", config.get("experimental", []))
        (entry,) = config["profile"]["default"]["scripts"]
        self.assertEqual(entry["filter"], "all()")
        wrappers = config["scripts"]["wrapper"]
        self.assertEqual(set(wrappers), {entry["run-wrapper"]})
        return wrappers[entry["run-wrapper"]]["command"]

    def test_the_generated_config_names_the_mesh_worker_to_every_test(self):
        config = self.generated_config(base_env(TMPDIR=str(self.tmpdir), REIFY_NEXTEST_TEST_THREADS="3"))
        self.assertEqual(
            self.mesh_worker_wrapper(config),
            ["env", f"REIFY_MESH_WORKER={REPO_ROOT}/target/debug/reify-mesh-worker"],
        )
        # The copy of .config/nextest.toml and its substitutions are still there.
        default = config["profile"]["default"]
        self.assertEqual(default["test-threads"], 3)
        self.assertIsInstance(config["test-groups"]["occt"]["max-threads"], int)

    def test_the_generated_config_and_the_readers_name_one_confirm_report(self):
        env = base_env(TMPDIR=str(self.tmpdir), REIFY_NEXTEST_TEST_THREADS="2")
        self.assertNotIn("REIFY_VERIFY_CONFIRM_JUNIT", env)
        config = nextest.generate_config(env, None, REPO_ROOT)
        self.assertIsInstance(config, nextest.NextestConfig)
        self.addCleanup(Path(config.path).unlink, missing_ok=True)
        generated = tomllib.loads(Path(config.path).read_text())
        # nextest resolves a profile's report under <target dir>/nextest/<profile>/.
        written = Path("target") / "nextest" / "default" / generated["profile"]["default"]["junit"]["path"]
        self.assertEqual(written, Path(nextest.confirm_report(env)))

    def test_the_confirm_report_test_seam_is_taken_verbatim(self):
        env = base_env(REIFY_VERIFY_CONFIRM_JUNIT="some/where/else.xml")
        self.assertEqual(nextest.confirm_report(env), "some/where/else.xml")

    def test_a_callers_mesh_worker_is_named_verbatim(self):
        config = self.generated_config(
            base_env(TMPDIR=str(self.tmpdir), REIFY_MESH_WORKER="/some/worker")
        )
        self.assertEqual(self.mesh_worker_wrapper(config), ["env", "REIFY_MESH_WORKER=/some/worker"])

    def test_the_cargo_target_runner_still_runs_inside_the_mesh_worker_wrapper(self):
        cargo_config = tomllib.loads((REPO_ROOT / ".cargo" / "config.toml").read_text())
        runner = cargo_config.get("target", {}).get("x86_64-unknown-linux-gnu", {}).get("runner")
        self.assertTrue(
            runner,
            "premise: .cargo/config.toml sets a target runner that puts the native-dep "
            "loader dirs on the path for the test binaries",
        )
        config = self.generated_config(base_env(TMPDIR=str(self.tmpdir)))
        (entry,) = config["profile"]["default"]["scripts"]
        wrapper = config["scripts"]["wrapper"][entry["run-wrapper"]]
        self.assertEqual(
            wrapper.get("target-runner"),
            "within-wrapper",
            "nextest's default for a wrapper is `ignore`, which drops the cargo target "
            f"runner {runner!r} for every test",
        )

    def test_a_mesh_worker_path_toml_cannot_hold_is_refused(self):
        for value in ('/a "quoted"/worker', "/a\\backslash/worker", "/a/new\nline"):
            with self.subTest(value=value):
                run = self.generate(base_env(TMPDIR=str(self.tmpdir), REIFY_MESH_WORKER=value))
                self.assertEqual(run.returncode, 64, run.stderr)
                self.assertEqual(run.stdout, "")
                self.assertIn("REIFY_MESH_WORKER", run.stderr)
                self.assertEqual(self.config_files(), set())

    def test_a_report_name_toml_or_the_readers_cannot_hold_is_refused(self):
        # One file beside nextest's other reports, in a TOML string held verbatim.
        for value in ("a/b.xml", 'a"b.xml', "a\\b.xml", "a\nb.xml", "a\tb.xml"):
            with self.subTest(value=value):
                run = self.generate(base_env(TMPDIR=str(self.tmpdir), **{nextest.JUNIT_NAME: value}))
                self.assertEqual(run.returncode, 64, run.stderr)
                self.assertEqual(run.stdout, "")
                errors = [line for line in run.stderr.splitlines() if line.startswith("gen-nextest-config.sh: ERROR")]
                self.assertEqual(len(errors), 1, run.stderr)
                self.assertIn(nextest.JUNIT_NAME, errors[0])
                self.assertEqual(self.config_files(), set())

    def test_a_relative_mesh_worker_path_is_refused(self):
        # nextest runs each test in its package's directory, so a relative
        # path would name another file there.
        for value in ("target/debug/reify-mesh-worker", "./reify-mesh-worker", "reify-mesh-worker"):
            with self.subTest(value=value):
                run = self.generate(base_env(TMPDIR=str(self.tmpdir), REIFY_MESH_WORKER=value))
                self.assertEqual(run.returncode, 64, run.stderr)
                self.assertEqual(run.stdout, "")
                self.assertIn(f"REIFY_MESH_WORKER={value}", run.stderr)
                self.assertEqual(self.config_files(), set())


class TestPlanInputsScrubPrefix(unittest.TestCase):
    def test_a_prefix_without_selective_infra_is_refused(self):
        inputs = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(inputs, git_env_scrub_prefix="env -u GIT_DIR")
        self.assertIn("selective infra", str(raised.exception))


def empty_region() -> testregion.TestRegion:
    """A test region with no pass, which a PlanInputs running the test family over RUN_RUST must hold."""
    runner = nextest.TestRunner(
        prio="", test_threads=None, config=None, heavy_filter="H",
        no_fail_fast=False, confirm=None,
    )
    return testregion.TestRegion(
        attempt_stamp=None, passes=(), gui_feature=None, runner=runner,
        heavy_header=HeavyPartition.INCLUDED, retry_applied=retry.NO_NEXTEST_SUBSETS, diagnostics=(),
    )


class TestPlanInputsTestRegion(unittest.TestCase):
    """PlanInputs holds a test region exactly when the plan has the test family over RUN_RUST."""

    @classmethod
    def setUpClass(cls):
        cls.inputs = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))

    def region(self) -> testregion.TestRegion:
        return empty_region()

    def test_a_region_on_a_plan_without_one_is_refused(self):
        self.assertTrue(self.inputs.decision.run_rust, "premise: scope all runs the Rust families")
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(self.inputs, test_region=self.region())
        message = str(raised.exception)
        self.assertIn("test_region=", message)
        self.assertIn("no test region", message)

    def test_no_region_on_a_plan_with_one_is_refused(self):
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(self.inputs, families=build.Families.of(Action.TEST))
        message = str(raised.exception)
        self.assertIn("test_region=None", message)
        self.assertIn("has a test region", message)


class TestQuotedRegionRecords(unittest.TestCase):
    """A region record rendered inside quotes refuses that quote, naming the record and field."""

    def assert_refused(self, build_record, record, field):
        with self.assertRaises(ValueError) as raised:
            build_record()
        message = str(raised.exception)
        self.assertIn(record, message)
        self.assertIn(field, message)

    def flags(self, **overrides):
        fields = dict(
            heavy=HeavyPartition.EXCLUDED, heavy_filter="package(a)", run_ignored=False,
            no_fail_fast=False, test_threads=None, retry_ids=(),
        )
        fields.update(overrides)
        return NextestFlags(**fields)

    def test_a_retry_id_holding_a_single_quote(self):
        self.assert_refused(lambda: self.flags(retry_ids=("it's::a_test",)), "NextestFlags", "retry_ids")

    def test_a_heavy_filter_holding_a_double_quote(self):
        self.assert_refused(lambda: self.flags(heavy_filter='test("x")'), "NextestFlags", "heavy_filter")

    def test_a_marker_holding_a_single_quote(self):
        self.assert_refused(lambda: Marker("it's skipped"), "Marker", "text")

    def test_an_attempt_stamp_path_holding_a_double_quote(self):
        self.assert_refused(
            lambda: AttemptStamp('target/"attempt".json', (Profile.DEBUG,)), "AttemptStamp", "path"
        )

    def test_a_heavy_filter_holding_a_single_quote_beside_retry_ids(self):
        self.assert_refused(
            lambda: self.flags(heavy_filter="test('x')", retry_ids=("a::b",)), "NextestFlags", "heavy_filter"
        )

    def test_a_heavy_filter_holding_a_single_quote_alone_is_double_quoted(self):
        run = nextest_run(flags=self.flags(heavy_filter="test('x')"))
        self.assertIn(""" -E "not (test('x'))" """, render.render_command(run))

    def test_a_confirm_path_holding_a_double_quote(self):
        for field in ("junit", "manifest", "sidecar"):
            with self.subTest(field=field):
                paths = {"junit": "j.xml", "manifest": "m.txt", "sidecar": "s.json", field: 'a"b'}
                self.assert_refused(
                    lambda: ConfirmRecorded(nextest_run(), profile=Profile.DEBUG, **paths),
                    "ConfirmRecorded",
                    field,
                )


def nextest_run(**overrides) -> NextestRun:
    fields = dict(
        selector=Workspace(), release=False, features=(), wall="60m", prio="",
        flags=NextestFlags(HeavyPartition.INCLUDED, "H", False, False, None, ()), config_file="c.toml",
    )
    fields.update(overrides)
    return NextestRun(**fields)


def recording_runner(**overrides) -> TestRunner:
    fields = dict(
        prio="", test_threads=None, config=OVERRIDE_CONFIG, heavy_filter="H",
        no_fail_fast=True, confirm=RECORDING,
    )
    fields.update(overrides)
    return TestRunner(**fields)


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
        walls=testregion.PassWalls(
            profile=MappingProxyType({Profile.DEBUG: "60m", Profile.RELEASE: "90m"}),
            build=MappingProxyType({Profile.DEBUG: "60m", Profile.RELEASE: None}),
            gui_feature="30m",
        ),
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


class TestSlotFdClosed(unittest.TestCase):
    """The slot-closed wrapper a CARGO step admits holds one test pass, bare or behind its crate's guard."""

    def test_a_bare_or_guarded_test_pass_is_held(self):
        nextest_pass = nextest_run()
        recorded_pass = ConfirmRecorded(nextest_pass, "j.xml", "m.txt", "s.json", Profile.DEBUG)
        bare = (nextest_pass, recorded_pass)
        # the bodies emit_pass puts behind a crate guard: a recording pass carries none
        guarded = (nextest_pass,)
        shapes = [(record, False) for record in bare] + [(record, True) for record in guarded]
        for record, is_guarded in shapes:
            with self.subTest(record=type(record).__name__, guarded=is_guarded):
                body = gatepaths.GUI_CRATE_GUARD.around(record) if is_guarded else record
                step = Step(StepKind.CARGO, Phase.DEBUG_NEXTEST, SlotFdClosed(body), None, None)
                self.assertTrue(render.render_step(step).endswith(" 9<&-"))

    def test_any_other_body_is_refused(self):
        bodies = (
            Script("scripts/x.sh"),
            Cargo("build", Workspace(), (), "60m", ""),
            Guarded("-f", "Cargo.toml", Script("scripts/x.sh")),
            Guarded("-f", "Cargo.toml", Chain((nextest_run(), Script("scripts/x.sh")))),
        )
        for body in bodies:
            with self.subTest(body=body):
                with self.assertRaises(ValueError) as raised:
                    SlotFdClosed(body)
                self.assertIn("SlotFdClosed", str(raised.exception))


def nextest_build(**overrides):
    fields = dict(selector=Workspace(), release=False, features=(), wall="60m", prio="", config_file="c.toml")
    fields.update(overrides)
    return NextestBuild(**fields)


def debug_spec(**overrides) -> PassSpec:
    fields = dict(kind=PassKind.PROFILE, profile=Profile.DEBUG, selector=Packages(("reify-doc",)),
                  wall="60m", build_wall="45m")
    fields.update(overrides)
    return PassSpec(**fields)


FAIL_FAST_BUILD = (
    "timeout --kill-after=60 45m cargo nextest run --no-run -p reify-doc --config-file /caller/nextest.toml 9<&-"
)


class TestDebugPassBuild(unittest.TestCase):
    """The debug profile pass builds as its own step, under its own wall and in its own ledger phase,
    right before it runs (task 12901); the release and gui-feature passes keep one step each."""

    def test_a_build_renders_the_runs_target_and_config_and_no_run_only_flag(self):
        cases = (
            (
                nextest_build(prio="nice -n 5 "),
                "timeout --kill-after=60 60m nice -n 5 cargo nextest run --no-run --workspace --config-file c.toml",
            ),
            (
                nextest_build(
                    selector=Packages(("reify-doc", "reify-cli")), release=True, features=("gui",), wall="7m"
                ),
                "timeout --kill-after=60 7m cargo nextest run --no-run -p reify-doc -p reify-cli --release "
                "--features gui --config-file c.toml",
            ),
        )
        for record, expected in cases:
            with self.subTest(expected=expected):
                self.assertEqual(render.render_command(record), expected)

    def test_the_slot_closed_wrapper_holds_a_bare_build(self):
        step = Step(StepKind.CARGO, Phase.DEBUG_NEXTEST_BUILD, SlotFdClosed(nextest_build()), None, None)
        self.assertTrue(render.render_step(step).endswith(" 9<&-"))
        for body in (
            Script("scripts/x.sh"),
            Guarded("-f", "Cargo.toml", Chain((Script("scripts/x.sh"), nextest_build()))),
        ):
            with self.subTest(body=body):
                with self.assertRaises(ValueError) as raised:
                    SlotFdClosed(body)
                self.assertIn("SlotFdClosed", str(raised.exception))

    def test_the_build_phase_bears_cargo_and_is_no_nextest_pass(self):
        phase = Phase.DEBUG_NEXTEST_BUILD
        self.assertEqual(phase.value, "debug_nextest_build")
        self.assertTrue(phase.cargo_bearing)
        self.assertFalse(phase.nextest)

    def test_a_spec_with_a_build_wall_emits_its_build(self):
        for runner in (recording_runner(), recording_runner(confirm=None, no_fail_fast=False)):
            with self.subTest(no_fail_fast=runner.no_fail_fast):
                step = nextest.emit_build(debug_spec(), runner)
                self.assertEqual(
                    (step.kind, step.phase, step.counted_by, step.defers_failure, step.gate_path, step.guard_file),
                    (StepKind.CARGO, Phase.DEBUG_NEXTEST_BUILD, None, runner.no_fail_fast, None, None),
                )
                self.assertEqual(render.render_step(step), FAIL_FAST_BUILD)

    def test_the_build_names_what_the_run_runs(self):
        runner = recording_runner(confirm=None, no_fail_fast=False, prio="nice -n 5 ")
        spec = debug_spec(selector=Packages(("reify-doc", "reify-cli")), features=("x",))
        build_text = render.render_step(nextest.emit_build(spec, runner))
        run_text = render.render_step(nextest.emit_pass(spec, runner))
        self.assertEqual(
            build_text.replace(" 45m ", " 60m ").replace("nextest run --no-run ", "nextest run "), run_text
        )

    def test_a_spec_without_a_build_wall_emits_none(self):
        runner = recording_runner(confirm=None, no_fail_fast=False)
        for spec in (
            PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m"),
            PassSpec(PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", features=("gui",),
                     guard=gatepaths.GUI_CRATE_GUARD),
        ):
            with self.subTest(spec=spec.kind.value):
                self.assertIsNone(nextest.emit_build(spec, runner))

    def test_the_gui_feature_pass_carries_no_build_wall(self):
        with self.assertRaises(ValueError) as raised:
            PassSpec(PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", build_wall="45m")
        self.assertIn("gui-feature", str(raised.exception))

    def test_a_profile_without_a_build_phase_takes_no_build_wall(self):
        self.assertIsNone(policy.PROFILE_TABLE[Profile.RELEASE].build_phase, "premise: release has none")
        with self.assertRaises(ValueError) as raised:
            PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m", build_wall="60m")
        message = str(raised.exception)
        for part in ("release", "build phase", "'60m'"):
            self.assertIn(part, message)

    def test_the_build_logs_under_its_profiles_build_phase(self):
        step = nextest.emit_build(debug_spec(), recording_runner(confirm=None, no_fail_fast=False))
        self.assertEqual(step.phase, policy.PROFILE_TABLE[Profile.DEBUG].build_phase)

    def test_a_profile_sets_its_build_wall_knob_and_build_phase_together(self):
        release = policy.PROFILE_TABLE[Profile.RELEASE]
        cases = (
            ("a knob without a phase", {"build_wall_knob": knobs.TEST_BUILD_TIMEOUT}, "together"),
            ("a phase without a knob", {"build_phase": Phase.DEBUG_NEXTEST_BUILD}, "together"),
            (
                "a nextest phase",
                {"build_wall_knob": knobs.TEST_BUILD_TIMEOUT, "build_phase": Phase.RELEASE_NEXTEST},
                "no nextest phase",
            ),
            (
                "a phase bearing no cargo",
                {"build_wall_knob": knobs.TEST_BUILD_TIMEOUT, "build_phase": Phase.POSTFLIGHT},
                "bears cargo",
            ),
        )
        for label, cells, part in cases:
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    dataclasses.replace(release, **cells)
                self.assertIn(part, str(raised.exception))
        opted_in = dataclasses.replace(
            release, build_wall_knob=knobs.TEST_BUILD_TIMEOUT, build_phase=Phase.DEBUG_NEXTEST_BUILD
        )
        self.assertEqual(opted_in.build_phase, Phase.DEBUG_NEXTEST_BUILD)

    def test_a_build_without_a_config_is_refused(self):
        runner = recording_runner(config=None, confirm=None, no_fail_fast=False)
        with self.assertRaises(ValueError) as raised:
            nextest.emit_build(debug_spec(), runner)
        message = str(raised.exception)
        for part in ("emit_build", "config", "profile=debug"):
            self.assertIn(part, message)

    def test_a_retry_narrowed_pass_still_builds_unfiltered(self):
        runner = recording_runner(confirm=None, no_fail_fast=False)
        narrowed = debug_spec(heavy=HeavyPartition.EXCLUDED, retry_ids=("a::b", "c::d"))
        self.assertIn(" -E ", render.render_step(nextest.emit_pass(narrowed, runner)), "premise: the run filters")
        self.assertEqual(render.render_step(nextest.emit_build(narrowed, runner)), FAIL_FAST_BUILD)

    def region_steps(self, role: Role, after=(), **overrides) -> tuple[Step, ...]:
        region = testregion.resolve(region_inputs(role, **overrides))
        self.assertIsInstance(region, testregion.TestRegion)
        return testregion.steps(region, after)

    def test_the_build_runs_inside_the_slot_right_before_the_debug_pass(self):
        after = (Step(StepKind.TOOL, Phase.POSTFLIGHT, Script("scripts/after.sh"), None, None),)
        for role in Role:
            with self.subTest(role=role.value):
                steps = self.region_steps(role, after)
                phases = [step.phase for step in steps]
                self.assertEqual(phases.count(Phase.DEBUG_NEXTEST_BUILD), 1, phases)
                build_at, run_at = phases.index(Phase.DEBUG_NEXTEST_BUILD), phases.index(Phase.DEBUG_NEXTEST)
                self.assertEqual(build_at, run_at - 1, phases)
                self.assertLess(phases.index(Phase.TEST_SLOT_ACQUIRE), build_at, phases)
                self.assertEqual(steps[run_at + 1], after[0], phases)
                self.assertNotIn(Phase.DEBUG_NEXTEST_BUILD, phases[run_at:], phases)

    def test_no_build_without_a_debug_pass(self):
        cases = (
            ("release only", {"profiles": (Profile.RELEASE,)}),
            ("release only, skipped", {"profiles": (Profile.RELEASE,), "release_delta_skips": True}),
        )
        for label, overrides in cases:
            with self.subTest(label):
                phases = [step.phase for step in self.region_steps(Role.MERGE, **overrides)]
                self.assertNotIn(Phase.DEBUG_NEXTEST_BUILD, phases)

    def test_a_skipped_release_pass_takes_no_build(self):
        phases = [step.phase for step in self.region_steps(Role.MERGE, release_delta_skips=True)]
        self.assertIn(Phase.RELEASE_SKIP_MARKER, phases, "premise: the release pass is skipped")
        self.assertEqual(phases.count(Phase.DEBUG_NEXTEST_BUILD), 1, phases)
        self.assertNotEqual(phases[phases.index(Phase.RELEASE_SKIP_MARKER) - 1], Phase.DEBUG_NEXTEST_BUILD)


class TestPassInvariants(unittest.TestCase):
    """A recording runner runs --no-fail-fast; the gui-feature pass is never filtered nor recorded;
    a recording pass carries no guard."""

    def test_a_recording_runner_runs_no_fail_fast(self):
        with self.assertRaises(ValueError) as raised:
            recording_runner(no_fail_fast=False)
        message = str(raised.exception)
        for part in ("TestRunner", "--no-fail-fast", "records=True", "fail_fast=True"):
            self.assertIn(part, message)

    def test_the_gui_feature_pass_carries_no_filter(self):
        for label, extra in (
            ("heavy excluded", {"heavy": HeavyPartition.EXCLUDED}),
            ("retry ids", {"retry_ids": ("a::b",)}),
            ("ignored tests", {"run_ignored": True}),
        ):
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    PassSpec(PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", **extra)
                self.assertIn("gui-feature", str(raised.exception))

    def test_a_recording_pass_carries_no_guard(self):
        guard = gatepaths.GUI_CRATE_GUARD
        with self.assertRaises(ValueError) as raised:
            PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m", guard=guard)
        message = str(raised.exception)
        for part in ("PassSpec", f"claimed by {CONFIRM_RECORDER}", guard.setup.path):
            self.assertIn(part, message)
        PassSpec(PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", features=("gui",), guard=guard)

    def test_emitting_a_guarded_recorded_pass_is_refused_even_past_a_loosened_spec(self):
        guard = gatepaths.GUI_CRATE_GUARD
        with mock.patch.object(PassSpec, "__post_init__", lambda self: None):
            spec = PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m", guard=guard)
        with self.assertRaises(ValueError) as raised:
            nextest.emit_pass(spec, recording_runner())
        message = str(raised.exception)
        for part in ("emit_pass", f"claimed by {CONFIRM_RECORDER}", guard.setup.path):
            self.assertIn(part, message)

    def test_only_a_profile_pass_records(self):
        runner = recording_runner()
        profile = nextest.emit_pass(PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m"), runner)
        gui = nextest.emit_pass(
            PassSpec(
                PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", features=("gui",),
                guard=gatepaths.GUI_CRATE_GUARD,
            ),
            runner,
        )
        self.assertIn(f"./{CONFIRM_RECORDER} record", render.render_step(profile))
        self.assertEqual(profile.gate_path, CONFIRM_RECORDER)
        self.assertNotIn(CONFIRM_RECORDER, render.render_step(gui))
        self.assertEqual(gui.gate_path, gatepaths.GUI_CRATE_GUARD.setup.path)

    def test_the_kind_not_the_features_names_the_phase(self):
        runner = recording_runner(confirm=None, no_fail_fast=False)
        gui = PassSpec(PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m")
        cases = (
            (gui, runner, Phase.GUI_FEATURE_NEXTEST),
            (PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m", features=("x",)), runner, Phase.DEBUG_NEXTEST),
            (PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m"), runner, Phase.RELEASE_NEXTEST),
        )
        for spec, run_as, phase in cases:
            with self.subTest(phase=phase.value):
                self.assertEqual(nextest.emit_pass(spec, run_as).phase, phase)

    def test_every_roles_region_resolves(self):
        for role in Role:
            with self.subTest(role=role.value):
                region = testregion.resolve(region_inputs(role))
                self.assertIsInstance(region, testregion.TestRegion)
                gui = [step for step in testregion.steps(region) if step.phase is Phase.GUI_FEATURE_NEXTEST]
                self.assertEqual(len(gui), int(policy.ROLE_TABLE[role].gui_feature_test_pass))
                for step in gui:
                    self.assertNotIn(CONFIRM_RECORDER, render.render_step(step))


class TestDeferredFailure(unittest.TestCase):
    """Only a step holding one of DEFERRING_ROWS' commands defers its failure: a test pass does exactly when
    its runner runs --no-fail-fast, and a node-lane step (the gui, sidecar and tree-sitter projects and the
    background lane's join) exactly when the role does not fail fast; the text plan notes that exception to
    stop-on-first-failure above each deferring step, and its JSON step record carries the fact."""

    @classmethod
    def setUpClass(cls):
        cls.inputs = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))

    def plan(self, steps) -> Plan:
        header = PlanHeader(Action.TEST, ProfileSelection.BOTH, Scope.ALL, False, Role.OFFLINE, None)
        return Plan(
            retry_marker=None, header=header, selective_infra_note=False, scope=self.inputs.decision,
            narrowing=self.inputs.narrowing, heavy_partition=None, steps=steps,
        )

    def test_a_step_defers_its_failure_exactly_when_it_holds_a_deferring_command(self):
        samples = (*command_samples(), (StepKind.SENTINEL, Phase.TEST_SLOT_RELEASE, SemaphoreRelease()))
        for allowed in DEFERRING_ROWS:
            self.assertTrue(any(type(command) is allowed for _, _, command in samples), f"premise: a {allowed}")
        for kind, phase, command in samples:
            with self.subTest(command=type(command).__name__, kind=kind.value):
                if isinstance(command, DEFERRING_ROWS):
                    self.assertIs(Step(kind, phase, command, None, None, defers_failure=True).defers_failure, True)
                    continue
                with self.assertRaises(ValueError) as raised:
                    Step(kind, phase, command, None, None, defers_failure=True)
                message = str(raised.exception)
                for part in ("Step", kind.value, type(command).__name__):
                    self.assertIn(part, message)

    def node_steps(self, role: Role, action: Action) -> tuple[Step, ...]:
        """build_steps over the merge lint inputs running `action`'s families with a vitest-running node
        lane, as `role` (offline: its policy and an empty selection, needing no scrub prefix)."""
        families = build.Families.of(action)
        fields = dict(
            families=families,
            test_region=empty_region() if families.test else None,
            node_lane=build.NodeLane.compose(families, self.inputs.decision, build.VitestArm("")),
        )
        if role is Role.OFFLINE:
            fields.update(role_policy=policy.ROLE_TABLE[Role.OFFLINE], selection=Selection(()))
        return build.build_steps(dataclasses.replace(self.inputs, **fields))

    def test_a_node_lane_step_defers_exactly_when_the_role_does_not_fail_fast(self):
        self.assertEqual([policy.ROLE_TABLE[role].fail_fast for role in ROLES_BY_FAIL_FAST], [False, True])
        for role, defers in zip(ROLES_BY_FAIL_FAST, (True, False)):
            with self.subTest(role=role.value):
                plain = [step.defers_failure for step in self.node_steps(role, Action.TEST)
                         if step.phase is Phase.GUI_NODE]
                self.assertEqual(plain, [defers] * 3)
                background = self.node_steps(role, Action.ALL)
                (join,) = [step for step in background if step.phase is Phase.GUI_NODE_JOIN]
                self.assertIs(join.defers_failure, defers)
                (start,) = [step for step in background if step.phase is Phase.GUI_NODE_LAUNCH]
                self.assertIs(start.defers_failure, False)

    def test_a_pass_defers_exactly_when_its_runner_runs_no_fail_fast(self):
        spec = PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m")
        self.assertTrue(nextest.emit_pass(spec, recording_runner()).defers_failure)
        fail_fast = recording_runner(confirm=None, no_fail_fast=False)
        self.assertFalse(nextest.emit_pass(spec, fail_fast).defers_failure)

    def test_the_plan_notes_each_deferring_step(self):
        deferring = nextest.emit_pass(
            PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m"), recording_runner()
        )
        plain = nextest.emit_pass(
            PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m"),
            recording_runner(confirm=None, no_fail_fast=False),
        )
        plan = self.plan((deferring, plain))
        lines = render.render_text(plan)
        self.assertEqual(lines.count(render.DEFERRED_FAILURE_NOTE), 1)
        self.assertEqual(lines[lines.index(render.render_step(deferring)) - 1], render.DEFERRED_FAILURE_NOTE)
        self.assertNotEqual(lines[lines.index(render.render_step(plain)) - 1], render.DEFERRED_FAILURE_NOTE)
        steps = [
            record for record in map(json.loads, render.render_json(plan)) if record["record"] == "step"
        ]
        self.assertEqual([step["defers_failure"] for step in steps], [True, False])
        self.assertEqual(
            [step["render"] for step in steps], [render.render_step(deferring), render.render_step(plain)]
        )


class TestRunnerArm(unittest.TestCase):
    """Every pass the runner emits names its config; config None only means no pass names a config."""

    def test_a_nextest_runner_without_a_config_refuses_to_emit_a_pass(self):
        runner = recording_runner(config=None, confirm=None, no_fail_fast=False)
        with self.assertRaises(ValueError) as raised:
            nextest.emit_pass(PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m"), runner)
        message = str(raised.exception)
        self.assertIn("emit_pass", message)
        self.assertIn("config", message)
        self.assertIn("kind=profile", message)
        self.assertIn("profile=release", message)

    def test_a_region_with_no_pass_naming_a_config_keeps_its_arm(self):
        region = testregion.resolve(
            region_inputs(
                Role.MERGE, profiles=(Profile.RELEASE,), release_delta_skips=True, reaches_gui=False,
            )
        )
        self.assertIsInstance(region, testregion.TestRegion)
        self.assertFalse(
            any(isinstance(spec, PassSpec) for spec in region.passes),
            "premise: the release-delta decision skipped the only pass",
        )
        self.assertIsNone(region.gui_feature, "premise: no gui-feature pass")
        self.assertIsNone(region.runner.config)


class TestWallsByProfile(unittest.TestCase):
    """Each profile's test wall is one entry of a record keyed by Profile, never a per-profile field."""

    def test_each_profile_pass_takes_its_profiles_wall(self):
        walls = testregion.PassWalls(
            profile=MappingProxyType({Profile.DEBUG: "61m", Profile.RELEASE: "91m"}),
            build=MappingProxyType({Profile.DEBUG: "41m", Profile.RELEASE: None}),
            gui_feature="31m",
        )
        region = testregion.resolve(region_inputs(Role.MERGE, walls=walls))
        self.assertIsInstance(region, testregion.TestRegion)
        specs = [spec for spec in region.passes if isinstance(spec, PassSpec)]
        self.assertEqual(
            {spec.profile for spec in specs}, set(Profile), "premise: the region runs a pass per profile"
        )
        for spec in specs:
            with self.subTest(profile=spec.profile.value):
                self.assertEqual(spec.wall, walls.profile[spec.profile])
        self.assertIsNotNone(region.gui_feature, "premise: merge runs the gui-feature pass")
        self.assertEqual(region.gui_feature.wall, "31m")

    def test_each_profile_pass_takes_its_profiles_build_wall(self):
        walls = testregion.PassWalls(
            profile=MappingProxyType({Profile.DEBUG: "61m", Profile.RELEASE: "91m"}),
            build=MappingProxyType({Profile.DEBUG: "41m", Profile.RELEASE: None}),
            gui_feature="31m",
        )
        region = testregion.resolve(region_inputs(Role.MERGE, walls=walls))
        self.assertIsInstance(region, testregion.TestRegion)
        build_walls = {spec.profile: spec.build_wall for spec in region.passes if isinstance(spec, PassSpec)}
        self.assertEqual(build_walls, {Profile.DEBUG: "41m", Profile.RELEASE: None})
        self.assertIsNotNone(region.gui_feature, "premise: merge runs the gui-feature pass")
        self.assertIsNone(region.gui_feature.build_wall)

    def test_the_planners_build_walls_are_the_policys(self):
        env = base_env(REIFY_VERIFY_TEST_BUILD_TIMEOUT="7m")
        for role in Role:
            role_policy = policy.ROLE_TABLE[role]
            walls, _ = build.Walls.resolve(role_policy, env)
            with self.subTest(role=role.value):
                self.assertEqual(walls.build, {Profile.DEBUG: "7m", Profile.RELEASE: None})

    def test_the_build_walls_key_every_profiles_test_wall(self):
        env = base_env()
        offline = policy.ROLE_TABLE[Role.OFFLINE]
        self.assertNotEqual(
            policy.test_wall(offline, Profile.DEBUG, env).value,
            policy.test_wall(policy.ROLE_TABLE[Role.MERGE], Profile.DEBUG, env).value,
            "premise: offline's role default differs from the knob default",
        )
        for role in Role:
            role_policy = policy.ROLE_TABLE[role]
            walls, _ = build.Walls.resolve(role_policy, env)
            with self.subTest(role=role.value):
                self.assertEqual(set(walls.test), set(Profile))
                for profile in Profile:
                    self.assertEqual(
                        walls.test[profile], policy.test_wall(role_policy, profile, env).value
                    )


class TestRolePolicyInvariants(unittest.TestCase):
    """A recording role runs --no-fail-fast, and may still run the gui-feature pass, which records nothing.
    A role checks harness dep-info only when its debug pass covers the whole workspace."""

    RECORDING_ROLE = policy.ROLE_TABLE[Role.OFFLINE]

    def test_a_recording_role_is_not_fail_fast(self):
        self.assertTrue(self.RECORDING_ROLE.records_confirm_manifest, "premise: offline records")
        self.assertFalse(self.RECORDING_ROLE.fail_fast, "premise: offline is not fail-fast")
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(self.RECORDING_ROLE, fail_fast=True)
        message = str(raised.exception)
        for part in ("RolePolicy", "--no-fail-fast", "records=True", "fail_fast=True"):
            self.assertIn(part, message)

    def test_the_dep_info_check_needs_a_whole_workspace_debug_pass(self):
        """Until the check's emitter owns the refusal, a role names no left-out file, so it refuses here."""
        task = policy.ROLE_TABLE[Role.TASK]
        self.assertFalse(task.force_scope_all, "premise: task does not force --scope all")
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(task, harness_dep_info_check=True)
        message = str(raised.exception)
        for part in ("RolePolicy", "covers_workspace=False", "names_left_out=False"):
            self.assertIn(part, message)

    def test_a_partial_dep_info_check_is_refused_only_when_it_names_no_left_out_file(self):
        """Task 12926: a check over a narrower debug pass is sound once it names the programs left out."""
        for covers_workspace, names_left_out in ((True, True), (True, False), (False, True)):
            with self.subTest(covers_workspace=covers_workspace, names_left_out=names_left_out):
                policy.refuse_partial_dep_info_check("Owner", covers_workspace, names_left_out)
        with self.assertRaises(ValueError) as raised:
            policy.refuse_partial_dep_info_check("Owner", False, False)
        message = str(raised.exception)
        for part in ("Owner", "covers_workspace=False", "names_left_out=False"):
            self.assertIn(part, message)

    def test_a_role_forcing_both_profiles_defaults_to_both(self):
        merge = policy.ROLE_TABLE[Role.MERGE]
        self.assertTrue(merge.force_profile_both, "premise: merge forces both profiles")
        with self.assertRaises(ValueError) as raised:
            dataclasses.replace(merge, default_profile=ProfileSelection.DEBUG)
        message = str(raised.exception)
        for part in ("RolePolicy", "force_profile_both=True", "default_profile=debug"):
            self.assertIn(part, message)

    def test_a_recording_role_may_run_the_gui_feature_pass(self):
        role_policy = dataclasses.replace(self.RECORDING_ROLE, gui_feature_test_pass=True)
        region = testregion.resolve(region_inputs(Role.OFFLINE, role_policy=role_policy))
        self.assertIsInstance(region, testregion.TestRegion)
        manifest = region.runner.confirm.paths(Profile.DEBUG).manifest
        rendered = [(step.phase, render.render_step(step)) for step in testregion.steps(region)]
        recording = [phase for phase, text in rendered if manifest in text]
        self.assertEqual(recording, [Phase.DEBUG_NEXTEST])
        gui = [text for phase, text in rendered if phase is Phase.GUI_FEATURE_NEXTEST]
        self.assertEqual(len(gui), 1, "premise: the region runs the gui-feature pass")
        self.assertNotIn(CONFIRM_RECORDER, gui[0])


class TestRunIgnoredIsAPassFact(unittest.TestCase):
    """`--run-ignored all` is a pass's own fact, not a consequence of the heavy partition: only a
    heavy-only pass may carry it, and the role names the profiles whose pass does."""

    def flags(self, **overrides):
        fields = dict(
            heavy=HeavyPartition.ONLY, heavy_filter="H", run_ignored=False, no_fail_fast=True,
            test_threads=None, retry_ids=(),
        )
        fields.update(overrides)
        return NextestFlags(**fields)

    def assert_unscoped_refused(self, build_record, owner):
        with self.assertRaises(ValueError) as raised:
            build_record()
        message = str(raised.exception)
        for part in (owner, "heavy-only", "heavy_only=False", "run_ignored=True"):
            self.assertIn(part, message)

    def test_a_heavy_only_pass_runs_ignored_tests_only_when_it_says_so(self):
        without = render.render_command(nextest_run(flags=self.flags()))
        self.assertIn(' -E "(H)" --no-fail-fast', without)
        self.assertNotIn("--run-ignored", without)
        with_ignored = render.render_command(nextest_run(flags=self.flags(run_ignored=True)))
        self.assertIn(' -E "(H)" --run-ignored all --no-fail-fast', with_ignored)

    def test_a_retry_subset_of_a_pass_running_ignored_tests_still_runs_them(self):
        text = render.render_command(
            nextest_run(flags=self.flags(run_ignored=True, retry_ids=("a::b", "c::d")))
        )
        self.assertIn(" --run-ignored all", text)
        self.assertIn(" -E '((H)) & (test(=a::b) | test(=c::d))'", text)

    def test_flags_outside_a_heavy_only_pass_refuse_ignored_tests(self):
        for heavy in (HeavyPartition.EXCLUDED, HeavyPartition.INCLUDED):
            with self.subTest(heavy=heavy.value):
                self.assert_unscoped_refused(
                    lambda: self.flags(heavy=heavy, run_ignored=True), "NextestFlags"
                )

    def test_a_role_outside_the_heavy_only_partition_runs_no_ignored_tests(self):
        background = policy.ROLE_TABLE[Role.BACKGROUND]
        self.assertIsNot(background.heavy, policy.HeavyFilter.ONLY, "premise: background is not heavy-only")
        self.assert_unscoped_refused(
            lambda: dataclasses.replace(background, runs_ignored_in=(Profile.RELEASE,)), "RolePolicy"
        )

    def test_the_offline_role_runs_ignored_tests_in_its_release_pass_only(self):
        for profiles in ((Profile.DEBUG, Profile.RELEASE), (Profile.RELEASE,)):
            with self.subTest(profiles=[profile.value for profile in profiles]):
                region = testregion.resolve(region_inputs(Role.OFFLINE, profiles=profiles))
                self.assertIsInstance(region, testregion.TestRegion)
                run_ignored = {spec.profile: spec.run_ignored for spec in region.passes}
                expected = {Profile.DEBUG: False, Profile.RELEASE: True}
                self.assertEqual(run_ignored, {profile: expected[profile] for profile in profiles})


class TestUnknownRoleText(unittest.TestCase):
    """policy names the unknown-role fact bare, and the CLI prefixes it once (end to end: test_verify_policy.py TestRolePolicyTable.test_a_query_takes_the_same_validation_path)."""

    def test_the_refusal_names_only_the_fact(self):
        with self.assertRaises(policy.UnknownRoleError) as caught:
            policy.parse_role("bogus")
        self.assertEqual(
            str(caught.exception),
            "unknown DF_VERIFY_ROLE 'bogus' (want task|merge|offline|background)",
        )


class TestInternalErrorLine(unittest.TestCase):
    """PRD D8: an internal Python error is one line naming its type and message (end to end:
    test_verify_plan_cases.py's TestStartup.test_internal_error_traceback_only_under_debug)."""

    def test_the_line_names_type_and_message(self):
        self.assertEqual(
            diagnostics.internal_error(ModuleNotFoundError("No module named 'x'")),
            "verify.sh: ERROR — internal: ModuleNotFoundError: No module named 'x'",
        )

    def test_a_multi_line_message_is_one_line(self):
        line = diagnostics.internal_error(ValueError("first\nsecond"))
        self.assertNotIn("\n", line)
        self.assertEqual(line, "verify.sh: ERROR — internal: ValueError: first second")

    def test_the_boundary_imports_only_leaves_before_its_try(self):
        """verify.py's top level imports knobs and diagnostics outside the boundary's try, so loading it must
        import no other package module: an import failure there would print a raw traceback."""
        probe = (
            "import runpy, sys\n"
            "runpy.run_path(sys.argv[1], run_name='probe')\n"
            "print(*sorted(m for m in sys.modules if m.split('.')[0].startswith('reify')), sep='\\n')\n"
        )
        run = subprocess.run(
            [sys.executable, "-I", "-B", "-c", probe, str(REPO_ROOT / "scripts/verify.py")],
            capture_output=True, text=True,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(
            run.stdout.split(), ["reify_verify", "reify_verify.diagnostics", "reify_verify.knobs"]
        )


class TestQuotedPathKnobs(unittest.TestCase):
    """A path knob holding the quote its step renders it inside refuses the region, naming knob and value."""

    def assert_knob_refused(self, outcome, knob, value):
        self.assertIsInstance(outcome, Refused)
        self.assertEqual(outcome.exit_code, 1)
        self.assertEqual(len(outcome.lines), 1, outcome.lines)
        self.assertTrue(outcome.lines[0].startswith("verify.sh: ERROR — "), outcome.lines)
        self.assertIn(f"{knob}={value} holds a double quote", outcome.lines[0])

    def test_the_attempt_sidecar(self):
        value = 'target/a"b.json'
        outcome = testregion.resolve(region_inputs(Role.MERGE, base_env(REIFY_VERIFY_ATTEMPT_SIDECAR=value)))
        self.assert_knob_refused(outcome, "REIFY_VERIFY_ATTEMPT_SIDECAR", value)

    def test_a_role_that_stamps_no_sidecar_reads_none(self):
        env = base_env(REIFY_VERIFY_ATTEMPT_SIDECAR='target/a"b.json')
        self.assertIsInstance(testregion.resolve(region_inputs(Role.TASK, env)), testregion.TestRegion)

    def test_each_confirm_path(self):
        names = (
            "REIFY_VERIFY_CONFIRM_JUNIT",
            "REIFY_VERIFY_CONFIRM_MANIFEST_DEBUG",
            "REIFY_VERIFY_CONFIRM_SIDECAR_DEBUG",
            "REIFY_VERIFY_CONFIRM_MANIFEST_RELEASE",
            "REIFY_VERIFY_CONFIRM_SIDECAR_RELEASE",
        )
        for knob in names:
            with self.subTest(knob=knob):
                value = f'target/{knob.lower()}"x'
                outcome = testregion.resolve(region_inputs(Role.OFFLINE, base_env(**{knob: value})))
                self.assert_knob_refused(outcome, knob, value)

    def test_only_the_paths_a_pass_records_to_are_read(self):
        env = base_env(REIFY_VERIFY_CONFIRM_MANIFEST_RELEASE='target/m"x')
        outcome = testregion.resolve(region_inputs(Role.OFFLINE, env, profiles=(Profile.DEBUG,)))
        self.assertIsInstance(outcome, testregion.TestRegion)


class TestRetrySubsetLines(unittest.TestCase):
    """retry.subset's lines of the package's own: the unquotable id and the non-integer ceiling."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.filter_file = Path(scratch.name) / "filter.txt"

    def subset(self, ids, max_subset="5000"):
        self.filter_file.write_text(ids, encoding="utf-8")
        planning = base_env(REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE=str(self.filter_file))
        return retry.subset(Profile.DEBUG, planning, max_subset, REPO_ROOT)

    def test_an_unquotable_id_runs_the_pass_in_full(self):
        ids, lines = self.subset("a::b\nit's::c\n")
        self.assertEqual(ids, ())
        self.assertEqual(len(lines), 1, lines)
        self.assertTrue(lines[0].startswith(f"{retry.REFUSED}unquotable id — it's::c "), lines)
        self.assertTrue(lines[0].endswith("(profile=debug, full verify)"), lines)

    def test_a_non_integer_ceiling_warns_and_applies_none(self):
        ids, lines = self.subset("a::b\nc::d\n", max_subset="abc")
        self.assertEqual(ids, ("a::b", "c::d"))
        self.assertEqual(lines, (retry.no_ceiling_warning("abc"),))
        self.assertIn("REIFY_VERIFY_RETRY_MAX_SUBSET=abc", lines[0])

    def test_an_integer_ceiling_prints_nothing(self):
        self.assertEqual(self.subset("a::b\n", max_subset=" 5"), (("a::b",), ()))


class TestGeneratedConfigCleanup(unittest.TestCase):
    """NextestConfig.discard removes a GENERATED file and no other: the caller's file and the placeholder stay."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.tmpdir = Path(scratch.name)

    def test_discard_removes_only_a_generated_file(self):
        for origin in ConfigOrigin:
            with self.subTest(origin=origin.value):
                path = self.tmpdir / f"config-{origin.value}.toml"
                path.write_text("x", encoding="utf-8")
                NextestConfig(str(path), origin).discard()
                self.assertEqual(path.exists(), origin is not ConfigOrigin.GENERATED)


class TestCompositionFailureAfterTheRegion(InClone):
    """A nextest config the test region generated is removed when composing the plan fails after it.

    The failure is a real one, in the shared clone: its git-env scrub lib
    fails, and a SELECTIVE role reads that lib only after the region holds its
    generated config. The planted function lists TMPDIR as it fails, so a case
    that fails before any config exists cannot pass for want of one.
    """

    FAULT_EXIT = 7

    def setUp(self):
        super().setUp()
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.tmpdir = Path(scratch.name) / "tmp"
        self.tmpdir.mkdir()
        self.listed_at_fault = Path(scratch.name) / "tmpdir-at-fault.txt"

    def plant_fault(self):
        """Make the clone's scrub-prefix function list TMPDIR into a file, then exit FAULT_EXIT."""
        scrub = build.GIT_ENV_SCRUB_PREFIX
        listing = f"ls -1 -- {shlex.quote(str(self.tmpdir))} > {shlex.quote(str(self.listed_at_fault))}"
        self.clone.append(scrub.lib, f"\n{scrub.function}() {{ {listing}; return {self.FAULT_EXIT}; }}\n")

    def test_a_failure_after_the_region_removes_its_generated_config(self):
        self.clone.stage("scripts/verify.sh")
        self.plant_fault()
        env = base_env(TMPDIR=str(self.tmpdir), DF_VERIFY_ROLE="task")
        invocation = cli.parse_invocation(["test", "--scope", "staged"], env)
        role_policy = policy.ROLE_TABLE[invocation.role]
        self.assertIsNone(invocation.plan_format, "premise: an execute-mode invocation")
        self.assertIs(
            role_policy.infra_tier,
            policy.InfraTier.SELECTIVE,
            "premise: only a SELECTIVE role reads the scrub prefix",
        )
        planning = environment.build(invocation.role, role_policy, env, self.clone.root).planning
        self.assertIsInstance(
            environment.nextest_probe(planning, self.clone.root),
            environment.NextestAvailable,
            "premise: cargo-nextest runs under the clone's planning env, or the region generates no config",
        )

        with self.assertRaises(BashCallError) as raised:
            build.plan_invocation(invocation, env, self.clone.root)

        self.assertEqual(raised.exception.call, build.GIT_ENV_SCRUB_PREFIX)
        self.assertEqual(raised.exception.result.returncode, self.FAULT_EXIT)
        self.assertTrue(self.listed_at_fault.is_file(), "premise: the planted function ran")
        listed = self.listed_at_fault.read_text(encoding="utf-8").splitlines()
        at_fault = [name for name in listed if name.startswith(GENERATED_CONFIG_PREFIX)]
        self.assertEqual(len(at_fault), 1, "premise: the region had generated its config when composing failed")
        self.assertEqual(sorted(self.tmpdir.glob(f"{GENERATED_CONFIG_PREFIX}*")), [])


GUI_PROJECT = NodeProject("-d", "gui", "gui", 15, ("npm ci",))
# Which command types each way of counting may hold, as the plan states it (plan.COUNTED_COMMANDS).
COUNTED_ROWS = {
    CountedBy.NEXTEST_JUNIT: (SlotFdClosed,),
    CountedBy.VITEST_REPORT: (NodeProject, VitestRecorded, NodeLaneStart),
    CountedBy.RUN_ALL_EVENTS: (Guarded,),
    CountedBy.INFRA_LEAF_GLOB: (InfraLeafLoop,),
    CountedBy.INFRA_SCRIPT: (Guarded,),
}


# The commands whose step may defer its failure, as the plan states it (plan.DEFERRING_COMMANDS).
DEFERRING_ROWS = (SlotFdClosed, NodeProject, VitestRecorded, NodeLaneJoin)
ROLES_BY_FAIL_FAST = (Role.OFFLINE, Role.MERGE)


def command_samples():
    """One sample of each command type a step holds, with a kind and a phase that admit it."""
    return (
        (StepKind.CARGO, Phase.DEBUG_NEXTEST, SlotFdClosed(nextest_run())),
        (StepKind.CARGO, Phase.CLIPPY, Cargo("clippy", Workspace(), (), "45m", "")),
        (StepKind.TOOL, Phase.GUI_NODE, GUI_PROJECT),
        (StepKind.TOOL, Phase.GUI_NODE, VitestRecorded(GUI_PROJECT, "e.jsonl", "r.json")),
        (StepKind.MAIN_SHELL, Phase.GUI_NODE_LAUNCH, NodeLaneStart((GUI_PROJECT,))),
        (StepKind.MAIN_SHELL, Phase.GUI_NODE_JOIN, NodeLaneJoin()),
        (StepKind.TOOL, Phase.INFRA_POOL, Guarded("-f", "a.sh", Script("a.sh"))),
        (
            StepKind.TOOL,
            Phase.INFRA_SELECTIVE,
            InfraLeafLoop("tests/infra/test_a*.sh", (), "10m", "env -u GIT_DIR", ()),
        ),
        (StepKind.TOOL, Phase.PREFLIGHT, Script("scripts/x.sh")),
        (StepKind.BUILTIN, Phase.BOOKKEEPING, Marker("x")),
        (StepKind.SENTINEL, Phase.TEST_SLOT_ACQUIRE, SemaphoreAcquire()),
    )


class TestCountedByInvariant(unittest.TestCase):
    """A step that says how its tests are counted holds a command that way of counting reads;
    a step that counts nothing holds any command its kind allows."""

    def test_every_way_of_counting_has_a_row(self):
        self.assertEqual(set(COUNTED_COMMANDS), set(CountedBy))
        self.assertEqual(set(COUNTED_ROWS), set(CountedBy))

    def test_a_counted_step_holds_exactly_the_commands_of_its_row(self):
        for counted_by, allowed in COUNTED_ROWS.items():
            held = [command for _, _, command in command_samples() if isinstance(command, allowed)]
            self.assertTrue(held, f"premise: a sample of {counted_by.value}'s row")
            for kind, phase, command in command_samples():
                with self.subTest(counted_by=counted_by.value, command=type(command).__name__):
                    if isinstance(command, allowed):
                        step = Step(kind, phase, command, None, None, counted_by=counted_by)
                        self.assertIs(step.counted_by, counted_by)
                        continue
                    with self.assertRaises(ValueError) as raised:
                        Step(kind, phase, command, None, None, counted_by=counted_by)
                    message = str(raised.exception)
                    for part in ("Step", counted_by.value, type(command).__name__):
                        self.assertIn(part, message)

    def test_a_build_is_never_counted_by_a_junit_report(self):
        build_step = (StepKind.CARGO, Phase.DEBUG_NEXTEST_BUILD, SlotFdClosed(nextest_build()), None, None)
        self.assertIsNone(Step(*build_step).counted_by, "premise: an uncounted build step stands")
        with self.assertRaises(ValueError) as raised:
            Step(*build_step, counted_by=CountedBy.NEXTEST_JUNIT)
        message = str(raised.exception)
        for part in ("Step", CountedBy.NEXTEST_JUNIT.value, "runs tests", "NextestBuild"):
            self.assertIn(part, message)

    def test_an_uncounted_step_holds_any_command_its_kind_allows(self):
        for kind, phase, command in command_samples():
            with self.subTest(command=type(command).__name__):
                self.assertIsNone(Step(kind, phase, command, None, None).counted_by)
                self.assertIsNone(Step(kind, phase, command, None, None, counted_by=None).counted_by)


class TestCountedSteps(unittest.TestCase):
    """The planner marks exactly the steps that run tests, each with the way its tests are counted.

    Read off the composed plan (build.build_steps, nextest.emit_pass, testregion.steps), by phase and
    command record, so the tests survive splitting, merging or renaming an emitter.
    """

    @classmethod
    def setUpClass(cls):
        cls.merge = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))
        if not (cls.merge.decision.run_rust and cls.merge.decision.run_gui and cls.merge.include_infra):
            raise AssertionError("premise: scope all with --include-infra runs the Rust, gui and infra checks")

    def inputs(self, action: Action, **overrides) -> build.PlanInputs:
        """The merge lint inputs, running `action`'s families instead."""
        families = build.Families.of(action)
        fields = dict(families=families, test_region=empty_region() if families.test else None)
        fields.update(overrides)
        return dataclasses.replace(self.merge, **fields)

    def lane(self, action: Action, vitest: "build.VitestArm | None") -> build.NodeLane:
        lane = build.NodeLane.compose(build.Families.of(action), self.merge.decision, vitest)
        if lane is None:
            raise AssertionError(f"premise: {action.value} composes a node lane")
        return lane

    def test_every_nextest_pass_counts_its_junit_report(self):
        fail_fast = recording_runner(confirm=None, no_fail_fast=False)
        passes = (
            ("profile", PassSpec(PassKind.PROFILE, Profile.RELEASE, Workspace(), "90m"), fail_fast),
            ("recorded", PassSpec(PassKind.PROFILE, Profile.DEBUG, Workspace(), "60m"), recording_runner()),
            (
                "guarded gui-feature",
                PassSpec(
                    PassKind.GUI_FEATURE, Profile.DEBUG, GUI_CRATE, "30m", features=("gui",),
                    guard=gatepaths.GUI_CRATE_GUARD,
                ),
                fail_fast,
            ),
        )
        for label, spec, runner in passes:
            with self.subTest(label):
                self.assertIs(nextest.emit_pass(spec, runner).counted_by, CountedBy.NEXTEST_JUNIT)

    def test_a_region_counts_its_passes_and_nothing_else(self):
        for role in Role:
            with self.subTest(role=role.value):
                region = testregion.resolve(region_inputs(role))
                self.assertIsInstance(region, testregion.TestRegion)
                steps = testregion.steps(region)
                self.assertTrue(any(step.phase.nextest for step in steps), "premise: the region runs a pass")
                for step in steps:
                    expected = CountedBy.NEXTEST_JUNIT if step.phase.nextest else None
                    self.assertIs(step.counted_by, expected, step)

    def steps(self, action: Action, **overrides) -> tuple[Step, ...]:
        """The plan's steps as build_steps composes them from the merge lint inputs running `action`'s families."""
        return build.build_steps(self.inputs(action, **overrides))

    def test_the_infra_pool_counts_its_run_all_step_only(self):
        steps = self.steps(Action.TEST)
        pool = [step for step in steps if step.phase is Phase.INFRA_POOL]
        self.assertEqual([step.counted_by for step in pool], [CountedBy.RUN_ALL_EVENTS])
        around = [step for step in steps if step.phase in (Phase.RELEASE_PREBUILD, Phase.BOOKKEEPING)]
        self.assertTrue(around, "premise: the pool's release prebuilds and bookkeeping precede it")
        self.assertEqual([step.counted_by for step in around], [None] * len(around))

    def test_each_selective_leaf_counts_its_glob(self):
        leaves = (SelectedLeaf("tests/infra/test_a*.sh"), SelectedLeaf("tests/infra/test_b*.sh"))
        steps = self.steps(
            Action.TEST,
            role_policy=policy.ROLE_TABLE[Role.TASK],
            selection=Selection(leaves),
            git_env_scrub_prefix="env -u GIT_DIR",
        )
        selective = [step for step in steps if step.phase is Phase.INFRA_SELECTIVE]
        self.assertEqual(
            [(step.command, step.counted_by) for step in selective],
            [(InfraLeafLoop(leaf.glob, leaf.env, leaf.wall, "env -u GIT_DIR", build.INFRA_LEAF_UNSET),
              CountedBy.INFRA_LEAF_GLOB) for leaf in leaves],
        )

    def test_the_test_infra_check_counts_and_the_lint_checks_do_not(self):
        static = [
            step for step in self.steps(Action.ALL)
            if step.phase is Phase.INFRA_STATIC and isinstance(step.command, Guarded)
        ]
        test_paths = {path for path, _ in build.TEST_INFRA_CHECKS}
        lint_paths = {path for path, _ in build.LINT_INFRA_CHECKS}
        test_checks = [step for step in static if step.command.path in test_paths]
        lint_checks = [step for step in static if step.command.path in lint_paths]
        self.assertEqual(
            [step.counted_by for step in test_checks], [CountedBy.INFRA_SCRIPT] * len(build.TEST_INFRA_CHECKS)
        )
        self.assertEqual([step.counted_by for step in lint_checks], [None] * len(build.LINT_INFRA_CHECKS))
        self.assertTrue(test_checks and lint_checks, "premise: both check lists run")

    def test_the_plain_lanes_gui_project_counts_exactly_when_it_runs_vitest(self):
        for vitest in (build.VitestArm(""), None):
            with self.subTest(vitest=vitest):
                lane = self.lane(Action.TEST, vitest)
                steps = self.steps(Action.TEST, node_lane=lane)
                counted = {step.command: step.counted_by for step in steps if step.phase is Phase.GUI_NODE}
                self.assertEqual(
                    counted,
                    {
                        lane.gui: CountedBy.VITEST_REPORT if vitest else None,
                        lane.sidecar: None,
                        lane.tree_sitter: None,
                    },
                )

    def test_the_lane_start_counts_exactly_when_the_lane_runs_vitest(self):
        for vitest in (build.VitestArm(""), None):
            with self.subTest(vitest=vitest):
                steps = self.steps(Action.ALL, node_lane=self.lane(Action.ALL, vitest))
                (start,) = [step for step in steps if step.phase is Phase.GUI_NODE_LAUNCH]
                self.assertIsInstance(start.command, NodeLaneStart)
                self.assertIs(start.counted_by, CountedBy.VITEST_REPORT if vitest else None)
                (join,) = [step for step in steps if step.phase is Phase.GUI_NODE_JOIN]
                self.assertIsNone(join.counted_by)

class TestMeshWorkerPrebuild(unittest.TestCase):
    """The worker the tests spawn is built, with its faults, before the test region's first pass,
    unless the caller already names one."""

    @classmethod
    def setUpClass(cls):
        cls.merge = lint_inputs(base_env(DF_VERIFY_ROLE="merge"))
        cls.region = testregion.resolve(region_inputs(Role.MERGE))
        if not isinstance(cls.region, testregion.TestRegion):
            raise AssertionError(f"premise: the merge region resolves: {cls.region}")

    def steps(self, action: Action, **overrides) -> tuple[Step, ...]:
        families = build.Families.of(action)
        fields = dict(families=families, test_region=self.region if families.test else None)
        fields.update(overrides)
        return build.build_steps(dataclasses.replace(self.merge, **fields))

    @staticmethod
    def prebuilds(steps) -> list[Step]:
        return [step for step in steps if step.phase is Phase.MESH_WORKER_PREBUILD]

    def test_a_plan_with_a_test_region_builds_the_mesh_worker_before_its_first_pass(self):
        steps = self.steps(Action.TEST, caller_names_mesh_worker=False)
        (prebuild,) = self.prebuilds(steps)
        self.assertIs(prebuild.kind, StepKind.CARGO)
        self.assertIsNone(prebuild.counted_by)
        manifest = "crates/reify-mesh-worker/Cargo.toml"
        self.assertEqual(
            prebuild.command,
            Guarded(
                "-f",
                manifest,
                Cargo(
                    "build", Packages(("reify-mesh-worker",)), ("--features", "fault-injection"),
                    self.merge.walls.prebuild, self.merge.cargo_prio, stderr_to_stdout=True,
                ),
            ),
        )
        self.assertEqual(prebuild.guard_file, manifest)
        first_pass = next(i for i, step in enumerate(steps) if step.phase.nextest)
        self.assertLess(steps.index(prebuild), first_pass)
        # Immediately before the region: its first step follows the prebuild.
        region_first = testregion.steps(self.region, after_debug_pass=())[0]
        self.assertEqual(steps[steps.index(prebuild) + 1], region_first)

    def test_a_caller_supplied_mesh_worker_skips_the_prebuild(self):
        steps = self.steps(Action.TEST, caller_names_mesh_worker=True)
        self.assertTrue(any(step.phase.nextest for step in steps), "premise: the plan runs a pass")
        self.assertEqual(self.prebuilds(steps), [])

    def test_a_plan_without_a_test_region_builds_no_mesh_worker(self):
        for action in (Action.LINT, Action.TYPECHECK):
            with self.subTest(action=action.value):
                self.assertEqual(self.prebuilds(self.steps(action, caller_names_mesh_worker=False)), [])

    def test_the_caller_names_the_worker_through_the_planning_env(self):
        self.assertEqual(build.MESH_WORKER_ENV, "REIFY_MESH_WORKER")
        for planning, named in (({}, False), ({"REIFY_MESH_WORKER": ""}, False),
                                ({"REIFY_MESH_WORKER": "/w"}, True)):
            with self.subTest(planning=planning):
                self.assertIs(build.caller_names_mesh_worker(planning), named)


if __name__ == "__main__":
    unittest.main(verbosity=2)
