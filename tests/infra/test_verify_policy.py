#!/usr/bin/env python3
"""
test_verify_policy.py — the Python verify package's CLI, direct and through
the scripts/verify.sh shim (S18 α, task 9095; PRD
docs/prds/v0_6/verify-structured-plan-and-role-table.md D3, D4, D8, D11, D14).

Every check drives a public seam as a subprocess: scripts/verify.sh executed
as dark-factory and the hooks execute it, `python3 -I -B scripts/verify.py`
and, for registration, `scripts/verify-pipeline-guard.sh`. This module never
imports reify_verify; its expectations are the shim's observable behaviour,
the gate's behaviour while it was bash, or the PRD's tables.

Every child env is hermetic_env() with every REIFY_* and DF_* key also removed,
so a knob the gate's own verify_env sets cannot change a plan under test. Each
argv that names an action carries --print-plan ahead of the token that
provokes its error: a case that unexpectedly validates prints a plan rather
than running a real gate.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_policy.sh.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass, field
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from scope_record_harness import base_env  # noqa: E402
from tree_under_test import scratch_git, shared_clone  # noqa: E402
from verify_scenarios import PLAN_HEADER, path_farm  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
VERIFY_PY = REPO_ROOT / "scripts" / "verify.py"
KNOBS_DOC = REPO_ROOT / "docs" / "notes" / "verify-pipeline-knobs.md"
HANG_GUARD_SECS = 300
ERROR_PREFIX = "verify.sh: ERROR — "
WALL_RE = re.compile(r"timeout --kill-after=60 (\S+) ")
BASH = shutil.which("bash") or "/bin/bash"


@dataclass(frozen=True)
class Outcome:
    returncode: int
    stdout: str
    stderr: str
    raw_stderr: bytes


def _run(cmd, env, cwd):
    proc = subprocess.run(
        cmd,
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=HANG_GUARD_SECS,
    )
    return Outcome(
        proc.returncode,
        proc.stdout.decode("utf-8"),
        proc.stderr.decode("utf-8"),
        proc.stderr,
    )


def run_shim(argv, env, tree=REPO_ROOT):
    """`tree`'s scripts/verify.sh, executed from the tree's root."""
    return _run(["./scripts/verify.sh", *argv], env, tree)


def run_py(argv, env, cwd=REPO_ROOT):
    return _run([sys.executable, "-I", "-B", str(VERIFY_PY), *argv], env, cwd)


def python_help(env=None):
    outcome = run_py(["--help"], env if env is not None else base_env())
    assert outcome.returncode == 0, outcome.stderr
    return outcome.stdout


def json_lines(outcome):
    assert outcome.returncode == 0, outcome.stderr
    return [json.loads(line) for line in outcome.stdout.splitlines()]


def knob_report(env):
    """(records by name, stderr) of `verify.py --print-knobs` under `env`."""
    outcome = run_py(["--print-knobs"], env)
    return {record["name"]: record for record in json_lines(outcome)}, outcome.stderr


@dataclass(frozen=True)
class PlanScenario:
    argv: tuple
    env: tuple = ()


def shim_plan(scenario, env):
    outcome = run_shim(scenario.argv, {**env, **dict(scenario.env)})
    assert outcome.returncode == 0, outcome.stderr
    return outcome


MERGE_TEST = PlanScenario(
    ("test", "--profile", "both", "--print-plan"), (("DF_VERIFY_ROLE", "merge"),)
)
MERGE_ALL = PlanScenario(
    ("all", "--profile", "both", "--print-plan"), (("DF_VERIFY_ROLE", "merge"),)
)
TASK_TYPECHECK = PlanScenario(("typecheck", "--print-plan"))


@dataclass(frozen=True)
class WallSite:
    """The one plan line a duration knob's wall is rendered on."""

    knob: str
    scenario: PlanScenario
    includes: tuple
    excludes: tuple = ()

    def wall(self, plan_stdout):
        lines = [
            line
            for line in plan_stdout.splitlines()
            if all(s in line for s in self.includes)
            and not any(s in line for s in self.excludes)
        ]
        assert len(lines) == 1, f"{self.knob}: {len(lines)} lines match {self.includes}"
        match = WALL_RE.search(lines[0])
        assert match, f"{self.knob}: no timeout wall on {lines[0]!r}"
        return match.group(1)


# A Rust test pass is naming, build, listing and run (task 12926), each reading or writing its pass's files
# under target/reify-verify/<pass>/: a site names its line by its program and the pass directory it reads.
PASS_DIR = "target/reify-verify/{}/"
BUILD_SCRIPT = "scripts/build-test-programs.py"


def _build_of(pass_name):
    return f"{BUILD_SCRIPT} --programs {PASS_DIR.format(pass_name)}"


def _run_of(pass_name):
    return f"cargo nextest run --binaries-metadata {PASS_DIR.format(pass_name)}"


def _listing_of(pass_name):
    return f"cargo nextest list --binaries-metadata {PASS_DIR.format(pass_name)}"


DURATION_SITES = (
    WallSite("REIFY_VERIFY_TEST_TIMEOUT", MERGE_TEST, (_run_of("debug"),)),
    WallSite("REIFY_VERIFY_TEST_TIMEOUT_RELEASE", MERGE_TEST, (_run_of("release"),)),
    WallSite("REIFY_VERIFY_TEST_BUILD_TIMEOUT", MERGE_TEST, (_build_of("debug"),)),
    WallSite("REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE", MERGE_TEST, (_build_of("release"),)),
    # The list knob walls every listing; its site is the debug pass's, TestDebugBuildPlanLines checks the rest.
    WallSite("REIFY_VERIFY_TEST_LIST_TIMEOUT", MERGE_TEST, (_listing_of("debug"),)),
    WallSite(
        "REIFY_VERIFY_PREBUILD_TIMEOUT", MERGE_ALL, ("cargo build --release -p reify-audit",)
    ),
    WallSite("REIFY_VERIFY_CLIPPY_TIMEOUT", MERGE_ALL, ("cargo clippy --workspace",)),
    WallSite("REIFY_VERIFY_GUI_FEATURE_TEST_TIMEOUT", MERGE_ALL, (_run_of("debug+gui"),)),
    WallSite("REIFY_VERIFY_GUI_FEATURE_TEST_BUILD_TIMEOUT", MERGE_ALL, (_build_of("debug+gui"),)),
    WallSite("REIFY_VERIFY_CHECK_TIMEOUT", TASK_TYPECHECK, ("cargo check --workspace --tests",)),
)
CHECK_SITE = DURATION_SITES[-1]


@dataclass(frozen=True)
class ArgvCase:
    argv: tuple
    env: dict = field(default_factory=dict)

    def label(self):
        prefix = " ".join(f"{k}={v}" for k, v in self.env.items())
        return f"{prefix} {list(self.argv)!r}".strip()


ARGV_ERROR_CORPUS = (
    ArgvCase(()),
    ArgvCase(("bogus",)),
    ArgvCase(("--bogus",)),
    ArgvCase(("test", "--print-plan", "lint")),
    ArgvCase(("--profile=x",)),
    ArgvCase(("--print-plan", "--scope=bad", "test")),
    ArgvCase(("test", "--print-plan", "--profile=weird")),
    ArgvCase(("test", "--print-plan", "--profile", "weird")),
    ArgvCase(("test", "--print-plan", "--profile=")),
    ArgvCase(("--print-plan", "--profile", "--scope", "all")),
    ArgvCase(("test", "--print-plan", "--scope=nope")),
    ArgvCase(("test", "--print-plan", "--scope", "nope")),
    ArgvCase(("test", "--print-plan", "--profile=x", "--scope=y")),
    *(
        ArgvCase(("test", "--print-plan", f"--test-threads={value}"))
        for value in ("0", "007", "-1", "1.5", "")
    ),
    ArgvCase(("test", "--print-plan", "--test-threads", "abc")),
    *(
        ArgvCase((action, "--print-plan", "--confirm-failed"))
        for action in ("lint", "typecheck", "psi-gate", "compile-gate")
    ),
    ArgvCase(
        ("test", "--print-plan", "--confirm-failed"),
        {"REIFY_VERIFY_RETRY_SCOPE": "failed_only"},
    ),
    ArgvCase(
        ("all", "--print-plan", "--confirm-failed"),
        {"REIFY_VERIFY_RETRY_SCOPE": "x"},
    ),
    ArgvCase(("--bogus", "--help")),
    ArgvCase(("test", "--print-plan"), {"DF_VERIFY_ROLE": "bogus"}),
    ArgvCase(("test", "--print-plan"), {"DF_VERIFY_ROLE": "Merge"}),
)


class TestEntryPoint(unittest.TestCase):
    """verify.py finds its package from its own directory, whatever the cwd."""

    def test_help_from_a_foreign_cwd_under_isolated_mode(self):
        with tempfile.TemporaryDirectory() as cwd:
            outcome = run_py(["--help"], base_env(), cwd=cwd)
        self.assertEqual(outcome.returncode, 0, outcome.stderr)


class TestArgvErrorParity(unittest.TestCase):
    """Every argv error the shim reports, python reports identically."""

    @classmethod
    def setUpClass(cls):
        cls.help_text = python_help()

    def assert_parity(self, case):
        env = base_env(**case.env)
        shim = run_shim(case.argv, env)
        py = run_py(case.argv, env)
        shim_lines = shim.stderr.splitlines()
        self.assertEqual(shim.returncode, 64, f"the shim rejects {case.label()}")
        self.assertEqual(py.returncode, shim.returncode, case.label())
        self.assertEqual(py.stdout, "", case.label())
        first = py.stderr.split("\n", 1)[0]
        self.assertEqual(first, shim_lines[0], case.label())
        if len(shim_lines) > 1:
            self.assertEqual(py.stderr, first + "\n" + self.help_text, case.label())
        else:
            self.assertEqual(py.stderr, first + "\n", case.label())

    def test_corpus(self):
        for case in ARGV_ERROR_CORPUS:
            with self.subTest(case=case.label()):
                self.assert_parity(case)

    def test_error_line_bytes_under_the_c_locale(self):
        env = base_env(LC_ALL="C")
        shim = run_shim(["--bogus"], env)
        py = run_py(["--bogus"], env)
        self.assertEqual(py.returncode, shim.returncode)
        self.assertEqual(
            py.raw_stderr.split(b"\n", 1)[0], shim.raw_stderr.split(b"\n", 1)[0]
        )
        self.assertIn("—".encode("utf-8"), py.raw_stderr.split(b"\n", 1)[0])


class TestMissingOptionValue(unittest.TestCase):
    """A missing option value is a usage error, exit 64, through the shim as direct (PRD §2.4 defect 5)."""

    CASES = (
        (("test", "--print-plan", "--profile"), "--profile"),
        (("test", "--print-plan", "--scope"), "--scope"),
        (("test", "--print-plan", "--test-threads"), "--test-threads"),
        (("test", "--print-plan", "--profile", ""), "--profile"),
    )

    def test_missing_value(self):
        env = base_env()
        for argv, flag in self.CASES:
            with self.subTest(argv=argv):
                for side, outcome in (("shim", run_shim(argv, env)), ("direct", run_py(argv, env))):
                    self.assertEqual(outcome.returncode, 64, side)
                    self.assertEqual(outcome.stdout, "", side)
                    self.assertEqual(outcome.stderr, f"{ERROR_PREFIX}{flag} requires a value\n", side)


class TestUsage(unittest.TestCase):
    """The usage text is complete, keeps its headers and ends at the last option."""

    FLAGS = (
        "--profile",
        "--scope",
        "--narrow",
        "--include-infra",
        "--print-plan",
        "--print-plan=json",
        "--test-threads",
        "--confirm-failed",
        "-h|--help",
    )

    @classmethod
    def setUpClass(cls):
        cls.help_text = python_help()

    def test_help_forms_print_the_same_text_through_the_shim(self):
        env = base_env()
        for argv in (["--help"], ["-h"], ["--help", "--bogus"], ["test", "--help"]):
            with self.subTest(argv=argv):
                for side, outcome in (("shim", run_shim(argv, env)), ("direct", run_py(argv, env))):
                    self.assertEqual(outcome.returncode, 0, f"{side}: {outcome.stderr}")
                    self.assertEqual(outcome.stdout, self.help_text, side)

    def test_header_lines_dark_factory_recognises(self):
        lines = self.help_text.splitlines()
        self.assertTrue(any(re.fullmatch(r"\s*Usage:\s*", line) for line in lines))
        self.assertTrue(any(re.fullmatch(r"\s*Options:\s*", line) for line in lines))

    def test_every_option_is_listed(self):
        for flag in self.FLAGS:
            with self.subTest(flag=flag):
                self.assertIn(flag, self.help_text)

    def test_ends_at_the_last_option(self):
        last = [line for line in self.help_text.splitlines() if line.strip()][-1]
        self.assertTrue(last.lstrip().startswith("-h|--help"), last)

    def test_knob_warnings_do_not_precede_help(self):
        env = base_env(REIFY_VERIFY_CHECK_TIMEOUT="bogus")
        for side, outcome in (("shim", run_shim(["--help"], env)), ("direct", run_py(["--help"], env))):
            self.assertEqual(outcome.returncode, 0, side)
            self.assertEqual(outcome.stderr, "", side)


class TestKnobRegistry(unittest.TestCase):
    """`--print-knobs` record shape, the ten duration knobs against the plan's walls,
    one sampled knob per other parser, and the doc. It does not check that the
    registry covers every knob verify.sh reads."""

    RECORD_KEYS = {"v", "name", "parser", "default", "meaning", "value"}
    PARSERS = {"duration", "text", "text-unset-only", "flag-one", "flag-set"}
    VALID_DURATIONS = ("7", "7s", "7m", "7h", "7d")
    INVALID_DURATIONS = ("7x", "7mm", "m", "-1", "1.5", " 7")
    OVERRIDES = dict(
        zip(
            (site.knob for site in DURATION_SITES),
            ("11m", "12m", "13m", "14m", "15m", "16m", "17m", "18m", "19m", "20m"),
            strict=True,
        )
    )
    PARSER_CASES = (
        ("REIFY_GATE_EXCLUDE_HEAVY", "flag-one", (("1", True), ("0", False), ("true", False), ("", False))),
        ("REIFY_PSI_GATE_THRESHOLD", "text", ((None, "50"), ("", "50"), ("70", "70"))),
        ("REIFY_PSI_GATE_MEM_FULL_THRESHOLD", "text-unset-only", ((None, "10"), ("", ""))),
        ("REIFY_INFRA_SUITE_ACTIVE", "flag-set", (("x", True), ("", False))),
        ("REIFY_VERIFY_LEDGER_DIR", "text", ((None, None), ("/tmp/x", "/tmp/x"))),
    )

    @classmethod
    def setUpClass(cls):
        cls.records, cls.stderr = knob_report(base_env())

    def check_timeout(self, raw):
        env = base_env(REIFY_VERIFY_CHECK_TIMEOUT=raw)
        plan = shim_plan(CHECK_SITE.scenario, env)
        records, py_stderr = knob_report(env)
        return (
            CHECK_SITE.wall(plan.stdout),
            plan.stderr.splitlines(),
            records[CHECK_SITE.knob]["value"],
            py_stderr,
        )

    def test_record_shape(self):
        outcome = run_py(["--print-knobs"], base_env())
        records = json_lines(outcome)
        self.assertEqual(self.stderr, "")
        self.assertTrue(records)
        names = [record["name"] for record in records]
        self.assertEqual(len(names), len(set(names)))
        for record in records:
            with self.subTest(knob=record.get("name")):
                self.assertEqual(set(record), self.RECORD_KEYS)
                self.assertEqual(record["v"], 1)
                self.assertTrue(record["name"].startswith("REIFY_"))
                self.assertIn(record["parser"], self.PARSERS)
                self.assertTrue(record["meaning"].strip())
                self.assertNotIn("\n", record["meaning"])
                default = record["default"]
                if isinstance(default, dict):
                    self.assertEqual(set(default), {"derived"})
                    self.assertTrue(default["derived"].strip())
                else:
                    self.assertIsInstance(default, str)

    def test_duration_defaults_equal_the_plan_walls(self):
        plans = {}
        for site in DURATION_SITES:
            with self.subTest(knob=site.knob):
                if site.scenario not in plans:
                    plans[site.scenario] = shim_plan(site.scenario, base_env()).stdout
                record = self.records[site.knob]
                self.assertEqual(record["parser"], "duration")
                self.assertEqual(record["default"], site.wall(plans[site.scenario]))

    def test_duration_overrides_render_on_plan_lines_and_as_values(self):
        env = base_env(**self.OVERRIDES)
        records, py_stderr = knob_report(env)
        self.assertEqual(py_stderr, "")
        plans = {}
        for site in DURATION_SITES:
            with self.subTest(knob=site.knob):
                if site.scenario not in plans:
                    plans[site.scenario] = shim_plan(site.scenario, env).stdout
                self.assertEqual(site.wall(plans[site.scenario]), self.OVERRIDES[site.knob])
                self.assertEqual(records[site.knob]["value"], self.OVERRIDES[site.knob])

    def test_valid_durations_are_kept_verbatim(self):
        for raw in self.VALID_DURATIONS:
            with self.subTest(raw=raw):
                plan_wall, _, py_value, py_stderr = self.check_timeout(raw)
                self.assertEqual(plan_wall, raw)
                self.assertEqual(py_value, raw)
                self.assertEqual(py_stderr, "")

    def test_invalid_durations_warn_once_and_use_the_default(self):
        default = self.records[CHECK_SITE.knob]["default"]
        for raw in self.INVALID_DURATIONS:
            with self.subTest(raw=raw):
                warning = (
                    f"verify.sh: WARNING: invalid {CHECK_SITE.knob}={raw}; "
                    f"using default {default}"
                )
                plan_wall, plan_lines, py_value, py_stderr = self.check_timeout(raw)
                self.assertEqual(plan_wall, default)
                self.assertEqual(py_value, default)
                self.assertIn(warning, plan_lines)
                self.assertEqual(py_stderr.splitlines().count(warning), 1, py_stderr)

    def test_empty_duration_is_the_default_without_a_warning(self):
        default = self.records[CHECK_SITE.knob]["default"]
        plan_wall, plan_lines, py_value, py_stderr = self.check_timeout("")
        self.assertEqual(plan_wall, default)
        self.assertEqual(py_value, default)
        self.assertFalse([line for line in plan_lines if "WARNING: invalid" in line])
        self.assertEqual(py_stderr, "")

    def test_every_other_parser_kind(self):
        for name, parser, cases in self.PARSER_CASES:
            self.assertEqual(self.records[name]["parser"], parser, name)
            for raw, expected in cases:
                with self.subTest(knob=name, raw=raw):
                    env = base_env() if raw is None else base_env(**{name: raw})
                    records, _ = knob_report(env)
                    self.assertEqual(records[name]["value"], expected)

    def test_the_debug_build_wall_is_a_duration_knob(self):
        record = self.records[BUILD_WALL_KNOB]
        self.assertEqual((record["parser"], record["default"]), ("duration", "60m"))
        self.assertEqual(record["value"], "60m")

    SPLIT_PASS_WALL_KNOBS = (
        ("REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE", "60m"),
        ("REIFY_VERIFY_GUI_FEATURE_TEST_BUILD_TIMEOUT", "45m"),
        ("REIFY_VERIFY_TEST_LIST_TIMEOUT", "10m"),
    )

    def test_the_split_pass_walls_are_duration_knobs(self):
        """Task 12926: the release and gui-feature builds, and every listing, have walls of their own."""
        for name, default in self.SPLIT_PASS_WALL_KNOBS:
            with self.subTest(knob=name):
                record = self.records[name]
                self.assertEqual((record["parser"], record["default"]), ("duration", default))
                self.assertEqual(record["value"], default)

    def test_a_derived_default_is_not_a_value(self):
        record = self.records["REIFY_VERIFY_LEDGER_DIR"]
        self.assertIsNone(record["value"])
        self.assertIsInstance(record["default"], dict)

    def test_every_knob_is_documented(self):
        doc = KNOBS_DOC.read_text(encoding="utf-8")
        for name in self.records:
            with self.subTest(knob=name):
                self.assertIn(f"`{name}`", doc)

    def test_knob_warnings_fire_after_argv(self):
        env = base_env(REIFY_VERIFY_CHECK_TIMEOUT="bogus")
        py = run_py(["--print-knobs", "--bogus"], env)
        self.assertEqual(py.returncode, 64)
        self.assertEqual(py.stdout, "")
        self.assertEqual(
            py.stderr.splitlines()[0], f"{ERROR_PREFIX}unknown argument '--bogus'"
        )
        self.assertNotIn("WARNING", py.stderr)

    def test_the_shim_accepts_the_query_flag(self):
        shim = run_shim(["--print-knobs"], base_env())
        self.assertEqual(shim.returncode, 0, shim.stderr)
        self.assertEqual((shim.stdout, shim.stderr), (run_py(["--print-knobs"], base_env()).stdout, ""))


def split_role_policy(lines):
    """(role lines by role, profile lines by profile) of a role-policy report."""
    roles = {line["role"]: line for line in lines if line["kind"] == "role"}
    profiles = {line["profile"]: line for line in lines if line["kind"] == "profile"}
    return roles, profiles


D3_FIELDS = (
    "default_profile",
    "prio_class",
    "force_scope_all",
    "force_profile_both",
    "jobserver",
    "heavy",
    "runs_ignored_in",
    "fail_fast",
    "records_confirm_manifest",
    "test_wall_default",
    "release_selector",
    "release_first",
    "infra_tier",
    "attempt_sidecar",
    "release_delta_skip_eligible",
    "sweep_ledger",
    "gui_feature_test_pass",
    "admission_exempt",
    "harness_dep_info_check",
)
T, F = True, False
D3_ROWS = {
    "task": ("debug", "nice -n 15 ionice -c 2 -n 7 ", F, F, "task", "exclude-eligible", [], T, F,
             None, "release-sensitive", F, "selective", F, F, F, T, F, T),
    "merge": ("both", "nice -n 5 ", T, T, "merge", "exclude-eligible", [], T, F,
              None, "release-sensitive", F, "wholesale", T, T, F, T, T, T),
    "offline": ("both", "nice -n 19 ionice -c3 ", F, F, "none", "only", ["release"], F, T,
                "13h", "workspace", F, "selective", F, F, F, F, F, F),
    "background": ("both", "nice -n 19 ionice -c3 ", T, F, "task", "none", [], T, F,
                   None, "release-sensitive", T, "wholesale", F, F, T, T, F, T),
}
D4_FIELDS = (
    "cargo_release_flag",
    "wall_knob",
    "build_wall_knob",
    "narrowable",
    "confirm_manifest",
    "confirm_sidecar",
    "retry_filter_env",
    "confirm_id_suffix",
)
D4_KNOB_FIELDS = ("wall_knob", "build_wall_knob", "confirm_manifest", "confirm_sidecar", "retry_filter_env")
# Every pass's build has its own wall (task 12926): `wall_knob` walls the run alone.
D4_ROWS = {
    "debug": ("", "REIFY_VERIFY_TEST_TIMEOUT", "REIFY_VERIFY_TEST_BUILD_TIMEOUT", T,
              "REIFY_VERIFY_CONFIRM_MANIFEST_DEBUG", "REIFY_VERIFY_CONFIRM_SIDECAR_DEBUG",
              "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE_DEBUG", " (debug profile)"),
    "release": ("--release", "REIFY_VERIFY_TEST_TIMEOUT_RELEASE", "REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE", F,
                "REIFY_VERIFY_CONFIRM_MANIFEST_RELEASE", "REIFY_VERIFY_CONFIRM_SIDECAR_RELEASE",
                "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE_RELEASE", ""),
}
BUILD_WALL_KNOB = "REIFY_VERIFY_TEST_BUILD_TIMEOUT"
RELEASE_BUILD_WALL_KNOB = "REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE"
LIST_WALL_KNOB = "REIFY_VERIFY_TEST_LIST_TIMEOUT"
# `--print-role-policy`'s per-profile build walls; `resolved.walls` stays the test-run walls.
BUILD_WALLS_KEY = "build_walls"


class TestRolePolicyTable(unittest.TestCase):
    """`--print-role-policy` prints the PRD's D3 role table and D4 profile table."""

    @classmethod
    def setUpClass(cls):
        cls.outcome = run_py(["--print-role-policy"], base_env())
        cls.lines = json_lines(cls.outcome)
        cls.roles, cls.profiles = split_role_policy(cls.lines)

    def test_shape(self):
        self.assertEqual(len(self.lines), 6)
        self.assertTrue(all(line["v"] == 1 for line in self.lines))
        self.assertEqual(
            [line["role"] for line in self.lines if line["kind"] == "role"],
            list(D3_ROWS),
        )
        self.assertEqual(
            [line["profile"] for line in self.lines if line["kind"] == "profile"],
            list(D4_ROWS),
        )
        self.assertEqual(self.outcome.stderr, "")

    def test_role_policies_equal_d3(self):
        for role, row in D3_ROWS.items():
            with self.subTest(role=role):
                policy = self.roles[role]["policy"]
                self.assertEqual(set(policy), set(D3_FIELDS))
                expected = dict(zip(D3_FIELDS, row))
                prio = policy["prio_class"]
                self.assertIsInstance(prio, dict)
                self.assertEqual(prio["prefix"], expected.pop("prio_class"))
                actual = {k: v for k, v in policy.items() if k != "prio_class"}
                self.assertEqual(actual, expected)

    def test_idle_roles_share_one_prio_class(self):
        self.assertEqual(
            self.roles["offline"]["policy"]["prio_class"]["name"],
            self.roles["background"]["policy"]["prio_class"]["name"],
        )

    def test_profile_policies_equal_d4(self):
        for profile, row in D4_ROWS.items():
            with self.subTest(profile=profile):
                policy = self.profiles[profile]["policy"]
                self.assertEqual(set(policy), set(D4_FIELDS))
                self.assertEqual(policy, dict(zip(D4_FIELDS, row)))

    def test_profile_knobs_are_registry_knobs(self):
        records, _ = knob_report(base_env())
        for profile, line in self.profiles.items():
            for name in D4_KNOB_FIELDS:
                with self.subTest(profile=profile, field=name):
                    if line["policy"][name] is None:
                        continue
                    self.assertIn(line["policy"][name], records)

    def test_a_role_test_wall_default_replaces_every_profiles_knob_default(self):
        records, _ = knob_report(base_env())
        registry_defaults = {
            "debug": records["REIFY_VERIFY_TEST_TIMEOUT"]["default"],
            "release": records["REIFY_VERIFY_TEST_TIMEOUT_RELEASE"]["default"],
        }
        expected = {role: registry_defaults for role in D3_ROWS} | {"offline": {"debug": "13h", "release": "13h"}}
        resolved = {role: line["resolved"]["walls"] for role, line in self.roles.items()}
        self.assertEqual(resolved, expected)

    def test_a_role_test_wall_default_replaces_the_build_knobs_default(self):
        records, _ = knob_report(base_env())
        debug, release = records[BUILD_WALL_KNOB]["default"], records[RELEASE_BUILD_WALL_KNOB]["default"]
        expected = {role: {"debug": debug, "release": release} for role in D3_ROWS} | {
            "offline": {"debug": "13h", "release": "13h"}
        }
        resolved = {role: line["resolved"][BUILD_WALLS_KEY] for role, line in self.roles.items()}
        self.assertEqual(resolved, expected)

    def test_queries_are_exclusive(self):
        py = run_py(["--print-knobs", "--print-role-policy"], base_env())
        self.assertEqual(py.returncode, 64)
        self.assertEqual(py.stdout, "")
        self.assertEqual(
            py.stderr,
            f"{ERROR_PREFIX}query already set to '--print-knobs', "
            "got '--print-role-policy'\n",
        )
        repeated = run_py(["--print-role-policy", "--print-role-policy"], base_env())
        self.assertEqual(repeated.returncode, 0, repeated.stderr)
        self.assertEqual(repeated.stdout, self.outcome.stdout)

    def test_a_query_takes_no_action(self):
        cases = (
            (["lint", "--print-knobs"], "--print-knobs", "lint"),
            (["--print-role-policy", "test", "--print-plan"], "--print-role-policy", "test"),
            (["all", "--print-plan", "--print-role-policy"], "--print-role-policy", "all"),
        )
        for argv, query, action in cases:
            with self.subTest(argv=argv):
                py = run_py(argv, base_env())
                self.assertEqual(py.returncode, 64)
                self.assertEqual(py.stdout, "")
                self.assertEqual(
                    py.stderr, f"{ERROR_PREFIX}query '{query}' takes no action (got '{action}')\n"
                )

    def test_a_query_takes_the_same_validation_path(self):
        bogus = run_py(["--print-role-policy"], base_env(DF_VERIFY_ROLE="bogus"))
        self.assertEqual(bogus.returncode, 64)
        self.assertEqual(
            bogus.stderr,
            f"{ERROR_PREFIX}unknown DF_VERIFY_ROLE 'bogus' "
            "(want task|merge|offline|background)\n",
        )
        weird = run_py(["--print-role-policy", "--profile=weird"], base_env())
        self.assertEqual(weird.returncode, 64)
        self.assertEqual(
            weird.stderr,
            f"{ERROR_PREFIX}invalid --profile 'weird' (want debug|release|both)\n",
        )

    def test_the_shim_accepts_the_query_flag(self):
        shim = run_shim(["--print-role-policy"], base_env())
        self.assertEqual(shim.returncode, 0, shim.stderr)
        self.assertEqual((shim.stdout, shim.stderr), (self.outcome.stdout, ""))


HEAVY_HEADER_PREFIX = "# heavy partition — HEAVY="
CARGO_LINE_RE = re.compile(r"timeout --kill-after=60 (\S+) (.*?)cargo (.*)")
# A pass's build runs the build script (task 12926), which drives cargo itself: `args` is its argv.
BUILD_LINE_RE = re.compile(rf"timeout --kill-after=60 (\S+) (.*?)python3 -I -B {re.escape(BUILD_SCRIPT)} (.*)")
MAKEFLAGS_EXPORT = "export CARGO_MAKEFLAGS=--jobserver-auth=fifo:"
OFFLINE_MAKEFLAGS_NOTE = "CARGO_MAKEFLAGS left unset (offline role"
NEXTEST_RUN = "nextest run "
NEXTEST_LIST = "nextest list "
PASS_KINDS = {"debug": "debug", "release": "release", "debug+gui": "gui-feature"}
ROLES = tuple(D3_ROWS)


@dataclass(frozen=True)
class CargoLine:
    """A walled plan line: a cargo command (args after `cargo `) or a pass's build (args after the script)."""

    wall: str
    prio: str
    args: str


class TextPlan:
    """The facts a text `--print-plan` stdout states, read on demand."""

    def __init__(self, stdout):
        self.text = stdout
        self.lines = stdout.splitlines()

    def header(self):
        line = next(line for line in self.lines if line.startswith(PLAN_HEADER))
        return dict(token.split("=", 1) for token in line[len(PLAN_HEADER):].split())

    def heavy_partition(self):
        return next(
            line[len(HEAVY_HEADER_PREFIX):]
            for line in self.lines
            if line.startswith(HEAVY_HEADER_PREFIX)
        )

    def jobserver_fifo(self):
        for line in self.lines:
            _, found, path = line.partition(MAKEFLAGS_EXPORT)
            if found:
                return path
        assert any(OFFLINE_MAKEFLAGS_NOTE in line for line in self.lines), (
            "the plan names neither a CARGO_MAKEFLAGS fifo nor the offline note"
        )
        return None

    def cargo_lines(self):
        return self._walled(CARGO_LINE_RE)

    def build_lines(self):
        return self._walled(BUILD_LINE_RE)

    def _walled(self, pattern):
        return [
            CargoLine(*match.groups())
            for line in self.lines
            if not line.startswith("#")
            for match in [pattern.search(line)]
            if match
        ]

    def prio(self):
        prios = {line.prio for line in self.cargo_lines()}
        assert len(prios) == 1, f"cargo lines disagree on the prio prefix: {prios}"
        return prios.pop()

    def nextest(self, kind):
        """The `cargo nextest run` lines of one kind, debug, release or gui-feature: each runs a pass's tests."""
        return [
            line for line in self.cargo_lines() if line.args.startswith(NEXTEST_RUN) and _nextest_kind(line.args) == kind
        ]

    def nextest_listings(self, kind):
        """The `cargo nextest list` lines of one kind: each lists the tests its pass's run will run."""
        return [
            line for line in self.cargo_lines() if line.args.startswith(NEXTEST_LIST) and _nextest_kind(line.args) == kind
        ]

    def nextest_build(self, kind):
        """The one build line of one kind: it builds that pass's programs without running a test."""
        (build,) = [line for line in self.build_lines() if _nextest_kind(line.args) == kind]
        return build

    def index_of(self, walled):
        """The plan line index of `walled`, a cargo or build line the plan holds once."""
        (index,) = [
            i for i, line in enumerate(self.lines)
            if not line.startswith("#")
            and any((match := pattern.search(line)) and CargoLine(*match.groups()) == walled
                    for pattern in (CARGO_LINE_RE, BUILD_LINE_RE))
        ]
        return index


def _selector_of(build_args):
    """The cargo selector tokens of a build line's argv (`… -- <selector> [--release] …`): `--workspace`,
    or each `-p <name>` pair."""
    tokens = build_args.split()
    tokens = tokens[tokens.index("--") + 1:]
    if tokens[:1] == ["--workspace"]:
        return ["--workspace"]
    selector = []
    while tokens[:1] == ["-p"]:
        selector, tokens = selector + tokens[:2], tokens[2:]
    return selector


def _packages_of(run_args):
    """The package names of a listing's or run's leading `package(<name>)` disjunction, in order: a Packages
    pass's filter opens with it (`-E '(package(a) | package(b)) & (<heavy>)'` or the bare disjunction), and a
    Workspace pass has none. The heavy partition's own package() terms are not read."""
    match = re.search(r"-E '\(?((?:package\([^)]*\)(?: \| )?)+)", run_args)
    return re.findall(r"package\(([^)]*)\)", match.group(1)) if match else []


def _config_of(args):
    """The --config-file a nextest argument string names."""
    tokens = args.split()
    return tokens[tokens.index("--config-file") + 1]


def _nextest_kind(args):
    """The kind of the pass a build, listing or run line belongs to, by the pass files it names."""
    (kind,) = {PASS_KINDS[name] for name in re.findall(r"target/reify-verify/([^/]+)/", args)}
    return kind


def shim_role_plan(role, argv, env, **kwargs):
    outcome = run_shim(argv, {**env, "DF_VERIFY_ROLE": role}, **kwargs)
    assert outcome.returncode == 0, outcome.stderr
    return TextPlan(outcome.stdout), outcome.stderr


def python_roles(env):
    outcome = run_py(["--print-role-policy"], env)
    roles, _ = split_role_policy(json_lines(outcome))
    return roles, outcome.stderr


class TestResolvedPolicyMatchesShimPlans(unittest.TestCase):
    """Each role line's policy and `resolved` values are what the shim's text plans show."""

    @classmethod
    def setUpClass(cls):
        cls._fifo_dir = tempfile.TemporaryDirectory()
        fifo_dir = Path(cls._fifo_dir.name)
        for name in ("task", "merge"):
            os.mkfifo(fifo_dir / name)
        cls.fifo_env = base_env(
            REIFY_JOBSERVER_TASK_FIFO=str(fifo_dir / "task"),
            REIFY_JOBSERVER_MERGE_FIFO=str(fifo_dir / "merge"),
            REIFY_JOBSERVER_SKIP_LIVENESS_PROBE="1",
        )
        cls.roles, cls.stderr = python_roles(cls.fifo_env)
        cls.both = {
            role: shim_role_plan(role, ["test", "--profile", "both", "--print-plan"], cls.fifo_env)[0]
            for role in ROLES
        }

    @classmethod
    def tearDownClass(cls):
        cls._fifo_dir.cleanup()

    def test_header_fields(self):
        for role, plan in self.both.items():
            self.assertEqual(
                set(plan.header()),
                {"action", "profile", "scope", "include_infra", "role"},
                f"{role}: the plan header's fields",
            )

    def test_resolved_shape(self):
        self.assertEqual(self.stderr, "")
        for role in ROLES:
            with self.subTest(role=role):
                resolved = self.roles[role]["resolved"]
                self.assertEqual(
                    set(resolved),
                    {"walls", BUILD_WALLS_KEY, "list_wall", "prio_prefix", "prio_warning", "jobserver_fifo",
                     "heavy_partition"},
                )
                self.assertIsInstance(resolved["list_wall"], str)
                self.assertEqual(set(resolved["walls"]), {"debug", "release"})
                self.assertEqual(set(resolved[BUILD_WALLS_KEY]), {"debug", "release"})

    def test_default_profile(self):
        for role in ROLES:
            with self.subTest(role=role):
                plan, _ = shim_role_plan(role, ["test", "--print-plan"], base_env())
                self.assertEqual(
                    plan.header()["profile"], self.roles[role]["policy"]["default_profile"]
                )

    def test_profile_both_plans(self):
        for role, plan in self.both.items():
            with self.subTest(role=role):
                line = self.roles[role]
                policy, resolved = line["policy"], line["resolved"]
                (debug,) = plan.nextest("debug")
                (release,) = plan.nextest("release")
                for profile, run in (("debug", debug), ("release", release)):
                    build = plan.nextest_build(profile)
                    (listing,) = plan.nextest_listings(profile)
                    self.assertEqual(run.wall, resolved["walls"][profile])
                    self.assertEqual(build.wall, resolved["build_walls"][profile])
                    self.assertEqual(listing.wall, resolved["list_wall"])
                    self.assertLess(plan.index_of(build), plan.index_of(listing))
                    self.assertLess(plan.index_of(listing), plan.index_of(run))
                    self.assertEqual(build.prio, resolved["prio_prefix"])
                self.assertEqual(plan.prio(), resolved["prio_prefix"])
                self.assertIsNone(resolved["prio_warning"])
                workspace = policy["release_selector"] == "workspace"
                release_selector = _selector_of(plan.nextest_build("release").args)
                self.assertEqual(release_selector == ["--workspace"], workspace, release_selector)
                if not workspace:
                    self.assertEqual(release_selector[:1], ["-p"], release_selector)
                    self.assertEqual(_packages_of(release.args), release_selector[1::2], release.args)
                for nextest in (debug, release):
                    self.assertEqual(
                        "--no-fail-fast" in nextest.args.split(), not policy["fail_fast"]
                    )
                self.assertEqual(
                    "_confirm_rc=$?" in plan.text, policy["records_confirm_manifest"]
                )
                self.assertEqual(
                    bool(plan.nextest("gui-feature")), policy["gui_feature_test_pass"]
                )
                self.assertEqual(plan.heavy_partition(), resolved["heavy_partition"])
                self.assertEqual(plan.jobserver_fifo(), resolved["jobserver_fifo"])

    def test_heavy_exclusion_knob(self):
        env = base_env(REIFY_GATE_EXCLUDE_HEAVY="1")
        roles, _ = python_roles(env)
        expected = {"task": "excluded", "merge": "excluded", "offline": "only", "background": "included"}
        for role in ROLES:
            with self.subTest(role=role):
                plan, _ = shim_role_plan(role, ["test", "--print-plan"], env)
                self.assertEqual(plan.heavy_partition(), roles[role]["resolved"]["heavy_partition"])
                self.assertEqual(plan.heavy_partition(), expected[role])

    def test_wall_overrides(self):
        env = base_env(REIFY_VERIFY_TEST_TIMEOUT="7m", REIFY_VERIFY_TEST_TIMEOUT_RELEASE="7h")
        roles, py_stderr = python_roles(env)
        self.assertEqual(py_stderr, "")
        for role in ROLES:
            with self.subTest(role=role):
                plan, _ = shim_role_plan(role, ["test", "--profile", "both", "--print-plan"], env)
                walls = roles[role]["resolved"]["walls"]
                self.assertEqual(walls, {"debug": "7m", "release": "7h"})
                self.assertEqual(plan.nextest("debug")[0].wall, walls["debug"])
                self.assertEqual(plan.nextest("release")[0].wall, walls["release"])
                for profile in ("debug", "release"):
                    build = plan.nextest_build(profile)
                    self.assertEqual(build.wall, roles[role]["resolved"]["build_walls"][profile])
                    self.assertNotIn(build.wall, ("7m", "7h"), "the run knobs leave the build walls")

    def test_a_malformed_release_wall_warns_once_per_default(self):
        knob = "REIFY_VERIFY_TEST_TIMEOUT_RELEASE"
        env = base_env(**{knob: "abc"})
        roles, py_stderr = python_roles(env)
        plan_lines = set()
        for role in ROLES:
            with self.subTest(role=role):
                plan, plan_stderr = shim_role_plan(
                    role, ["test", "--profile", "both", "--print-plan"], env
                )
                plan_lines.update(plan_stderr.splitlines())
                release = roles[role]["resolved"]["walls"]["release"]
                self.assertEqual(release, "13h" if role == "offline" else "90m")
                self.assertEqual(plan.nextest("release")[0].wall, release)
        expected = [
            f"verify.sh: WARNING: invalid {knob}=abc; using default {default}"
            for default in ("90m", "13h")
        ]
        self.assertEqual(py_stderr.splitlines(), expected)
        for line in expected:
            self.assertIn(line, plan_lines)


class TestDebugBuildWall(unittest.TestCase):
    """Each pass's build wall: its own knob, resolved per role beside the test-run walls (the release build's
    knob since task 12926)."""

    def test_the_knob_moves_every_roles_debug_build_wall_only(self):
        env = base_env(**{BUILD_WALL_KNOB: "7m"})
        records, _ = knob_report(env)
        self.assertEqual(records[BUILD_WALL_KNOB]["value"], "7m", "witness: the knob took the value set")
        roles, py_stderr = python_roles(env)
        defaults, _ = python_roles(base_env())
        self.assertEqual(py_stderr, "")
        for role in ROLES:
            with self.subTest(role=role):
                resolved, default = roles[role]["resolved"], defaults[role]["resolved"]
                self.assertEqual(resolved[BUILD_WALLS_KEY], {"debug": "7m", "release": default[BUILD_WALLS_KEY]["release"]})
                self.assertEqual(resolved["walls"], default["walls"])
                self.assertEqual(resolved["list_wall"], default["list_wall"])

    def test_the_release_knob_moves_every_roles_release_build_wall_only(self):
        env = base_env(**{RELEASE_BUILD_WALL_KNOB: "7m"})
        roles, py_stderr = python_roles(env)
        defaults, _ = python_roles(base_env())
        self.assertEqual(py_stderr, "")
        for role in ROLES:
            with self.subTest(role=role):
                resolved, default = roles[role]["resolved"], defaults[role]["resolved"]
                self.assertEqual(resolved[BUILD_WALLS_KEY], {"debug": default[BUILD_WALLS_KEY]["debug"], "release": "7m"})
                self.assertEqual(resolved["walls"], default["walls"])
                self.assertEqual(resolved["list_wall"], default["list_wall"])

    def test_the_list_knob_moves_every_roles_list_wall_only(self):
        env = base_env(**{LIST_WALL_KNOB: "7m"})
        roles, py_stderr = python_roles(env)
        defaults, _ = python_roles(base_env())
        self.assertEqual(py_stderr, "")
        for role in ROLES:
            with self.subTest(role=role):
                resolved, default = roles[role]["resolved"], defaults[role]["resolved"]
                self.assertEqual(default["list_wall"], "10m", "premise: the list wall's default, every role's")
                self.assertEqual(resolved["list_wall"], "7m")
                self.assertEqual(resolved[BUILD_WALLS_KEY], default[BUILD_WALLS_KEY])
                self.assertEqual(resolved["walls"], default["walls"])

    def test_the_test_wall_knob_leaves_the_build_wall(self):
        env = base_env(REIFY_VERIFY_TEST_TIMEOUT="7m")
        roles, _ = python_roles(env)
        defaults, _ = python_roles(base_env())
        for role in ROLES:
            with self.subTest(role=role):
                resolved = roles[role]["resolved"]
                self.assertEqual(resolved["walls"]["debug"], "7m", "witness: the run wall moved")
                self.assertEqual(
                    resolved[BUILD_WALLS_KEY], defaults[role]["resolved"][BUILD_WALLS_KEY]
                )

    def test_a_malformed_build_wall_warns_once_per_default(self):
        env = base_env(**{BUILD_WALL_KNOB: "abc"})
        roles, py_stderr = python_roles(env)
        for role in ROLES:
            with self.subTest(role=role):
                default = "13h" if role == "offline" else "60m"
                self.assertEqual(roles[role]["resolved"][BUILD_WALLS_KEY], {"debug": default, "release": default})
        expected = [
            f"verify.sh: WARNING: invalid {BUILD_WALL_KNOB}=abc; using default {default}"
            for default in ("60m", "13h")
        ]
        self.assertEqual(py_stderr.splitlines(), expected)


class TestDebugBuildPlanLines(unittest.TestCase):
    """The text plan builds each pass as one build-script line ahead of its listing and run (task 12926; the
    debug pass alone had a `--no-run` build line before it), under the build knob's wall, and builds what the
    run runs."""

    def merge_plan(self, **env):
        plan, _ = shim_role_plan("merge", ["test", "--profile", "both", "--print-plan"], base_env(**env))
        return plan

    def test_a_merge_plan_builds_the_debug_pass_once_before_running_it(self):
        plan = self.merge_plan()
        build = plan.nextest_build("debug")
        (listing,) = plan.nextest_listings("debug")
        (debug,) = plan.nextest("debug")
        self.assertEqual(_selector_of(build.args), ["--workspace"], build.args)
        self.assertLess(plan.index_of(build), plan.index_of(listing))
        self.assertLess(plan.index_of(listing), plan.index_of(debug))
        self.assertEqual(build.prio, debug.prio)
        for run_only in (" -E ", "--no-fail-fast", "--test-threads", "--run-ignored"):
            with self.subTest(flag=run_only):
                self.assertNotIn(run_only, f" {build.args} ")
        self.assertEqual(_config_of(build.args), _config_of(debug.args), "both name one nextest config")

    def test_each_knob_moves_only_its_own_line(self):
        default = self.merge_plan()
        default_build, (default_list,), (default_run,) = (
            default.nextest_build("debug"), default.nextest_listings("debug"), default.nextest("debug")
        )
        for line in (default_build, default_list, default_run):
            self.assertNotEqual("7m", line.wall, "premise: 7m is no default")

        def debug_walls(plan):
            return plan.nextest_build("debug").wall, plan.nextest_listings("debug")[0].wall, plan.nextest("debug")[0].wall

        self.assertEqual(debug_walls(self.merge_plan(**{BUILD_WALL_KNOB: "7m"})), ("7m", default_list.wall, default_run.wall))
        self.assertEqual(debug_walls(self.merge_plan(**{LIST_WALL_KNOB: "7m"})), (default_build.wall, "7m", default_run.wall))
        self.assertEqual(
            debug_walls(self.merge_plan(REIFY_VERIFY_TEST_TIMEOUT="7m")), (default_build.wall, default_list.wall, "7m")
        )

    def test_the_list_knob_walls_every_listing(self):
        plan = self.merge_plan(**{LIST_WALL_KNOB: "7m"})
        listings = [line for kind in PASS_KINDS.values() for line in plan.nextest_listings(kind)]
        self.assertEqual(len(listings), 3, "non-vacuity: the merge plan lists the debug, release and gui passes")
        self.assertEqual({line.wall for line in listings}, {"7m"})

    def test_a_task_branch_plan_builds_what_it_runs(self):
        with tempfile.TemporaryDirectory() as scratch:
            clone = shared_clone(Path(scratch) / "tree")
            scratch_git(clone, "branch", "-f", "main", "HEAD")
            changed = clone / "crates" / "reify-doc" / "src" / "lib.rs"
            with changed.open("a", encoding="utf-8") as out:
                out.write("\n")
            plan, _ = shim_role_plan("task", ["test", "--scope", "branch", "--print-plan"], base_env(), tree=clone)
        build = plan.nextest_build("debug")
        (debug,) = plan.nextest("debug")
        selector = _selector_of(build.args)
        self.assertEqual(selector[:1], ["-p"], f"premise: the branch plan narrows: {build.args}")
        self.assertEqual(_packages_of(debug.args), selector[1::2], "the run selects the packages its build built")


class TestForcedScopeInTreeUnderTestClone(unittest.TestCase):
    """force_scope_all is what the shim's plan does with --scope staged, in a clone with no MERGE_HEAD."""

    @classmethod
    def setUpClass(cls):
        cls._scratch = tempfile.TemporaryDirectory()
        cls.clone = shared_clone(Path(cls._scratch.name) / "tree")
        cls.roles, _ = python_roles(base_env())

    @classmethod
    def tearDownClass(cls):
        cls._scratch.cleanup()

    def test_scope_staged(self):
        for role in ROLES:
            with self.subTest(role=role):
                forced = self.roles[role]["policy"]["force_scope_all"]
                plan, stderr = shim_role_plan(
                    role, ["test", "--scope", "staged", "--print-plan"], base_env(), tree=self.clone
                )
                self.assertEqual(plan.header()["scope"], "all" if forced else "staged")
                notice = (
                    f"verify.sh: DF_VERIFY_ROLE={role} — forcing --scope all "
                    "(integrity gate never narrows, contract C2)"
                )
                self.assertEqual(notice in stderr.splitlines(), forced)


class TestForcedProfile(unittest.TestCase):
    """force_profile_both widens a narrower --profile to both, with a notice and the JSON header's
    profile_widened; a role that does not force takes the argument, or its default_profile."""

    PROFILE_ARGS = ((), ("--profile", "debug"), ("--profile", "release"), ("--profile", "both"))
    NARROWER = ("debug", "release")

    @classmethod
    def setUpClass(cls):
        cls.roles, _ = python_roles(base_env())

    def test_profile_argument_under_every_role(self):
        for role in ROLES:
            policy = self.roles[role]["policy"]
            forced = policy["force_profile_both"]
            for profile_args in self.PROFILE_ARGS:
                asked = profile_args[1] if profile_args else None
                with self.subTest(role=role, profile=asked):
                    outcome = run_shim(
                        ["test", "--scope", "all", *profile_args, "--print-plan=json"],
                        base_env(DF_VERIFY_ROLE=role),
                    )
                    (header,) = [line for line in json_lines(outcome) if line["record"] == "header"]
                    widened = forced and asked in self.NARROWER
                    expected = "both" if forced else (asked or policy["default_profile"])
                    self.assertEqual(header["profile"], expected)
                    self.assertIn("profile_widened", header)
                    self.assertEqual(header["profile_widened"], "role_forces_both" if widened else None)
                    notice = f"verify.sh: DF_VERIFY_ROLE={role} — forcing --profile both (was --profile {asked})"
                    self.assertEqual(notice in outcome.stderr.splitlines(), widened, outcome.stderr)
                    self.assertFalse(
                        any("forcing --profile both" in line for line in outcome.stderr.splitlines())
                        and not widened,
                        outcome.stderr,
                    )

    def test_an_action_without_tests_announces_no_widening(self):
        # --profile steers only the test family; lint and typecheck ignore it.
        for action in ("lint", "typecheck"):
            with self.subTest(action=action):
                outcome = run_shim(
                    [action, "--scope", "all", "--profile", "debug", "--print-plan=json"],
                    base_env(DF_VERIFY_ROLE="merge"),
                )
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                self.assertEqual(
                    [line for line in outcome.stderr.splitlines() if "forcing --profile both" in line],
                    [],
                    outcome.stderr,
                )


class TestPrioDegradedTools(unittest.TestCase):
    """Without ionice, or without nice, the prio prefix and warning degrade as the shim's plan shows."""

    FARMS = {"no-ionice": ("ionice",), "no-nice": ("nice", "ionice")}

    @classmethod
    def setUpClass(cls):
        cls._scratch = tempfile.TemporaryDirectory()
        on_path = base_env()["PATH"].split(os.pathsep)
        cls.farms = {
            name: path_farm(Path(cls._scratch.name), *excluded, source_dirs=on_path)
            for name, excluded in cls.FARMS.items()
        }

    @classmethod
    def tearDownClass(cls):
        cls._scratch.cleanup()

    def test_degraded_prio(self):
        for farm_name, farm in self.farms.items():
            env = base_env(PATH=str(farm))
            roles, _ = python_roles(env)
            for role in ROLES:
                with self.subTest(farm=farm_name, role=role):
                    plan, stderr = shim_role_plan(role, ["lint", "--print-plan"], env)
                    resolved = roles[role]["resolved"]
                    self.assertEqual(plan.prio(), resolved["prio_prefix"])
                    warnings = [line for line in stderr.splitlines() if "not found;" in line]
                    self.assertEqual(warnings, [resolved["prio_warning"]] if resolved["prio_warning"] else [])


CPU_ADMIT = REPO_ROOT / "scripts" / "cpu-admit.sh"
CPU_ADMIT_DRIVER = (
    'source "$1"; shift; for a; do declare -g -- "$a"; done; cpu_admit requeue'
)


class TestCpuAdmitExemption(unittest.TestCase):
    """cpu_admit's exemption: the role decides unless the caller passes _ca_exempt (PRD D3 Q3, §5 B5)."""

    @classmethod
    def setUpClass(cls):
        cls._scratch = tempfile.TemporaryDirectory()
        cls.missing = str(Path(cls._scratch.name) / "no-such-pressure-file")
        cls.roles, _ = python_roles(base_env())

    @classmethod
    def tearDownClass(cls):
        cls._scratch.cleanup()

    def fail_open(self, prefix):
        return f"{prefix}: WARNING — fail-open — kernel lacks {self.missing}"

    def run_cli(self, role, **extra):
        env = base_env(DF_VERIFY_ROLE=role, REIFY_CPU_ADMIT_PROC_PATH=self.missing, **extra)
        return _run([str(CPU_ADMIT), "requeue"], env, REPO_ROOT)

    def run_explicit(self, role, exempt=None):
        """cpu_admit sourced, with every _ca_* of the caller contract assigned explicitly."""
        params = {
            "_ca_threshold": "50",
            "_ca_max_wait": "0",
            "_ca_poll": "1",
            "_ca_proc_path": self.missing,
            "_ca_disable": "",
            "_ca_window": "",
            "_ca_dispatch": "",
            "_ca_log_prefix": "probe",
            "_ca_gate_name": "",
            "_ca_failopen_txt": "fail-open",
            "_ca_clock_reason": "",
            "_ca_mem_proc_path": self.missing,
            "_ca_mem_full_threshold": "",
            "_ca_mem_some_threshold": "",
        }
        if exempt is not None:
            params["_ca_exempt"] = exempt
        argv = [BASH, "-c", CPU_ADMIT_DRIVER, "_", str(CPU_ADMIT)]
        argv += [f"{name}={value}" for name, value in params.items()]
        return _run(argv, base_env(DF_VERIFY_ROLE=role), REPO_ROOT)

    def test_standalone_role_contract(self):
        self.assertEqual(set(self.roles), set(ROLES))
        for role in ROLES:
            with self.subTest(role=role):
                outcome = self.run_cli(role)
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                exempt = self.roles[role]["policy"]["admission_exempt"]
                expected = "cpu-admit: bypass (role=merge)" if exempt else self.fail_open("cpu-admit")
                self.assertEqual(outcome.stderr.splitlines(), [expected])

    def test_explicit_exemption_overrides_the_role(self):
        outcome = self.run_explicit("task", exempt="1")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stderr.splitlines(), ["probe: bypass (role=task)"])

    def test_explicit_non_exemption_overrides_the_role(self):
        outcome = self.run_explicit("merge", exempt="0")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stderr.splitlines(), [self.fail_open("probe")])

    def test_an_invalid_exemption_is_a_usage_error(self):
        outcome = self.run_explicit("task", exempt="2")
        self.assertEqual(outcome.returncode, 64, outcome.stderr)
        self.assertEqual(
            outcome.stderr.splitlines(), ["probe: ERROR — invalid _ca_exempt '2' (want 0|1)"]
        )

    def test_an_absent_or_empty_exemption_keeps_the_role_comparison(self):
        for exempt in (None, ""):
            for role, expected in (
                ("merge", "probe: bypass (role=merge)"),
                ("task", self.fail_open("probe")),
            ):
                with self.subTest(exempt=exempt, role=role):
                    outcome = self.run_explicit(role, exempt=exempt)
                    self.assertEqual(outcome.returncode, 0, outcome.stderr)
                    self.assertEqual(outcome.stderr.splitlines(), [expected])

    def test_no_ambient_flag_exempts_the_cli(self):
        outcome = self.run_cli("task", _ca_exempt="1")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stderr.splitlines(), [self.fail_open("cpu-admit")])


SEMAPHORE_LIB = REPO_ROOT / "scripts" / "lib_test_semaphore.sh"
ACQUIRED = "acquired test slot"


def semaphore_bypass(role):
    return f"lib_test_semaphore.sh: bypass (role={role}) — no slot acquired"


class TestSemaphoreExemption(unittest.TestCase):
    """The test-slot exemption: the role decides unless --hold passes --admission-exempt (§5 B5)."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.lock = str(Path(scratch.name) / "semaphore.lock")

    def run_lib(self, role, *argv):
        env = base_env(
            DF_VERIFY_ROLE=role, REIFY_TEST_SEMAPHORE_LOCK=self.lock, REIFY_TEST_SEMAPHORE_WAIT="0"
        )
        return _run([BASH, str(SEMAPHORE_LIB), *argv], env, REPO_ROOT)

    def test_standalone_role_contract(self):
        roles, _ = python_roles(base_env())
        self.assertEqual(set(roles), set(ROLES))
        for role in ROLES:
            with self.subTest(role=role):
                outcome = self.run_lib(role, "true")
                self.assertEqual(outcome.returncode, 0, outcome.stderr)
                if roles[role]["policy"]["admission_exempt"]:
                    self.assertIn(semaphore_bypass("merge"), outcome.stderr.splitlines())
                    self.assertNotIn(ACQUIRED, outcome.stderr)
                else:
                    self.assertIn(ACQUIRED, outcome.stderr)
                    self.assertNotIn("bypass", outcome.stderr)

    def assert_held(self, outcome):
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(outcome.stdout, "held\n")

    def test_explicit_exemption_overrides_the_role(self):
        outcome = self.run_lib("task", "--hold", "--admission-exempt", "1")
        self.assert_held(outcome)
        self.assertIn(semaphore_bypass("task"), outcome.stderr.splitlines())
        self.assertNotIn(ACQUIRED, outcome.stderr)

    def test_explicit_non_exemption_overrides_the_role(self):
        outcome = self.run_lib("merge", "--hold", "--admission-exempt", "0")
        self.assert_held(outcome)
        self.assertIn(ACQUIRED, outcome.stderr)
        self.assertNotIn("bypass", outcome.stderr)

    def test_bare_hold_keeps_the_role_contract(self):
        outcome = self.run_lib("merge", "--hold")
        self.assert_held(outcome)
        self.assertIn(semaphore_bypass("merge"), outcome.stderr.splitlines())

    def test_usage_errors(self):
        for argv in (
            ("--hold", "--admission-exempt", "2"),
            ("--hold", "--admission-exempt"),
            ("--hold", "--bogus"),
        ):
            with self.subTest(argv=argv):
                outcome = self.run_lib("task", *argv)
                self.assertEqual(outcome.returncode, 64, outcome.stderr)
                self.assertEqual(outcome.stdout, "")


INFRA_MAP = REPO_ROOT / "scripts" / "verify-pipeline-infra-tests.txt"
PACKAGE_DIR = REPO_ROOT / "scripts" / "reify_verify"
PIPELINE_GUARD = REPO_ROOT / "scripts" / "verify-pipeline-guard.sh"
VERIFY_GLOB = "tests/infra/test_verify_*.sh"
POLICY_WRAPPER = "tests/infra/test_verify_policy.sh"


def infra_map_rows():
    """The map's active rows: both whitespace-separated fields non-empty."""
    rows = set()
    for line in INFRA_MAP.read_text(encoding="utf-8").splitlines():
        if re.match(r"\s*#", line):
            continue
        fields = line.split()
        if len(fields) >= 2:
            rows.add((fields[0], fields[1]))
    return rows


def package_modules():
    modules = [f"scripts/reify_verify/{path.name}" for path in sorted(PACKAGE_DIR.glob("*.py"))]
    return [*modules, "scripts/verify.py"]


class TestInfraMapRegistration(unittest.TestCase):
    """Moving logic out of verify.sh never narrows task-tier infra selection (D14)."""

    def assert_row(self, rows, artifact, glob):
        self.assertTrue((artifact, glob) in rows, f"no map row: {artifact}    {glob}")

    def test_every_package_module_selects_both_globs(self):
        rows = infra_map_rows()
        modules = package_modules()
        self.assertGreater(len(modules), 1)
        for module in modules:
            with self.subTest(module=module):
                self.assert_row(rows, module, VERIFY_GLOB)
                self.assert_row(rows, module, POLICY_WRAPPER)

    def test_this_suites_own_files_select_its_wrapper(self):
        rows = infra_map_rows()
        for path in (
            "tests/infra/test_verify_policy.py",
            "tests/infra/tree_under_test.py",
            "docs/notes/verify-pipeline-knobs.md",
        ):
            with self.subTest(path=path):
                self.assert_row(rows, path, POLICY_WRAPPER)

    def test_the_guard_counts_every_module_as_registered(self):
        for module in package_modules():
            with self.subTest(module=module):
                outcome = _run(
                    ["bash", str(PIPELINE_GUARD), "is-registered", module], base_env(), REPO_ROOT
                )
                self.assertEqual(outcome.returncode, 0, outcome.stdout + outcome.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
