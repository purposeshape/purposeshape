#!/usr/bin/env python3
"""
test_verify_plan_structure.py — the structural claims about verify's plan and
its execution that infra suites used to read out of scripts/verify.sh's source
text, asked of the plan verify prints and of the runs it makes instead (S18 η2,
task 9104; PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md §3 item 4,
D14).

Every query runs `python3 -I -B scripts/verify.py` as a subprocess in
scope_record_harness's shared clone of the tree under test, and a case that
executes a plan runs it on executor_harness's stub farm. TestStepEnvironment
also runs scripts/verify.sh there, the shim that is the production entrypoint. This
module never imports reify_verify. run_all.sh discovers `test_*.sh` only; the
gate runs this file through its thin wrapper
tests/infra/test_verify_plan_structure.sh.
"""

import functools
import json
import os
import re
import shutil
import signal
import string
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    HANG_GUARD_SECS,
    Side,
    apply_overlay,
    await_handshake,
    cargo_knob,
    discard_farm,
    executed_steps,
    json_plan,
    kill_pids,
    launch,
    nextest_builds,
    nextest_listings,
    nextest_test_runs,
    open_fifo,
    plan_steps,
    run_both,
    run_py,
    session_members,
    stubbed,
)
from proc_strays import kill_strays  # noqa: E402
from scope_record_harness import (  # noqa: E402
    CONCURRENT_READS,
    Clone,
    Outcome,
    base_env,
    discard_clone,
    the_clone,
)
from orchestrator_verify_env import ORCHESTRATOR_YAML, verify_env_exports  # noqa: E402
from verify_package_query import query_env, role_policy_records  # noqa: E402

LD_SCRUB = 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; '
STEP_KINDS = ("cargo", "tool", "builtin", "main_shell", "sentinel")
UNSCRUBBED_KINDS = ("cargo", "builtin", "sentinel")
CARGO_COMMANDS = frozenset({"Cargo", "NextestRun", "NextestBuild", "NextestList"})
PRINT_JSON = "--print-plan=json"
WIDE = ("--scope", "all", "--profile", "both")
CORPUS_ACTIONS = (("all", "--include-infra"), ("test",), ("lint",), ("typecheck",))
NO_PROBE_SLEEP = {"REIFY_NEXTEST_PROBE_RETRY_SLEEP": "0"}
SELECTING_ARTIFACTS = ("scripts/gui-vitest-run.sh", ".cargo/run-with-occt.sh")
AMBIENT_LOADER_PATH = "/nonexistent/verify-plan-structure/ambient-loader-path"
ORPHAN_AUDIT_VAR = "REIFY_REQUIRE_ORPHAN_AUDIT"
# {name: (the hostile ambient value, the value verify exports over it for every role)}
FORCED_EXPORTS = {"CARGO_INCREMENTAL": ("1", "0"), ORPHAN_AUDIT_VAR: ("0", "1")}
# Ambient names verify removes for every role, so no step's build goes through a compiler wrapper.
DROPPED_WRAPPERS = ("RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER")
HOSTILE_AMBIENT = {
    **{name: hostile for name, (hostile, _) in FORCED_EXPORTS.items()},
    **dict.fromkeys(DROPPED_WRAPPERS, "/nonexistent/verify-plan-structure/rustc-wrapper"),
}
STUB_ENV_NAMES = (
    "LD_LIBRARY_PATH", "DF_VERIFY_ROLE", "REIFY_NEXTEST_CLI_TEST_THREADS", *FORCED_EXPORTS, *DROPPED_WRAPPERS,
)
BOOT_ID = Path("/proc/sys/kernel/random/boot_id")
OTHER_BOOT = "00000000-0000-0000-0000-000000000000"
JOBSERVER_VAR = "CARGO_MAKEFLAGS"
_STUB_ENV_LINE = re.compile(r"(\S+) ([A-Za-z_][A-Za-z0-9_]*)(?:=(.*)| unset)")
SLOT_HELD = re.compile(
    r"lib_test_semaphore\.sh: acquired test slot \(slot [0-9]+/[0-9]+\) after <secs>s "
    r"\(LOCK=<scratch>/test-semaphore\.lock\)"
)
NEXTEST_RUN = "cargo nextest run "
CLI_TEST_THREADS = "--test-threads=4"
GUI_RUNNER = "scripts/gui-vitest-run.sh"
GUI_FULL_SUITE = f"../{GUI_RUNNER}"
GUI_SPECS = "REIFY_GUI_RETRY_SPECS"
GUI_SPECS_REJECTED = f"verify.sh: WARNING — {GUI_SPECS} contains characters outside "
TWO_SPECS = ("src/__tests__/a.test.ts", "src/__tests__/b.test.ts")
FLAKE_ARTIFACT = "node_modules/.reify-gui-rpc-flake.json"


def tearDownModule():
    discard_clone()
    discard_farm()


def plan_records(outcome: Outcome) -> list[dict]:
    """The JSON records a successful --print-plan=json printed."""
    if outcome.returncode != 0:
        raise AssertionError(f"premise: verify.py plans (exit {outcome.returncode})\n{outcome.stderr}")
    return [json.loads(line) for line in outcome.stdout.splitlines()]


def env_records(records: list[dict]) -> list[dict]:
    return [record for record in records if record["record"] == "env"]


def advertised(records: list[dict], name: str) -> str:
    """The value the plan's one export record of `name` advertises."""
    (value,) = [r["value"] for r in env_records(records) if r["kind"] == "export" and r["name"] == name]
    return value


def command_nodes(command):
    """Every typed record in a step's command tree, the command itself first."""
    match command:
        case dict():
            if "type" in command:
                yield command
            for value in command.values():
                yield from command_nodes(value)
        case list():
            for item in command:
                yield from command_nodes(item)


def programs_run(command) -> set[str]:
    """The stub label of each program a command runs by name: every Script's repo path, and
    each node project command's program (a repo path when it names a script, else its name)."""
    programs = set()
    for node in command_nodes(command):
        if node["type"] == "Script":
            programs.add(node["path"])
        elif node["type"] == "NodeProject":
            for text in node["commands"]:
                word = text.split()[0]
                programs.add(os.path.normpath(os.path.join(node["dir"], word)) if "/" in word else word)
    return programs


@functools.cache
def verify_role_policies() -> dict[str, dict]:
    """{role: policy} of every role `verify.py --print-role-policy` reports."""
    return {r["role"]: r["policy"] for r in role_policy_records(query_env()) if r["kind"] == "role"}


def verify_roles() -> tuple[str, ...]:
    """Every role verify reports, so a new role cannot escape a corpus."""
    return tuple(verify_role_policies())


@functools.cache
def wide_plan_corpus() -> dict[tuple[str, tuple[str, ...]], list[dict]]:
    """{(role, action argv): JSON plan} of every role x CORPUS_ACTIONS at --scope all --profile
    both, under HOSTILE_AMBIENT; read concurrently in the shared clone."""
    clone = the_clone()
    cases = [(role, action) for role in verify_roles() for action in CORPUS_ACTIONS]

    def plan(case):
        role, action = case
        env = base_env(DF_VERIFY_ROLE=role, **HOSTILE_AMBIENT, **NO_PROBE_SLEEP)
        return case, plan_records(clone.py([*action, *WIDE, PRINT_JSON], env))

    with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
        return dict(pool.map(plan, cases))


def corpus_steps():
    """(label, step) for every step of the wide plan corpus."""
    for (role, action), records in wide_plan_corpus().items():
        for step in plan_steps(records):
            yield f"role={role} {' '.join(action)} step {step['index']} ({step['phase']})", step


class TestStepKindDecidesTheScrub(unittest.TestCase):
    """A TOOL step runs on the ambient loader path, every other step on the plan's (PRD D9).

    Replaces test_verify_ld_library_path_scope.sh's census of verify.sh's plain-add() and
    PLAN+= sites: the kind is a field of every step, so the whole plan is enumerable."""

    @classmethod
    def setUpClass(cls):
        cls.steps = list(corpus_steps())

    def test_every_tool_step_renders_behind_the_scrub(self):
        offenders = [
            label for label, step in self.steps
            if step["kind"] == "tool" and not (step["scrub"] and step["render"].startswith(LD_SCRUB))
        ]
        self.assertEqual(offenders, [], "TOOL steps whose render does not start with the loader-path scrub")

    def test_no_cargo_builtin_or_sentinel_step_carries_the_scrub(self):
        offenders = [
            label for label, step in self.steps
            if step["kind"] in UNSCRUBBED_KINDS and (step["scrub"] or LD_SCRUB in step["render"])
        ]
        self.assertEqual(offenders, [], "steps that must keep the plan loader path but carry the scrub")

    def test_the_node_lane_carries_the_scrub_inside_its_braces(self):
        lanes = [(label, step) for label, step in self.steps if step["command"]["type"] == "NodeLaneStart"]
        self.assertTrue(lanes, "non-vacuity: the corpus starts a node lane")
        offenders = [label for label, step in lanes if not step["render"].startswith("{ " + LD_SCRUB)]
        self.assertEqual(offenders, [], "node lanes whose background braces do not open with the scrub")

    def test_a_steps_kind_matches_whether_its_command_reaches_cargo(self):
        offenders = [
            label for label, step in self.steps
            if (step["kind"] == "cargo")
            != bool(CARGO_COMMANDS & {node["type"] for node in command_nodes(step["command"])})
        ]
        self.assertEqual(offenders, [], "steps whose kind disagrees with whether their command runs cargo")

    def test_the_corpus_reaches_every_step_kind(self):
        self.assertEqual({step["kind"] for _, step in self.steps}, set(STEP_KINDS))


class TestPlanEnvironmentRecord(unittest.TestCase):
    """What the plan's environment section advertises, for every role (PRD D9)."""

    def test_every_role_plans_each_forced_export(self):
        self.assertTrue(verify_roles(), "non-vacuity: verify.py --print-role-policy reports roles")
        for (role, action), records in wide_plan_corpus().items():
            for name, (_, exported) in FORCED_EXPORTS.items():
                with self.subTest(role=role, action=" ".join(action), name=name):
                    named = [r for r in env_records(records) if r["name"] == name]
                    self.assertEqual([(r["kind"], r["value"]) for r in named], [("export", exported)])


class JobserverPlan:
    """A task-role `test --scope all` plan whose jobserver FIFO's owner stamp names `boot`."""

    def __init__(self, scratch: Path, boot: str):
        self.fifo = scratch / f"jobserver-{boot}"
        os.mkfifo(self.fifo)
        (scratch / f"jobserver-{boot}.owner").write_text(f"{os.getpid()} {boot}\n", encoding="utf-8")
        env = base_env(REIFY_JOBSERVER_TASK_FIFO=str(self.fifo), **NO_PROBE_SLEEP)
        self.outcome = the_clone().py(["test", "--scope", "all", PRINT_JSON], env)
        (self.record,) = [r for r in env_records(plan_records(self.outcome)) if r["name"] == JOBSERVER_VAR]


class TestJobserverOwnerProbe(unittest.TestCase):
    """verify adopts the jobserver FIFO unless its owner stamp is provably stale.

    The balancer writes `<pid> <boot_id>` to `<fifo>.owner`, reading the boot id from
    /proc/sys/kernel/random/boot_id (jobserver-balancer.py's BOOT_ID_PROC_PATH, pinned in
    tests/infra/test_setup_dev_jobserver_units.sh Block 23); verify compares the same file."""

    @classmethod
    def setUpClass(cls):
        try:
            host_boot = BOOT_ID.read_text(encoding="utf-8").rstrip("\n")
        except OSError as error:
            raise unittest.SkipTest(f"the host boot id is unreadable: {error}")
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-jobserver-")
        cls.addClassCleanup(scratch.cleanup)
        cls.live = JobserverPlan(Path(scratch.name), host_boot)
        cls.stale = JobserverPlan(Path(scratch.name), OTHER_BOOT)

    def test_a_stamp_from_this_boot_is_live(self):
        record = self.live.record
        self.assertEqual((record["kind"], record["value"]), ("export", f"--jobserver-auth=fifo:{self.live.fifo}"))

    def test_a_stamp_from_another_boot_is_stale(self):
        record = self.stale.record
        self.assertEqual((record["kind"], record["cause"]), ("unset", "stale"))
        warnings = [
            line for line in self.stale.outcome.stderr.splitlines()
            if line.startswith("verify.sh: WARNING") and str(self.stale.fifo) in line
        ]
        self.assertEqual(len(warnings), 1, self.stale.outcome.stderr)


class TestSelectiveInfraSteps(unittest.TestCase):
    """Each selected infra leaf runs as its own scrubbed TOOL step.

    Replaces test_verify_ld_library_path_scope.sh's source count of verify.sh's
    `for _vt in` emission site, which no --scope all plan reached."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        cls.leaves = clone.branch_leaves(SELECTING_ARTIFACTS)
        records = plan_records(clone.py(["test", "--scope", "branch", PRINT_JSON], base_env(**NO_PROBE_SLEEP)))
        cls.selective = [step for step in plan_steps(records) if step["phase"] == "infra_selective"]

    def test_one_selective_infra_step_per_selected_glob(self):
        self.assertGreaterEqual(len(self.leaves), 2, f"non-vacuity: two leaves are selected ({self.leaves})")
        self.assertEqual(
            [(step["command"]["type"], step["command"]["glob"]) for step in self.selective],
            [("InfraLeafLoop", glob) for glob in self.leaves],
        )
        for step in self.selective:
            with self.subTest(glob=step["command"]["glob"]):
                self.assertEqual((step["kind"], step["scrub"]), ("tool", True))
                self.assertTrue(step["render"].startswith(LD_SCRUB), step["render"])


def node_project(records: list[dict], directory: str) -> dict:
    """The plan's one node project in `directory`: the NodeProject command whose dir it is."""
    (project,) = [
        node
        for step in plan_steps(records)
        for node in command_nodes(step["command"])
        if node["type"] == "NodeProject" and node["dir"] == directory
    ]
    return project


def gui_project(records: list[dict]) -> dict:
    return node_project(records, "gui")


def gui_run(records: list[dict]) -> str:
    """The gui project's last command: its vitest run."""
    return gui_project(records)["commands"][-1]


def gui_test_plan(clone: Clone, **env: str) -> Outcome:
    """`test --scope all --print-plan=json` in `clone`, under base_env and `env`."""
    return clone.py(["test", "--scope", "all", PRINT_JSON], base_env(**NO_PROBE_SLEEP, **env))


def eligible_retry(scratch: Path) -> dict[str, str]:
    """A merge-role failed_only retry whose attempt sidecar pins the tree it retries (as
    test_verify_executor_contract.py's _eligible_retry sets one up)."""
    tree = "verify-plan-structure-retry-tree"
    sidecar, filter_file = scratch / "attempt.json", scratch / "retry-filter.txt"
    sidecar.write_text(json.dumps({"tree_oid": tree}) + "\n", encoding="utf-8")
    filter_file.write_text("reify_doc::tests::alpha\n", encoding="utf-8")
    return {
        "DF_VERIFY_ROLE": "merge",
        "REIFY_VERIFY_RETRY_SCOPE": "failed_only",
        "REIFY_VERIFY_ATTEMPT_SIDECAR": str(sidecar),
        "REIFY_VERIFY_RETRY_TREE_OID": tree,
        "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE": str(filter_file),
    }


class TestGuiVitestArm(unittest.TestCase):
    """The gui project runs vitest through scripts/gui-vitest-run.sh alone, inside its 15-minute
    wall; REIFY_GUI_RETRY_SPECS narrows that runner, or is rejected loudly (PRD D9). The sidecar
    project runs its own suite, which those gui-relative specs never narrow.

    The 15 minutes are kept on purpose: the measured basis is docs/notes/verify-pipeline-knobs.md,
    "GUI worker-RPC starvation marker & bounded retry"."""

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-gui-")
        cls.addClassCleanup(scratch.cleanup)
        specs = " ".join(TWO_SPECS)
        cases = {
            "full": {},
            "narrowed": {GUI_SPECS: specs},
            "rejected": {GUI_SPECS: f"-a.test.ts {TWO_SPECS[0]}"},
            "retry": {GUI_SPECS: specs, **eligible_retry(Path(scratch.name))},
        }
        with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
            outcomes = pool.map(lambda env: gui_test_plan(clone, **env), cases.values())
            cls.plans = {name: (outcome, plan_records(outcome)) for name, outcome in zip(cases, outcomes)}

    def records(self, name: str) -> list[dict]:
        return self.plans[name][1]

    def test_the_full_suite_arm_runs_the_runner(self):
        records = self.records("full")
        self.assertEqual(gui_run(records), GUI_FULL_SUITE)
        npm_tests = [text for text in gui_project(records)["commands"] if text.startswith("npm test")]
        self.assertEqual(npm_tests, [], "the gui project runs vitest around the runner")

    def test_the_sidecar_suite_runs_in_full_whatever_the_gui_specs(self):
        for name in self.plans:
            with self.subTest(name):
                self.assertEqual(node_project(self.records(name), "gui/sidecar")["commands"][-1], "npm test")

    def test_the_gui_block_keeps_its_fifteen_minute_wall(self):
        self.assertEqual(gui_project(self.records("full"))["minutes"], 15)

    def test_valid_specs_narrow_the_runner(self):
        self.assertEqual(gui_run(self.records("narrowed")), " ".join((GUI_FULL_SUITE, *TWO_SPECS)))

    def test_rejected_specs_fall_back_to_the_full_runner_loudly(self):
        outcome, records = self.plans["rejected"]
        self.assertEqual(gui_run(records), GUI_FULL_SUITE)
        warnings = [line for line in outcome.stderr.splitlines() if line.startswith(GUI_SPECS_REJECTED)]
        self.assertEqual(len(warnings), 1, outcome.stderr)

    def test_the_retry_marker_counts_the_validated_specs(self):
        records = self.records("retry")
        self.assertEqual(gui_run(records), " ".join((GUI_FULL_SUITE, *TWO_SPECS)), "premise: the retry narrows")
        (marker,) = [record for record in records if record["record"] == "retry_scope"]
        self.assertEqual(marker["gui"], len(TWO_SPECS))


NPM_FLAKE_ONCE = """#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$NPM_ARGV_LOG"
if [ -f "$NPM_FIRST_ARTIFACT" ]; then
    mv "$NPM_FIRST_ARTIFACT" "$NPM_ARTIFACT_DEST"
    exit 1
fi
exit 0
"""


def runner_npm_calls(runner: Path, scratch: Path, suites: list[str]) -> list[str]:
    """The argv of each npm call gui-vitest-run.sh makes when its first vitest run fails and the
    flake reporter's artifact names `suites`, in a fixture laid out like the repo."""
    fix = Path(tempfile.mkdtemp(dir=scratch))
    for directory in ("scripts", "gui/node_modules", "bin"):
        (fix / directory).mkdir(parents=True)
    shutil.copy2(runner, fix / GUI_RUNNER)
    npm = fix / "bin" / "npm"
    npm.write_text(NPM_FLAKE_ONCE, encoding="utf-8")
    npm.chmod(0o755)
    artifact = fix / "artifact.json"
    artifact.write_text(
        json.dumps({"kind": "worker_rpc_timeout", "suites": suites, "methods": ["fetch"]}), encoding="utf-8"
    )
    argv_log = fix / "npm-argv.log"
    env = base_env(
        PATH=os.pathsep.join((str(fix / "bin"), os.environ.get("PATH", os.defpath))),
        NPM_ARGV_LOG=str(argv_log),
        NPM_FIRST_ARTIFACT=str(artifact),
        NPM_ARTIFACT_DEST=str(fix / "gui" / FLAKE_ARTIFACT),
    )
    subprocess.run(
        ["bash", str(fix / GUI_RUNNER)],
        cwd=fix, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=HANG_GUARD_SECS,
    )
    return _read_lines(argv_log)


def runner_verdict(calls: list[str], token: str) -> bool | None:
    """True: the runner retried exactly `token`; False: it refused to retry; None: neither."""
    if calls == ["test", f"test -- {token}"]:
        return True
    return False if calls == ["test"] else None


def verify_verdict(outcome: Outcome, token: str) -> bool | None:
    """True: verify narrowed the gui runner to `token`; False: it ran the full suite; None: neither."""
    run = gui_run(plan_records(outcome))
    if run == f"{GUI_FULL_SUITE} {token}":
        return True
    return False if run == GUI_FULL_SUITE else None


class TestGuiSpecAllowlistAgreement(unittest.TestCase):
    """verify's REIFY_GUI_RETRY_SPECS check and the runner's artifact check accept the same spec
    tokens: a deliberate duplicate (one string of specs, one JSON array of them) that must not drift.

    The runner's path rules (no absolute path, no `..`) apply to file sources only and are
    outside this corpus by design."""

    TOKENS = (
        *(f"a{char}b.test.ts" for char in string.punctuation),
        *(f"a{char}b.test.ts" for char in "Az09"),
        "-a.test.ts",
    )

    @classmethod
    def setUpClass(cls):
        if shutil.which("node") is None:
            raise unittest.SkipTest("the runner parses its flake artifact with node, absent here")
        clone = the_clone()
        clone.reset()
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-allowlist-")
        cls.addClassCleanup(scratch.cleanup)
        cls.clone, cls.runner, cls.scratch = clone, clone.root / GUI_RUNNER, Path(scratch.name)
        with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
            plans = pool.map(lambda token: gui_test_plan(clone, **{GUI_SPECS: token}), cls.TOKENS)
            calls = pool.map(lambda token: runner_npm_calls(cls.runner, cls.scratch, [token]), cls.TOKENS)
            cls.verdicts = {
                token: (verify_verdict(plan, token), runner_verdict(call, token))
                for token, plan, call in zip(cls.TOKENS, plans, calls)
            }

    def test_verify_and_the_runner_accept_the_same_tokens(self):
        undecided = {token: verdicts for token, verdicts in self.verdicts.items() if None in verdicts}
        self.assertEqual(undecided, {}, "tokens a side neither narrowed to nor refused")
        disagreements = {token: verdicts for token, verdicts in self.verdicts.items() if len(set(verdicts)) != 1}
        self.assertEqual(disagreements, {}, "(verify, runner) verdicts that differ")
        accepted = {verify for verify, _ in self.verdicts.values()}
        self.assertEqual(accepted, {True, False}, "non-vacuity: the corpus holds accepted and rejected tokens")

    def test_verify_also_splits_a_space_separated_list(self):
        pair = " ".join(TWO_SPECS)
        self.assertEqual(verify_verdict(gui_test_plan(self.clone, **{GUI_SPECS: pair}), pair), True)
        calls = runner_npm_calls(self.runner, self.scratch, [pair])
        self.assertEqual(runner_verdict(calls, pair), False, "the runner's token is one spec: a space rejects it")


ADMISSION_GATE_FAMILIES = ("REIFY_PSI_GATE_", "REIFY_COMPILE_GATE_")


def raw_yaml_values(yaml_text: str, name: str) -> list[str]:
    """The raw text after `name:` on every indented `name:` line of a yaml text."""
    return re.findall(rf"^[ \t]+{re.escape(name)}:[ \t]*(.*)$", yaml_text, re.MULTILINE)


class TestAdmissionGateKnobParity(unittest.TestCase):
    """Every REIFY_PSI_GATE_* and REIFY_COMPILE_GATE_* value the orchestrator's verify_env pins equals
    verify's own default for that knob, so each gate behaves the same with or without the
    orchestrator's env; and every `@` value among them is double-quoted, so the yaml still loads."""

    @classmethod
    def setUpClass(cls):
        exports = verify_env_exports(ORCHESTRATOR_YAML)
        cls.families = {
            family: {name: value for name, value in exports.items() if name.startswith(family)}
            for family in ADMISSION_GATE_FAMILIES
        }
        cls.yaml_text = ORCHESTRATOR_YAML.read_text()
        outcome = the_clone().py(["--print-knobs"], query_env())
        if outcome.returncode != 0:
            raise AssertionError(f"premise: verify.py --print-knobs (exit {outcome.returncode})\n{outcome.stderr}")
        records = map(json.loads, outcome.stdout.splitlines())
        cls.knobs = {record["name"]: record for record in records}

    def test_each_admission_gate_family_is_in_verify_env(self):
        for family, rows in self.families.items():
            with self.subTest(family=family):
                self.assertTrue(rows, f"non-vacuity: {ORCHESTRATOR_YAML.name}'s verify_env pins a {family}* knob")

    def test_every_admission_gate_verify_env_row_matches_the_knob_default(self):
        for rows in self.families.values():
            for name, value in rows.items():
                with self.subTest(knob=name):
                    self.assertIn(name, self.knobs, "verify.py --print-knobs reports the knob")
                    self.assertEqual(self.knobs[name]["default"], value)

    def test_every_at_sign_value_is_double_quoted(self):
        """A bare `@` starts a YAML ScannerError that makes the whole orchestrator config unloadable,
        while verify_env_exports (like its awk copies) reads the bare form happily."""
        for rows in self.families.values():
            for name, value in rows.items():
                if not value.startswith("@"):
                    continue
                with self.subTest(knob=name):
                    raw = raw_yaml_values(self.yaml_text, name)
                    self.assertTrue(raw, f"premise: {ORCHESTRATOR_YAML.name} has a `{name}:` line")
                    for text in raw:
                        self.assertTrue(text.startswith('"@'), f"`{name}: {text}` is not double-quoted")


RELEASE_SKIP_PHASE = "release_skip_marker"
RELEASE_PASS_PHASES = frozenset({"release_nextest"})
MERGE_DELTA_SKIP = {"DF_VERIFY_ROLE": "merge", "REIFY_RELEASE_DELTA_SKIP": "1"}
DOCS_ONLY_CHANGE = "docs/verify-plan-structure-release-delta.md"
WORKSPACE_GLOBAL_CHANGE = "Cargo.lock"


class TestReleaseDeltaDerivation(unittest.TestCase):
    """The merge role skips the release pass only when the merge's own delta is release-clean, and
    which delta that is depends on whether the merge is committed or still in progress (PRD D9).

    Each case diverges a topic from a base that advances on its own: one side changes only a docs
    path (no crate is affected), the other Cargo.lock (workspace-global: every crate is)."""

    def setUp(self):
        self.clone = the_clone()
        self.clone.reset()
        self.addCleanup(self.clone.reset)

    def diverge(self, topic_change: str, base_change: str) -> tuple[str, str]:
        """Commit `topic_change` on a topic off HEAD, then advance HEAD by `base_change`: (advanced, topic)."""
        base = self.clone.git("rev-parse", "HEAD")
        self.clone.commit_change(topic_change)
        topic = self.clone.git("rev-parse", "HEAD")
        self.clone.git("reset", "-q", "--hard", base)
        self.clone.commit_change(base_change)
        return self.clone.git("rev-parse", "HEAD"), topic

    def merge_commit(self, topic_change: str, base_change: str):
        """Leave HEAD a `--no-ff` merge of a `topic_change` topic into a base advanced by `base_change`."""
        advanced, topic = self.diverge(topic_change, base_change)
        self.clone.git("merge", "-q", "--no-ff", "-m", f"verify-plan-structure: merge {topic_change}", topic)
        parents = self.clone.git("rev-list", "--parents", "-n1", "HEAD").split()[1:]
        self.assertEqual(parents, [advanced, topic], "premise: HEAD is a two-parent merge")

    def release_phases(self) -> set[str]:
        """The release-pass and release-skip phases of the merge role's `test --profile both` plan."""
        env = base_env(**MERGE_DELTA_SKIP, **NO_PROBE_SLEEP)
        records = plan_records(self.clone.py(["test", "--profile", "both", "--scope", "all", PRINT_JSON], env))
        return {step["phase"] for step in plan_steps(records)} & (RELEASE_PASS_PHASES | {RELEASE_SKIP_PHASE})

    def assert_the_release_pass_runs(self, why: str):
        phases = self.release_phases()
        self.assertNotIn(RELEASE_SKIP_PHASE, phases, why)
        self.assertTrue(phases & RELEASE_PASS_PHASES, f"a release pass runs ({sorted(phases)})")

    def test_a_merge_commit_is_judged_on_its_first_parent_delta(self):
        self.merge_commit(topic_change=DOCS_ONLY_CHANGE, base_change=WORKSPACE_GLOBAL_CHANGE)
        self.assertEqual(self.release_phases(), {RELEASE_SKIP_PHASE}, "the first-parent delta is docs only")

    def test_a_merge_commit_releases_what_its_topic_brings(self):
        self.merge_commit(topic_change=WORKSPACE_GLOBAL_CHANGE, base_change=DOCS_ONLY_CHANGE)
        self.assert_the_release_pass_runs("the first-parent delta carries the topic's Cargo.lock change")

    def test_a_merge_in_progress_is_judged_on_head_against_merge_head(self):
        _, topic = self.diverge(topic_change=DOCS_ONLY_CHANGE, base_change=WORKSPACE_GLOBAL_CHANGE)
        self.clone.git("merge", "-q", "--no-commit", "--no-ff", topic)
        self.assertTrue(self.clone.merge_head().is_file(), "premise: a merge is in progress")
        self.assert_the_release_pass_runs("HEAD..MERGE_HEAD carries the base's Cargo.lock change")


@dataclass(frozen=True)
class AdmissionGate:
    """A gate verb, its pressure-file and cpu threshold knobs, and the one line it prints when it
    bypasses a role or fails open on a kernel lacking its cpu pressure file (cpu-admit.sh's verdicts)."""

    action: str
    cpu_knob: str
    mem_knob: str
    threshold_knob: str
    bypass: str
    fail_open: str

    def expected(self, role: str, exempt: bool, cpu: Path) -> list[str]:
        return [self.bypass.format(role=role) if exempt else self.fail_open.format(cpu=cpu)]


ADMISSION_GATES = (
    AdmissionGate(
        "compile-gate", "REIFY_COMPILE_GATE_PROC_PATH", "REIFY_COMPILE_GATE_MEM_PROC_PATH",
        "REIFY_COMPILE_GATE_THRESHOLD",
        "verify.sh: compile-gate bypass (role={role})",
        "verify.sh: WARNING — compile-gate fail-open — kernel lacks {cpu}",
    ),
    AdmissionGate(
        "psi-gate", "REIFY_PSI_GATE_PROC_PATH", "REIFY_PSI_GATE_MEM_PROC_PATH",
        "REIFY_PSI_GATE_THRESHOLD",
        "verify.sh: PSI gate bypass (role={role}) — timestamp bumped",
        "verify.sh: WARNING — PSI gate disabled — kernel lacks {cpu}",
    ),
)


# dark-factory plans/load-throttle-harmonisation-prd.md §6.3 row 2, "not under one": a `0::` path
# under no df-*.slice, so @own-slice falls back to the host file with one WARNING.
NOT_UNDER_A_PROJECT_SLICE = "/user.slice/user-1000.slice/user@1000.service/app.slice/orchestrator-x.service"
OWN_SLICE_WARNING = "verify.sh: WARNING — @own-slice: "


class TestAdmissionGatesResolveTheOwnSlice(unittest.TestCase):
    """Each admission gate's cpu pressure default is the @own-slice sentinel, which the gate hands to
    cpu-admit.sh's resolver: outside a project slice it warns once and reads the host file, here
    missing under REIFY_OWN_SLICE_FS_ROOT, so the gate then fails open naming that file.

    A threshold above 100 means a gate that reads a real pressure file instead admits at once,
    silently, rather than holding on the host's load."""

    @classmethod
    def setUpClass(cls):
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-own-slice-")
        cls.addClassCleanup(scratch.cleanup)
        cls.root = Path(scratch.name) / "root"
        (cls.root / "proc" / "self").mkdir(parents=True)
        (cls.root / "proc" / "self" / "cgroup").write_text(f"0::{NOT_UNDER_A_PROJECT_SLICE}\n")
        clone = the_clone()

        def run(gate):
            env = base_env(
                DF_VERIFY_ROLE="task",
                REIFY_OWN_SLICE_FS_ROOT=str(cls.root),
                REIFY_PSI_GATE_DISPATCH_FILE=str(Path(scratch.name) / f"dispatch-{gate.action}"),
                **{
                    gate.mem_knob: str(Path(scratch.name) / "missing-memory-pressure"),
                    gate.threshold_knob: "101",
                },
            )
            env.pop(gate.cpu_knob, None)
            return gate, clone.py([gate.action], env)

        with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
            cls.runs = dict(pool.map(run, ADMISSION_GATES))

    def test_the_default_cpu_pressure_source_is_the_own_slice(self):
        host = self.root / "proc" / "pressure" / "cpu"
        for gate, outcome in self.runs.items():
            with self.subTest(gate=gate.action):
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                lines = outcome.stderr.splitlines()
                self.assertEqual(len(lines), 2, outcome.stderr)
                warning, fail_open = lines
                self.assertTrue(warning.startswith(OWN_SLICE_WARNING), warning)
                self.assertTrue(warning.endswith(str(host)), warning)
                self.assertEqual(fail_open, gate.fail_open.format(cpu=host))


class TestAdmissionGatesPerRole(unittest.TestCase):
    """Each admission gate reaches cpu-admit.sh for every role, which bypasses exactly the roles the
    role table marks admission_exempt (PRD D10)."""

    @classmethod
    def setUpClass(cls):
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-gates-")
        cls.addClassCleanup(scratch.cleanup)
        cls.cpu = Path(scratch.name) / "missing-cpu-pressure"
        clone = the_clone()
        cases = [(role, gate) for role in verify_roles() for gate in ADMISSION_GATES]

        def run(case):
            role, gate = case
            env = base_env(
                DF_VERIFY_ROLE=role,
                REIFY_PSI_GATE_DISPATCH_FILE=str(Path(scratch.name) / f"dispatch-{role}-{gate.action}"),
                **{gate.cpu_knob: str(cls.cpu), gate.mem_knob: str(Path(scratch.name) / "missing-memory-pressure")},
            )
            return case, clone.py([gate.action], env)

        with ThreadPoolExecutor(max_workers=CONCURRENT_READS) as pool:
            cls.runs = dict(pool.map(run, cases))

    def test_a_gate_bypasses_exactly_the_admission_exempt_roles(self):
        policies = verify_role_policies()
        self.assertTrue(any(p["admission_exempt"] for p in policies.values()), "non-vacuity: a role is exempt")
        self.assertFalse(all(p["admission_exempt"] for p in policies.values()), "non-vacuity: a role is not")
        for (role, gate), outcome in self.runs.items():
            with self.subTest(role=role, gate=gate.action):
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(
                    outcome.stderr.splitlines(), gate.expected(role, policies[role]["admission_exempt"], self.cpu)
                )


class TestExecutorTeardown(unittest.TestCase):
    """TERM ends a run 143 once the running step's own session is torn down (PRD D10 Signals, Teardown).

    test_verify_executor_contract.py's TestSignals holds the full signal matrix."""

    TEST_ALL = ("test", "--scope", "all")

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([stubbed("teardown", *cls.TEST_ALL)])

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="verify-plan-structure-teardown-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.addCleanup(kill_strays, str(self.scratch))

    def test_term_tears_down_the_running_steps_session(self):
        fifo = self.scratch / "step.fifo"
        reader = open_fifo(fifo)
        self.addCleanup(os.close, reader)
        scenario = stubbed(
            "TERM while a step blocks", *self.TEST_ALL,
            REIFY_REAPER_GRACE_SECS="1", **{cargo_knob("nextest", "FIFO"): str(fifo)},
        )
        launched = launch(scenario, self.scratch)
        self.addCleanup(launched.close)
        stub = await_handshake(reader, launched, "the nextest step's handshake")
        self.assertNotEqual(stub.sid, os.getsid(launched.proc.pid), "premise: the step runs in a session of its own")
        launched.proc.send_signal(signal.SIGTERM)
        returncode = launched.proc.wait(timeout=HANG_GUARD_SECS)
        survivors = session_members(stub.sid)
        kill_pids(survivors)
        outcome = launched.finish()
        self.assertEqual(returncode, 143, outcome.stderr)
        self.assertEqual(survivors, [], f"the step's session {stub.sid} outlived verify")


@dataclass(frozen=True)
class StubEnvRecord:
    """One STUB_ENV_FILE line: the stub's label, a variable's name and its value (None: unset)."""

    label: str
    name: str
    value: str | None


@dataclass(frozen=True)
class StepRun:
    """What one side's stub-farm run printed and left on disk, read before its scratch dir is deleted."""

    outcome: Outcome
    root: Path
    stub_env: tuple[StubEnvRecord, ...]
    stub_log: tuple[str, ...]


def _stub_env_record(line: str) -> StubEnvRecord:
    match = _STUB_ENV_LINE.fullmatch(line)
    if match is None:
        raise AssertionError(f"not a stub env record: {line!r}")
    return StubEnvRecord(*match.groups())


def _read_lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8").splitlines() if path.exists() else []


def nextest_runs(run: StepRun) -> list[list[str]]:
    """The argv of every `cargo nextest run` the cargo stub received, as logged."""
    return [line.split()[1:] for line in run.stub_log if line.startswith(NEXTEST_RUN)]


def config_file(argv: list[str]) -> str:
    return argv[argv.index("--config-file") + 1]


def step_run(side: Side) -> StepRun:
    return StepRun(
        outcome=side.outcome,
        root=side.root,
        stub_env=tuple(map(_stub_env_record, _read_lines(side.stub_env))),
        stub_log=tuple(_read_lines(side.root / "stub.log")),
    )


def stub_values(run: StepRun, name: str, labels) -> list[str | None]:
    """The values of `name` the stubs labelled `labels` recorded in `run`."""
    return [r.value for r in run.stub_env if r.name == name and r.label in labels]


class TestStepEnvironment(unittest.TestCase):
    """The environment each executed step sees, from one stub-farm run of a full test plan through
    each side: the scripts/verify.sh shim, the production entrypoint, and scripts/verify.py
    run direct (PRD D9, D10). Every claim holds of each side.
    The run's ambient carries a sentinel loader path and HOSTILE_AMBIENT, and no DF_VERIFY_ROLE;
    every stub records STUB_ENV_NAMES as it saw them. What the plan advertises is read from
    verify.py's JSON plan."""

    SCENARIO = stubbed(
        "the step environment", "test", *WIDE, "--test-threads=4",
        LD_LIBRARY_PATH=AMBIENT_LOADER_PATH,
        **HOSTILE_AMBIENT,
        REIFY_OCCT_NPROC="8",
        REIFY_NEXTEST_TEST_THREADS_HARD_CAP="8",
        STUB_ENV_NAMES=" ".join(STUB_ENV_NAMES),
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.SCENARIO])
        cls.plan = json_plan(cls.SCENARIO)
        cls.runs = {}
        run_both(cls.SCENARIO, keep=lambda pair: cls.runs.update(shim=step_run(pair.shim), py=step_run(pair.py)))

    def programs_of(self, kinds) -> set[str]:
        """The stub labels of the programs the plan's executed steps of `kinds` run."""
        return {
            program
            for step in executed_steps(self.plan) if step["kind"] in kinds
            for program in programs_run(step["command"])
        }

    def tool_step_programs(self) -> set[str]:
        """The stub labels of the programs only the plan's TOOL steps run. A stub records its label,
        not its step, so a program a step of another kind runs too (the gui sidecar placeholder:
        STATIC_GATES runs it, and so does the cargo gui-feature pass) cannot be attributed to
        its TOOL step."""
        return self.programs_of({"tool"}) - self.programs_of(set(STEP_KINDS) - {"tool"})

    def test_the_run_passes(self):
        for side, run in self.runs.items():
            with self.subTest(side=side):
                self.assertEqual(run.outcome.returncode, 0, run.outcome.stderr)

    def test_cargo_steps_run_on_the_advertised_plan_loader_path(self):
        plan_path = advertised(self.plan, "LD_LIBRARY_PATH")
        self.assertNotEqual(
            plan_path, AMBIENT_LOADER_PATH,
            "premise: the plan loader path differs from the ambient one (lib_native_ld_path.sh's "
            "cargo-target class finds a loader dir on this host)",
        )
        for side, run in self.runs.items():
            with self.subTest(side=side):
                seen = stub_values(run, "LD_LIBRARY_PATH", {"cargo"})
                self.assertTrue(seen, "non-vacuity: a cargo step ran")
                self.assertEqual(set(seen), {plan_path})

    def test_tool_steps_run_on_the_ambient_loader_path(self):
        programs = self.tool_step_programs()
        for side, run in self.runs.items():
            with self.subTest(side=side):
                seen = stub_values(run, "LD_LIBRARY_PATH", programs)
                self.assertTrue(seen, f"non-vacuity: a TOOL step's program recorded its env ({sorted(programs)})")
                self.assertEqual(set(seen), {AMBIENT_LOADER_PATH})

    def assert_cargo_steps_see_the_forced_export(self, name: str):
        hostile, exported = FORCED_EXPORTS[name]
        for side, run in self.runs.items():
            with self.subTest(side=side):
                seen = stub_values(run, name, {"cargo"})
                self.assertTrue(seen, "non-vacuity: a cargo step ran")
                self.assertEqual(set(seen), {exported}, f"the ambient {name}={hostile} does not reach a cargo step")

    def test_steps_run_with_incremental_compilation_off(self):
        self.assert_cargo_steps_see_the_forced_export("CARGO_INCREMENTAL")

    def test_cargo_steps_run_with_the_orphan_audit_required(self):
        self.assert_cargo_steps_see_the_forced_export(ORPHAN_AUDIT_VAR)

    def test_cargo_steps_run_without_a_compiler_wrapper(self):
        for side, run in self.runs.items():
            for name in DROPPED_WRAPPERS:
                with self.subTest(side=side, name=name):
                    seen = stub_values(run, name, {"cargo"})
                    self.assertTrue(seen, "non-vacuity: a cargo step ran")
                    self.assertEqual(set(seen), {None}, f"the ambient {name} does not reach a cargo step")

    def test_the_test_region_holds_its_slot_through_the_semaphore_lib(self):
        for side, run in self.runs.items():
            with self.subTest(side=side):
                held = [line for line in run.outcome.stderr.splitlines() if SLOT_HELD.fullmatch(line)]
                self.assertEqual(len(held), 1, run.outcome.stderr)

    def test_every_nextest_pass_names_one_generated_config(self):
        for side, run in self.runs.items():
            with self.subTest(side=side):
                passes = nextest_runs(run)
                self.assertGreaterEqual(len(passes), 2, f"non-vacuity: the debug, release, gui passes ran ({passes})")
                configs = {config_file(argv) for argv in passes}
                self.assertEqual(len(configs), 1, configs)
                (config,) = configs
                self.assertEqual(Path(config).parent, run.root / "tmp", "generated under the run's TMPDIR")
                self.assertNotIn("print-plan-placeholder", config)

    def test_every_nextest_pass_carries_the_cli_test_threads(self):
        """A pass's run carries it; its build and its listing (task 12926) run no test and carry none."""
        for side, run in self.runs.items():
            with self.subTest(side=side):
                passes = [line.split()[1:] for line in nextest_test_runs(run.stub_log)]
                builds = [line.split()[1:] for line in nextest_builds(run.stub_log)]
                listings = [line.split()[1:] for line in nextest_listings(run.stub_log)]
                self.assertTrue(passes, "non-vacuity: a nextest pass ran")
                self.assertEqual(len(builds), len(passes), "non-vacuity: each pass's build ran")
                self.assertEqual(len(listings), len(passes), "non-vacuity: each pass's listing ran")
                for argv in passes:
                    self.assertIn(CLI_TEST_THREADS, argv)
                for argv in (*builds, *listings):
                    self.assertNotIn(CLI_TEST_THREADS, argv)

    def test_the_vitest_runner_inherits_the_defaulted_role(self):
        self.assertNotIn("DF_VERIFY_ROLE", self.SCENARIO.env, "premise: the caller exports no role")
        for side, run in self.runs.items():
            with self.subTest(side=side):
                seen = stub_values(run, "DF_VERIFY_ROLE", {GUI_RUNNER})
                self.assertTrue(seen, f"non-vacuity: {GUI_RUNNER} ran")
                self.assertEqual(set(seen), {"task"}, "gui/vitest.config.ts's isVerifyLane cap reads the role")

    def test_no_step_inherits_the_cli_test_threads_knob(self):
        knob = "REIFY_NEXTEST_CLI_TEST_THREADS"
        for side, run in self.runs.items():
            with self.subTest(side=side):
                self.assertTrue(stub_values(run, knob, {"cargo"}), "non-vacuity: a cargo step ran")
                inherited = [r for r in run.stub_env if r.name == knob and r.value is not None]
                self.assertEqual(inherited, [], "the CLI --test-threads reaches the config generator alone")


class TestNextestConfigRefusal(unittest.TestCase):
    """A --test-threads the generator refuses ends the run with the generator's status, before any pass."""

    SCENARIO = stubbed(
        "a refused nextest config", "test", "--scope", "all", "--test-threads=64",
        REIFY_OCCT_NPROC="8",
        REIFY_NEXTEST_TEST_THREADS_HARD_CAP="8",
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.SCENARIO])
        seen = []
        cls.side = run_py(cls.SCENARIO, keep=lambda side: seen.append(step_run(side)))
        (cls.seen,) = seen

    def test_a_refused_config_ends_the_run_with_the_generators_status(self):
        outcome = self.side.outcome
        self.assertEqual(outcome.returncode, 64, outcome.stderr)
        lines = outcome.stderr.splitlines()
        self.assertTrue(any(line.startswith("gen-nextest-config.sh: ERROR") for line in lines), outcome.stderr)
        self.assertTrue(
            any("refused to generate the nextest config (exit 64)" in line for line in lines), outcome.stderr
        )
        self.assertNotIn(NEXTEST_RUN, outcome.stderr)
        self.assertEqual(nextest_runs(self.seen), [])


if __name__ == "__main__":
    unittest.main()
