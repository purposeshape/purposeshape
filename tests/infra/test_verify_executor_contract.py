#!/usr/bin/env python3
"""
test_verify_executor_contract.py — B6, the Python executor's contract (S18 ε, task 9101;
PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md §5 B6, D10).

Every check drives a subprocess seam only: `bash scripts/lib_test_semaphore.sh`
and `python3 -I -B scripts/verify.py`. This module never imports reify_verify.
Readiness is always a blocking pipe read, never a sleep; a watchdog kills a
child that outlives HANG_GUARD_SECS so a broken arm fails instead of hanging.
The executor's cases run verify.py in executor_harness's shared clone, on its
stub farm, so every executed step is a stub.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_executor_contract.sh.
"""

import json
import os
import re
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from executor_harness import (  # noqa: E402
    ALL_PASS_JUNIT,
    BUILD_FAILED,
    CONFIRM_JUNIT,
    CONFIRM_LOG,
    CONFIRM_SUMMARY,
    FAILED_PREFIX,
    NAMING_SCRIPT,
    DESCRIBE_SCRIPT,
    BUILD_SCRIPT,
    NEXTEST_BUILD_CALL,
    NEXTEST_CALL,
    RECORDED,
    STILL_FAILING,
    SWEEP_LEDGER,
    Handshake,
    Launched,
    Scenario,
    apply_overlay,
    await_handshake,
    await_readable,
    await_stderr_line,
    build_reds_in,
    builds_feed_their_passes,
    cargo_knob,
    child_of,
    combined,
    confirm_state,
    discard_farm,
    executed_renders,
    executed_steps,
    failed_lines,
    forbidden_lines,
    freshness_check_fails,
    head_tree,
    hold_slot,
    json_plan,
    kill_pids,
    last_line,
    launch,
    nextest_reports,
    nextest_reports_red_in,
    nextest_reports_two_failures,
    nextest_builds,
    nextest_listings,
    nextest_test_runs,
    normalise_text,
    open_fifo,
    pass_of,
    plan_steps,
    plant_release_artifacts,
    program_knob,
    run_many_py,
    run_py,
    session_members,
    stubbed,
    tool_knob,
    write_program_stub,
)
from proc_strays import kill_strays, strays  # noqa: E402
from scope_record_harness import Clone, discard_clone, the_clone  # noqa: E402
from selective_infra_leaf_fixture import build_task_branch_fixture  # noqa: E402
from verify_ledger_env import hermetic_env  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
SEMAPHORE_LIB = REPO_ROOT / "scripts" / "lib_test_semaphore.sh"
HANG_GUARD_SECS = 300
BASH = shutil.which("bash") or "/bin/bash"
TYPECHECK_ALL = ("typecheck", "--scope", "all")
EMPTY_PLAN = ("typecheck", "--scope", "staged")
FAILING_TOOL = "scripts/check-manifold-deps.sh"
LAST_STEP_TOOL = "scripts/tree-sitter-freshness.sh check"
EVENT_LOG = "events.log"
TEST_ALL = ("test", "--scope", "all")
SLOT_EVENTS = "slot-events.log"
ATTEMPT_SIDECAR = "attempt.json"
PROBE_MEMBER = "tests/infra/test_verify_zz_probe.sh"
LINT_ALL = ("lint", "--scope", "all")
LANE_JOIN = 'wait "$_VERIFY_NODE_BG_PID"'
CONFIRM_DEBUG = ("test", "--profile", "debug", "--confirm-failed")
CONFIRM_RELEASE = ("test", "--profile", "release", "--confirm-failed")
DEBUG_ID_SUFFIX = " (debug profile)"
OFFLINE = {"DF_VERIFY_ROLE": "offline"}
OTHER_TREE = "1" * 40
GENERATED_CONFIG = "<scratch>/tmp/reify-nextest-occt.<tmp>"
SLOT_STARVATION = "@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation "
PSI_PRESSURE = "@@REIFY_CLOCK_STOP@@ reason=psi_pressure "
RETRY_MARKER = "@@REIFY_RETRY_SCOPE=failed_only@@ "
RETRY_TREE = "executor-contract-retry-tree"
BACKGROUND = {"DF_VERIFY_ROLE": "background"}
MERGE_ALL = ("all", "--scope", "all", "--profile", "both")
STEP_ENV_NAMES = "REIFY_VERIFY_RUN_ID"
RUN_ID = re.compile(r"^[0-9]+-[0-9]+-[0-9]+$")
JOURNAL_GLOB = "reify-verify-journal.*"
MAIN_CHECKOUT = "main-checkout"
TIMEOUT_WARNING = "verify.sh: WARNING: invalid REIFY_VERIFY_TEST_TIMEOUT=soon; using default 13h"


def tearDownModule():
    discard_clone()
    discard_farm()


def base_env(**overrides):
    """hermetic_env() without any REIFY_* or DF_* key, then `overrides`."""
    env = {k: v for k, v in hermetic_env().items() if not k.startswith(("REIFY_", "DF_"))}
    env.update(overrides)
    return env


class Watched:
    """A child process with pipes on fds 0-2, killed if it outlives the hang guard."""

    def __init__(self, argv, env):
        self.proc = subprocess.Popen(
            argv,
            cwd=REPO_ROOT,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        self._result = None
        self._watchdog = threading.Timer(HANG_GUARD_SECS, self.kill)
        self._watchdog.daemon = True
        self._watchdog.start()

    def kill(self):
        if self.proc.poll() is None:
            self.proc.kill()

    def available_stderr(self):
        """What the child has written to stderr so far, read without blocking."""
        fd = self.proc.stderr.fileno()
        os.set_blocking(fd, False)
        chunks = []
        try:
            while True:
                chunk = os.read(fd, 65536)
                if not chunk:
                    break
                chunks.append(chunk)
        except BlockingIOError:
            pass
        finally:
            os.set_blocking(fd, True)
        return b"".join(chunks)

    def finish(self):
        """Close stdin, drain both streams to EOF, reap. Returns (rc, stdout, stderr); idempotent."""
        if self._result is None:
            self.proc.stdin.close()
            stdout = self.proc.stdout.read()
            stderr = self.proc.stderr.read()
            self._result = (self.proc.wait(), stdout, stderr)
            self._watchdog.cancel()
            self.proc.stdout.close()
            self.proc.stderr.close()
        return self._result


def names_generated_config(outcome) -> bool:
    """Whether a `cargo nextest run` echo of the run names a config generated under its private TMPDIR."""
    return any(
        line.startswith("verify.sh: + ") and "cargo nextest run" in line and GENERATED_CONFIG in line
        for line in outcome.stderr.splitlines()
    )


def ignores_term(pid: int) -> bool:
    """Whether the process ignores SIGTERM, read from its /proc status SigIgn mask."""
    status = Path("/proc", str(pid), "status").read_text(encoding="utf-8")
    mask = next(line.split()[1] for line in status.splitlines() if line.startswith("SigIgn:"))
    return bool(int(mask, 16) & (1 << (signal.SIGTERM - 1)))


def event_rows(path, verb):
    """The pids of REIFY_SLOT_EVENT_LOG rows (`<ns> <pid> <VERB> [slot-N]`) with `verb`."""
    if not path.exists():
        return []
    rows = [line.split() for line in path.read_text(encoding="utf-8").splitlines()]
    return [int(fields[1]) for fields in rows if len(fields) >= 3 and fields[2] == verb]


class TestSemaphoreHolderArm(unittest.TestCase):
    """`lib_test_semaphore.sh --hold`: one `held` line once the slot is held; EOF on stdin releases."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.event_log = self.scratch / "slot-events.log"
        self.env = base_env(
            DF_VERIFY_ROLE="task",
            REIFY_TEST_SEMAPHORE_LOCK=str(self.scratch / "semaphore.lock"),
            REIFY_TEST_SEMAPHORE_WAIT="0",
            REIFY_SLOT_EVENT_LOG=str(self.event_log),
        )

    def hold(self):
        holder = Watched([BASH, str(SEMAPHORE_LIB), "--hold"], self.env)
        self.addCleanup(holder.finish)
        return holder

    def test_held_follows_the_acquired_line(self):
        holder = self.hold()
        self.assertEqual(holder.proc.stdout.readline(), b"held\n")
        self.assertIn(b"acquired test slot", holder.available_stderr())
        rc, rest, _ = holder.finish()
        self.assertEqual(rc, 0)
        self.assertEqual(rest, b"")

    def test_eof_on_stdin_releases(self):
        holder = self.hold()
        self.assertEqual(holder.proc.stdout.readline(), b"held\n")
        self.assertEqual(event_rows(self.event_log, "RELEASE"), [])
        rc, _, stderr = holder.finish()
        self.assertEqual(rc, 0, stderr)
        self.assertEqual(event_rows(self.event_log, "RELEASE"), [holder.proc.pid])

    def test_a_held_slot_refuses_with_tempfail(self):
        contender = self.hold()
        self.assertEqual(contender.proc.stdout.readline(), b"held\n")
        proc = subprocess.run(
            [BASH, str(SEMAPHORE_LIB), "--hold"],
            cwd=REPO_ROOT,
            env=self.env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=HANG_GUARD_SECS,
        )
        self.assertEqual(proc.returncode, 75)
        self.assertEqual(proc.stdout, b"")


@dataclass(frozen=True)
class Seen:
    """What a run left on disk, read before its scratch dir is deleted."""

    stub_log: str
    env_record: str
    event_log: str
    bash_env_ran: bool


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def _seen(side) -> Seen:
    return Seen(
        stub_log=_read(side.root / "stub.log"),
        env_record=_read(side.inputs / "env-record"),
        event_log=str(side.inputs / EVENT_LOG),
        bash_env_ran=(side.inputs / "bash-env-ran").exists(),
    )


def _bash_env(inputs: Path):
    script = inputs / "bash-env.sh"
    script.write_text(f"touch {inputs / 'bash-env-ran'}\n", encoding="utf-8")
    return {"BASH_ENV": str(script)}


def _event_log(inputs: Path):
    return {
        "REIFY_VERIFY_EVENT_LOG": str(inputs / EVENT_LOG),
        "STUB_ENV_FILE": str(inputs / "env-record"),
        "STUB_ENV_NAMES": "REIFY_VERIFY_EVENT_LOG",
    }


class TestExecutorCore(unittest.TestCase):
    """verify.py executes a plan's CARGO and TOOL steps: echo, run, stop on the first failure (PRD D10)."""

    SCENARIOS = {
        "pass": stubbed("typecheck passes", *TYPECHECK_ALL, STUB_ANNOUNCE="1"),
        "cargo 124": stubbed("cargo check exits 124", *TYPECHECK_ALL, **{cargo_knob("check"): "124"}),
        "tool 7": stubbed("a TOOL step exits 7", *TYPECHECK_ALL, **{tool_knob(FAILING_TOOL): "7"}),
        "signal": stubbed("cargo check dies of SIGTERM", *TYPECHECK_ALL, **{cargo_knob("check", "SIGNAL"): "TERM"}),
        "bash env": stubbed("BASH_ENV set", *TYPECHECK_ALL, setup=_bash_env),
        "event log": stubbed("REIFY_VERIFY_EVENT_LOG set", *TYPECHECK_ALL, setup=_event_log),
        "empty": stubbed("an empty plan", *EMPTY_PLAN),
    }

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        cls.stubbed_paths = apply_overlay([cls.SCENARIOS["pass"]])
        records = json_plan(cls.SCENARIOS["pass"])
        cls.steps = executed_steps(records)
        cls.renders = executed_renders(records)
        cls.cargo_check = next(step["render"] for step in cls.steps if step["kind"] == "cargo")
        cls.failing_tool = next(
            step["render"] for step in cls.steps if step["command"].get("path") == FAILING_TOOL
        )
        cls.empty_plan_steps = plan_steps(json_plan(cls.SCENARIOS["empty"]))
        runs = run_many_py(cls.SCENARIOS.values(), _seen)
        cls.runs = dict(zip(cls.SCENARIOS, runs))

    def outcome(self, name):
        return self.runs[name][0].outcome

    def seen(self, name) -> Seen:
        return self.runs[name][1]

    def stub_label(self, step) -> str | None:
        """The label the stub a step runs announces itself by; None for a step no stub replaces."""
        if step["kind"] == "cargo":
            return "cargo"
        path = step["command"].get("path")
        return path if path in self.stubbed_paths else None

    def test_a_passing_run_ends_with_all_checks_passed(self):
        outcome = self.outcome("pass")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(
            last_line(outcome.stderr),
            "verify.sh: all checks passed (action=typecheck profile=debug scope=all).",
        )

    def test_each_executed_step_follows_its_echo(self):
        lines = self.outcome("pass").stderr.splitlines()
        echoes = [n for n, line in enumerate(lines) if line.startswith("verify.sh: + ")]
        self.assertEqual([lines[n] for n in echoes], [f"verify.sh: + {render}" for render in self.renders])
        for n, step in zip(echoes, self.steps):
            label = self.stub_label(step)
            if label is not None:
                self.assertTrue(lines[n + 1].startswith(f"stub: {label} "), (lines[n], lines[n + 1]))

    def test_a_failing_cargo_step_exits_with_its_status(self):
        outcome = self.outcome("cargo 124")
        self.assertEqual(outcome.returncode, 124, outcome.stderr)
        self.assertEqual(last_line(outcome.stderr), f"verify.sh: FAILED (exit 124): {self.cargo_check}")
        self.assertNotIn(LAST_STEP_TOOL, self.seen("cargo 124").stub_log)

    def test_a_failing_tool_step_exits_with_its_status(self):
        outcome = self.outcome("tool 7")
        self.assertEqual(outcome.returncode, 7, outcome.stderr)
        self.assertEqual(last_line(outcome.stderr), f"verify.sh: FAILED (exit 7): {self.failing_tool}")
        self.assertNotIn("cargo check", self.seen("tool 7").stub_log)

    def test_a_signal_killed_step_exits_128_plus_its_signal(self):
        outcome = self.outcome("signal")
        self.assertEqual(outcome.returncode, 143, outcome.stderr)
        self.assertEqual(
            outcome.stderr.splitlines()[-2:],
            ["Terminated", f"verify.sh: FAILED (exit 143): {self.cargo_check}"],
        )

    def test_bash_env_is_never_read(self):
        self.assertEqual(self.outcome("bash env").returncode, 0, self.outcome("bash env").stderr)
        self.assertFalse(self.seen("bash env").bash_env_ran)

    def test_a_step_inherits_the_event_log(self):
        self.assertEqual(self.outcome("event log").returncode, 0, self.outcome("event log").stderr)
        seen = self.seen("event log")
        self.assertIn(f"cargo REIFY_VERIFY_EVENT_LOG={seen.event_log}", seen.env_record.splitlines())

    def test_no_line_matches_a_d8_forbidden_pattern(self):
        for name in self.SCENARIOS:
            with self.subTest(scenario=name):
                self.assertEqual(forbidden_lines(self.outcome(name)), [])

    def test_an_empty_plan_has_nothing_to_verify(self):
        self.assertEqual(self.empty_plan_steps, [], "premise: the plan is empty")
        outcome = self.outcome("empty")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(
            last_line(outcome.stderr),
            "verify.sh: nothing to verify (action=typecheck scope=staged) — no commands in plan.",
        )


def _slot_events(inputs: Path):
    return {"REIFY_SLOT_EVENT_LOG": str(inputs / SLOT_EVENTS)}


def _attempt_sidecar(inputs: Path):
    return {"REIFY_VERIFY_ATTEMPT_SIDECAR": str(inputs / ATTEMPT_SIDECAR)}


def _eligible_retry(inputs: Path):
    """A failed_only retry whose sidecar pins the tree it retries, over a filter file of one id."""
    sidecar, filter_file = inputs / ATTEMPT_SIDECAR, inputs / "retry-filter.txt"
    sidecar.write_text(f'{{"tree_oid":"{RETRY_TREE}"}}\n', encoding="utf-8")
    filter_file.write_text("reify_doc::tests::alpha\n", encoding="utf-8")
    return {
        "REIFY_VERIFY_RETRY_SCOPE": "failed_only",
        "REIFY_VERIFY_ATTEMPT_SIDECAR": str(sidecar),
        "REIFY_VERIFY_RETRY_TREE_OID": RETRY_TREE,
        "REIFY_VERIFY_RETRY_NEXTEST_FILTER_FILE": str(filter_file),
    }


def _cpu_pressure(inputs: Path):
    """A /proc/pressure/cpu-shaped file at avg10=99, as the compile gate's pressure source."""
    pressure = inputs / "cpu-pressure"
    pressure.write_text(
        "some avg10=99.00 avg60=99.00 avg300=99.00 total=1\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
        encoding="utf-8",
    )
    return {"REIFY_COMPILE_GATE_PROC_PATH": str(pressure)}


def _leaf_probe(inputs: Path):
    return {
        **_event_log(inputs),
        "PROBE_RECORD": str(inputs / "probe-record"),
    }


@dataclass(frozen=True)
class RegionSeen:
    """What a test-plan run left on disk, read before its scratch dir is deleted."""

    bash_env_ran: bool
    attempt: str | None
    generated_configs: tuple[str, ...]


def _region_seen(side) -> RegionSeen:
    sidecar = side.inputs / ATTEMPT_SIDECAR
    return RegionSeen(
        bash_env_ran=(side.inputs / "bash-env-ran").exists(),
        attempt=sidecar.read_text(encoding="utf-8") if sidecar.exists() else None,
        generated_configs=tuple(sorted(p.name for p in (side.root / "tmp").glob("reify-nextest-occt.*"))),
    )


class TestTestRegion(unittest.TestCase):
    """SENTINEL steps run through the semaphore holder, never in verify itself (PRD D10 SENTINEL, §10 ε signal)."""

    SCENARIOS = {
        "pass": stubbed("test passes", *TEST_ALL),
        "nextest 124": stubbed("cargo nextest run exits 124", *TEST_ALL, **{cargo_knob("nextest"): "124"}),
        "bash env": stubbed("BASH_ENV set", *TEST_ALL, setup=_bash_env),
        "merge": stubbed("merge-role test", *TEST_ALL, DF_VERIFY_ROLE="merge", setup=_attempt_sidecar),
    }
    RETRY = stubbed("a failed_only retry", *TEST_ALL, DF_VERIFY_ROLE="merge", setup=_eligible_retry)

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        cls.clone = clone
        plant_release_artifacts(clone)
        apply_overlay([cls.SCENARIOS["pass"], cls.SCENARIOS["merge"], cls.RETRY])
        runs = run_many_py(cls.SCENARIOS.values(), _region_seen)
        cls.runs = dict(zip(cls.SCENARIOS, runs))

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="executor-region-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.addCleanup(kill_strays, str(self.scratch))

    def outcome(self, name):
        return self.runs[name][0].outcome

    def seen(self, name) -> RegionSeen:
        return self.runs[name][1]

    def launch(self, scenario):
        launched = launch(scenario, self.scratch)
        self.addCleanup(launched.close)
        return launched

    def holders(self) -> list[int]:
        needle = str(self.clone.root / SEMAPHORE_LIB.relative_to(REPO_ROOT))
        return [pid for pid, cmdline in strays(needle) if "--hold" in cmdline.split()]

    def test_a_failing_nextest_run_exits_with_its_status(self):
        outcome = self.outcome("nextest 124")
        self.assertEqual(outcome.returncode, 124, outcome.stderr)
        last = last_line(outcome.stderr)
        self.assertTrue(last.startswith("verify.sh: FAILED (exit 124): "), last)
        self.assertIn("cargo nextest run --binaries-metadata target/reify-verify/debug/binaries.json ", last)

    def test_a_passing_test_run_prints_no_held_line(self):
        outcome = self.outcome("pass")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        self.assertEqual(last_line(outcome.stderr), "verify.sh: all checks passed (action=test profile=debug scope=all).")
        self.assertNotIn("held", outcome.stdout.splitlines())

    def test_slot_rows_carry_the_holders_pid_not_verifys(self):
        launched = self.launch(stubbed("slot events", *TEST_ALL, setup=_slot_events))
        outcome = launched.finish()
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        log = launched.inputs / SLOT_EVENTS
        acquired, released = event_rows(log, "ACQUIRE"), event_rows(log, "RELEASE")
        self.assertEqual(len(acquired), 1, log.read_text(encoding="utf-8") if log.exists() else "no slot event log")
        self.assertEqual(released, acquired)
        self.assertNotEqual(acquired[0], launched.proc.pid)

    def test_a_held_slot_refuses_with_tempfail(self):
        lock = self.scratch / "contended.lock"
        with hold_slot(lock):
            side = run_py(
                stubbed(
                    "slot held by a contender",
                    *TEST_ALL,
                    REIFY_TEST_SEMAPHORE_LOCK=str(lock),
                    REIFY_TEST_SEMAPHORE_WAIT="0",
                )
            )
        self.assertEqual(side.outcome.returncode, 75, side.outcome.stderr)
        self.assertEqual(last_line(side.outcome.stderr), "verify.sh: FAILED (exit 75): test-run semaphore acquire")

    def test_sigkill_of_verify_still_releases_the_slot(self):
        fifo = self.scratch / "nextest.fifo"
        os.mkfifo(fifo)
        reader = os.open(fifo, os.O_RDONLY | os.O_NONBLOCK)
        self.addCleanup(os.close, reader)
        launched = self.launch(
            stubbed(
                "SIGKILL while a region step blocks",
                *TEST_ALL,
                setup=_slot_events,
                **{cargo_knob("nextest", "FIFO"): str(fifo)},
            )
        )
        verify = os.pidfd_open(launched.proc.pid)
        self.addCleanup(os.close, verify)
        await_readable(reader, "the region step's handshake", also=verify)
        self.assertEqual(len(os.read(reader, 4096).split()), 3)
        holders = self.holders()
        self.assertEqual(len(holders), 1, f"holders found: {holders}; semaphore processes: {strays(SEMAPHORE_LIB.name)}")
        holder = os.pidfd_open(holders[0])
        self.addCleanup(os.close, holder)
        launched.proc.kill()
        launched.proc.wait()
        await_readable(holder, "the holder's exit")
        self.assertEqual(event_rows(launched.inputs / SLOT_EVENTS, "RELEASE"), holders)

    def test_bash_env_is_never_read(self):
        self.assertEqual(self.outcome("bash env").returncode, 0, self.outcome("bash env").stderr)
        self.assertFalse(self.seen("bash env").bash_env_ran)

    def test_a_merge_run_writes_the_attempt_sidecar(self):
        outcome = self.outcome("merge")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        attempt = self.seen("merge").attempt
        self.assertIsNotNone(attempt, "no attempt sidecar written")
        stamp = json.loads(attempt)
        self.assertEqual(sorted(stamp), ["profiles", "timestamp", "tree_oid"])
        self.assertEqual(stamp["profiles"], "debug release")

    def test_no_generated_nextest_config_is_left(self):
        for name in self.SCENARIOS:
            with self.subTest(scenario=name):
                self.assertTrue(names_generated_config(self.outcome(name)), self.outcome(name).stderr)
                self.assertEqual(self.seen(name).generated_configs, ())

    def test_no_line_matches_a_d8_forbidden_pattern(self):
        for name in self.SCENARIOS:
            with self.subTest(scenario=name):
                self.assertEqual(forbidden_lines(self.outcome(name)), [])

    def test_the_retry_marker_precedes_the_first_echo_in_one_capture(self):
        outcome = run_py(self.RETRY, merged=True).outcome
        self.assertEqual(outcome.returncode, 0, outcome.stdout)
        lines = outcome.stdout.splitlines()
        markers = [n for n, line in enumerate(lines) if line.startswith(RETRY_MARKER)]
        echoes = [n for n, line in enumerate(lines) if line.startswith("verify.sh: + ")]
        self.assertEqual(len(markers), 1, outcome.stdout)
        self.assertTrue(echoes, outcome.stdout)
        self.assertLess(markers[0], echoes[0], outcome.stdout)

    def test_the_event_log_reaches_steps_but_not_the_selective_infra_leaf(self):
        fixture = self.scratch / "fixture"
        fixture.mkdir()
        build_task_branch_fixture(fixture)
        tree = Clone(fixture)
        scenario = stubbed("selective-infra leaf", "test", "--scope", "branch", DF_VERIFY_ROLE="task", setup=_leaf_probe)
        apply_overlay([scenario], tree)
        probe = fixture / PROBE_MEMBER
        probe.parent.mkdir(parents=True)
        probe.write_text('printf \'%s\\n\' "${REIFY_VERIFY_EVENT_LOG-<unset>}" > "$PROBE_RECORD"\n', encoding="utf-8")
        seen = []
        side = run_py(scenario, tree, lambda ran: seen.append(_leaf_seen(ran)))
        self.assertEqual(side.outcome.returncode, 0, side.outcome.stderr)
        probe_record, env_record, event_log = seen[0]
        self.assertEqual(probe_record, "<unset>\n")
        self.assertIn(f"cargo REIFY_VERIFY_EVENT_LOG={event_log}", env_record.splitlines())


def _leaf_seen(side) -> tuple[str, str, str]:
    return _read(side.inputs / "probe-record"), _read(side.inputs / "env-record"), str(side.inputs / EVENT_LOG)


def _stdin_record(inputs: Path):
    return {program_knob("npm", "STDIN_FILE"): str(inputs / "stdin-record")}


class TestNodeLane(unittest.TestCase):
    """MAIN_SHELL steps: the node lane runs in the background beside clippy and joins later (PRD D10 MAIN_SHELL, D2)."""

    SCENARIOS = {
        "pass": stubbed("lint passes", *LINT_ALL),
        "npm 3": stubbed("the lane's npm exits 3", *LINT_ALL, **{program_knob("npm"): "3"}),
    }

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.SCENARIOS["pass"]])
        steps = plan_steps(json_plan(cls.SCENARIOS["pass"]))
        cls.lane_start = next(
            step["render"] for step in steps if step["kind"] == "main_shell" and step["command"]["type"] == "NodeLaneStart"
        )
        runs = run_many_py(cls.SCENARIOS.values(), lambda side: None)
        cls.runs = dict(zip(cls.SCENARIOS, runs))

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="executor-lane-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.addCleanup(kill_strays, str(self.scratch))

    def outcome(self, name):
        return self.runs[name][0].outcome

    def launch(self, scenario, **kwargs):
        launched = launch(scenario, self.scratch, **kwargs)
        self.addCleanup(launched.close)
        return launched

    def fifo(self, name: str) -> tuple[Path, int]:
        """A FIFO in the scratch dir and a non-blocking read end of it, closed at cleanup."""
        path = self.scratch / name
        os.mkfifo(path)
        reader = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        self.addCleanup(os.close, reader)
        return path, reader

    def test_a_passing_lane_is_started_and_joined(self):
        outcome = self.outcome("pass")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        lines = outcome.stderr.splitlines()
        start = lines.index(f"verify.sh: + {self.lane_start}")
        self.assertGreater(lines.index(f"verify.sh: + {LANE_JOIN}"), start)

    def test_a_failing_lane_fails_at_its_join(self):
        outcome = self.outcome("npm 3")
        self.assertEqual(outcome.returncode, 3, outcome.stderr)
        self.assertEqual(last_line(outcome.stderr), f"verify.sh: FAILED (exit 3): {LANE_JOIN}")

    def test_a_failing_step_tears_the_running_lane_down(self):
        lane_fifo, lane_reader = self.fifo("lane.fifo")
        clippy_fifo, clippy_reader = self.fifo("clippy.fifo")
        launched = self.launch(
            stubbed(
                "clippy fails while the lane blocks",
                *LINT_ALL,
                **{
                    program_knob("npm", "FIFO"): str(lane_fifo),
                    cargo_knob("clippy", "FIFO"): str(clippy_fifo),
                    cargo_knob("clippy"): "9",
                },
            )
        )
        verify = os.pidfd_open(launched.proc.pid)
        self.addCleanup(os.close, verify)
        await_readable(lane_reader, "the lane's handshake", also=verify)
        _pid, sid, _pgid = map(int, os.read(lane_reader, 4096).split())
        await_readable(clippy_reader, "clippy's handshake", also=verify)
        os.read(clippy_reader, 4096)
        go = os.open(clippy_fifo, os.O_WRONLY | os.O_NONBLOCK)
        self.addCleanup(os.close, go)
        os.write(go, b"go\n")
        returncode = launched.proc.wait(timeout=HANG_GUARD_SECS)
        survivors = session_members(sid)
        for pid in survivors:
            os.kill(pid, signal.SIGKILL)
        kill_strays(str(self.scratch))
        self.assertEqual(returncode, 9, launched.finish().stderr)
        self.assertEqual(survivors, [], f"the lane's session {sid} outlived verify")

    def test_the_lanes_stdin_is_dev_null(self):
        stdin = self.scratch / "verify-stdin"
        stdin.write_text("verify's own stdin\n", encoding="utf-8")
        with open(stdin, "rb") as verify_stdin:
            launched = self.launch(stubbed("lint, stdin recorded", *LINT_ALL, setup=_stdin_record), stdin=verify_stdin)
            outcome = launched.finish()
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        record = _read(launched.inputs / "stdin-record").splitlines()
        self.assertTrue(record, "no npm stub recorded its stdin")
        self.assertEqual(set(record), {"npm stdin=eof"})


def generated_configs(root: Path) -> tuple[str, ...]:
    return tuple(sorted(p.name for p in (root / "tmp").glob("reify-nextest-occt.*")))


class TestSignals(unittest.TestCase):
    """TERM, INT and HUP end a run 128+N once its steps' sessions are torn down, its slot released and its
    nextest config removed (PRD D10 Signals, Teardown).

    The vehicle blocks in the plan's first `cargo nextest run`, which runs under
    the plan's `timeout --kill-after=60`. GNU timeout puts itself and the stub
    in a process group of its own inside the step's session, so a teardown that
    signals only the step's own group misses the stub.
    """

    EXITS = {signal.SIGTERM: 143, signal.SIGINT: 130, signal.SIGHUP: 129}
    NEXTEST_FIFO = cargo_knob("nextest", "FIFO")

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([stubbed("test", *TEST_ALL)])

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="executor-signals-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.addCleanup(kill_strays, str(self.scratch))

    def blocked(self, label: str, fifo_knob: str = NEXTEST_FIFO, **env: str) -> tuple[Launched, Handshake]:
        """verify.py on TEST_ALL, launched and blocked in its nextest step; the blocked stub's handshake."""
        fifo = self.scratch / "step.fifo"
        reader = open_fifo(fifo)
        self.addCleanup(os.close, reader)
        scenario = stubbed(
            label, *TEST_ALL, setup=_slot_events, **{"REIFY_REAPER_GRACE_SECS": "1", fifo_knob: str(fifo), **env}
        )
        launched = launch(scenario, self.scratch)
        self.addCleanup(launched.close)
        return launched, await_handshake(reader, launched, "the nextest step's handshake")

    def end(self, launched: Launched, signum: int, sid: int) -> tuple[int, list[int]]:
        """Send `signum` to verify and wait for it: its returncode, and the members of session `sid` it left,
        which are then killed, with every other stray of the scratch dir."""
        launched.proc.send_signal(signum)
        returncode = launched.proc.wait(timeout=HANG_GUARD_SECS)
        survivors = session_members(sid)
        kill_pids(survivors)
        kill_strays(str(self.scratch))
        return returncode, survivors

    def assert_cleaned_up(self, signum: int):
        launched, stub = self.blocked(f"{signal.Signals(signum).name} while a step blocks")
        self.assertNotEqual(stub.pgid, stub.sid, "premise: timeout made a process group of its own")
        returncode, survivors = self.end(launched, signum, stub.sid)
        outcome = launched.finish()
        self.assertEqual(returncode, self.EXITS[signum], outcome.stderr)
        self.assertEqual(survivors, [], f"the step's session {stub.sid} outlived verify")
        self.assertEqual(len(event_rows(launched.inputs / SLOT_EVENTS, "RELEASE")), 1)
        self.assertTrue(names_generated_config(outcome), outcome.stderr)
        self.assertEqual(generated_configs(launched.root), ())

    def test_term_exits_143(self):
        self.assert_cleaned_up(signal.SIGTERM)

    def test_int_exits_130(self):
        self.assert_cleaned_up(signal.SIGINT)

    def test_hup_exits_129(self):
        self.assert_cleaned_up(signal.SIGHUP)

    def test_a_program_whose_name_holds_a_paren_is_torn_down(self):
        program = self.scratch / "x) 1 2"
        write_program_stub(program, "blocker")
        launched, stub = self.blocked(
            "a program named `x) 1 2` blocks",
            fifo_knob=program_knob("blocker", "FIFO"),
            **{cargo_knob("nextest", "EXEC"): str(program)},
        )
        self.assertEqual(Path("/proc", str(stub.pid), "comm").read_text(encoding="utf-8"), "x) 1 2\n")
        returncode, survivors = self.end(launched, signal.SIGTERM, stub.sid)
        self.assertEqual(returncode, 143, launched.finish().stderr)
        self.assertEqual(survivors, [], f"the step's session {stub.sid} outlived verify")

    def test_a_step_that_ignores_term_is_killed_after_the_grace(self):
        launched, stub = self.blocked(
            "a step that ignores TERM", REIFY_REAPER_GRACE_SECS="0", **{cargo_knob("nextest", "IGNORE_TERM"): "1"}
        )
        self.assertTrue(ignores_term(stub.pid), "premise: the blocked stub ignores TERM")
        returncode, survivors = self.end(launched, signal.SIGTERM, stub.sid)
        self.assertEqual(returncode, 143, launched.finish().stderr)
        self.assertEqual(survivors, [], f"the step's session {stub.sid} outlived verify")

    def test_term_while_the_holder_still_acquires_abandons_it(self):
        lock = self.scratch / "contended.lock"
        with hold_slot(lock):
            launched = launch(
                stubbed(
                    "TERM while the slot is contended",
                    *TEST_ALL,
                    setup=_slot_events,
                    REIFY_TEST_SEMAPHORE_LOCK=str(lock),
                    REIFY_TEST_SEMAPHORE_WAIT="unlimited",
                ),
                self.scratch,
            )
            self.addCleanup(launched.close)
            marker = await_stderr_line(launched, SLOT_STARVATION)
            holder_pid = int(re.search(r"\bpid=([0-9]+)", marker).group(1))
            self.assertIn(b"--hold", Path("/proc", str(holder_pid), "cmdline").read_bytes().split(b"\0"))
            self.assertNotEqual(generated_configs(launched.root), (), "premise: the plan generated a nextest config")
            holder = os.pidfd_open(holder_pid)
            self.addCleanup(os.close, holder)
            launched.proc.send_signal(signal.SIGTERM)
            returncode = launched.proc.wait(timeout=HANG_GUARD_SECS)
            holder_gone = select.select([holder], [], [], 0)[0] == [holder]
        kill_strays(str(self.scratch))
        self.assertEqual(returncode, 143, launched.finish().stderr)
        self.assertTrue(holder_gone, f"the holder {holder_pid} outlived verify")
        self.assertEqual(event_rows(launched.inputs / SLOT_EVENTS, "RELEASE"), [])
        self.assertEqual(generated_configs(launched.root), ())

    def test_term_during_a_held_compile_gate_ends_cpu_admit_too(self):
        launched = launch(
            Scenario(
                "compile-gate held at avg10=99",
                ("compile-gate",),
                env={
                    "DF_VERIFY_ROLE": "task",
                    "REIFY_COMPILE_GATE_DISABLE": None,
                    "REIFY_COMPILE_GATE_MEM_PROC_PATH": "/nonexistent/executor-contract/memory-pressure",
                },
                setup=_cpu_pressure,
            ),
            self.scratch,
        )
        self.addCleanup(launched.close)
        await_stderr_line(launched, PSI_PRESSURE)
        launched.proc.send_signal(signal.SIGTERM)
        returncode = launched.proc.wait(timeout=HANG_GUARD_SECS)
        survivors = strays(str(self.scratch))
        kill_strays(str(self.scratch))
        self.assertEqual(returncode, 143, launched.finish().stderr)
        self.assertEqual(survivors, [], "cpu_admit outlived verify")

    def test_with_the_reaper_disabled_a_step_stays_in_verifys_group(self):
        launched, stub = self.blocked("TERM with the reaper disabled", REIFY_PROC_REAPER_DISABLE="1")
        verify = launched.proc.pid
        step = child_of(verify, stub.pid)
        self.assertEqual(os.getpgid(step), os.getpgid(verify))
        returncode, _ = self.end(launched, signal.SIGTERM, verify)
        self.assertEqual(returncode, 143, launched.finish().stderr)


def _lines(path: Path) -> tuple[str, ...]:
    return tuple(path.read_text(encoding="utf-8").splitlines()) if path.exists() else ()


@dataclass(frozen=True)
class Records:
    """What a run recorded, read before its scratch dir is deleted."""

    sweep: tuple[str, ...]
    runs: tuple[dict, ...]
    stub_env: tuple[str, ...]
    journals: tuple[str, ...]
    main_checkout_ledger: bool


def _records(side) -> Records:
    return Records(
        sweep=_lines(side.sweep_ledger),
        runs=tuple(json.loads(line) for line in _lines(side.run_ledger)),
        stub_env=_lines(side.stub_env),
        journals=tuple(sorted(path.name for path in (side.root / "tmp").glob(JOURNAL_GLOB))),
        main_checkout_ledger=(side.inputs / MAIN_CHECKOUT / "data" / "verify-logs").exists(),
    )


def _blocked_ledger(inputs: Path):
    """REIFY_VERIFY_LEDGER_DIR beneath a regular file, so finalize cannot write."""
    blocker = inputs / "not-a-dir"
    blocker.write_text("", encoding="utf-8")
    return {"REIFY_VERIFY_LEDGER_DIR": str(blocker / "ledger")}


def _main_checkout(inputs: Path):
    """REIFY_VERIFY_LEDGER_DIR unset, the main checkout a scratch dir."""
    main = inputs / MAIN_CHECKOUT
    main.mkdir()
    return {"REIFY_VERIFY_LEDGER_DIR": None, "REIFY_MAIN_CHECKOUT": str(main)}


def _instrumented(label: str, *argv: str, **env: str | None):
    return stubbed(label, *argv, STUB_ENV_NAMES=STEP_ENV_NAMES, **env)


class TestRunRecords(unittest.TestCase):
    """A run's records: a background run's one sweep-ledger line, carrying the run's true exit code (PRD D10;
    §2.4 defect 3), and the task 7424 instrumentation ledger's one record per top-level run."""

    SCENARIOS = {
        "pass": _instrumented("typecheck passes", *TYPECHECK_ALL),
        "fail": _instrumented("cargo check exits 124", *TYPECHECK_ALL, **{cargo_knob("check"): "124"}),
        "nested": _instrumented("a nested run", *TYPECHECK_ALL, REIFY_VERIFY_RUN_ID="outer-id"),
        "unwritable": _instrumented("an unwritable ledger dir", *TYPECHECK_ALL, setup=_blocked_ledger),
        "harness": _instrumented("the default ledger beneath an infra harness", *TYPECHECK_ALL, setup=_main_checkout),
        "background pass": stubbed("background typecheck passes", *TYPECHECK_ALL, **BACKGROUND),
        "background fail": stubbed(
            "background cargo check exits 17", *TYPECHECK_ALL, **BACKGROUND, **{cargo_knob("check"): "17"}
        ),
        "background lane": stubbed(
            "background clippy exits 9 after the node lane started", *LINT_ALL, **BACKGROUND, **{cargo_knob("clippy"): "9"}
        ),
    }

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.SCENARIOS["pass"], cls.SCENARIOS["background pass"], cls.SCENARIOS["background lane"]])
        runs = run_many_py(cls.SCENARIOS.values(), _records)
        cls.runs = dict(zip(cls.SCENARIOS, runs))

    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="executor-records-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.addCleanup(kill_strays, str(self.scratch))

    def outcome(self, name):
        return self.runs[name][0].outcome

    def seen(self, name) -> Records:
        return self.runs[name][1]

    def only(self, items: tuple, what: str, name: str):
        self.assertEqual(len(items), 1, f"{what} [{name}]\n{self.outcome(name).stderr}")
        return items[0]

    def test_a_background_run_appends_one_sweep_line_with_its_exit_code(self):
        for name, status in (("background pass", 0), ("background fail", 17), ("background lane", 9)):
            with self.subTest(scenario=name):
                self.assertEqual(self.outcome(name).returncode, status, self.outcome(name).stderr)
                line = json.loads(self.only(self.seen(name).sweep, "one sweep line", name))
                verdict = "pass" if status == 0 else "fail"
                self.assertEqual((line["verdict"], line["exit_code"], line["role"]), (verdict, status, "background"))

    def test_a_termed_background_run_records_143(self):
        fifo = self.scratch / "check.fifo"
        reader = open_fifo(fifo)
        self.addCleanup(os.close, reader)
        launched = launch(
            stubbed(
                "TERM while background cargo check blocks",
                *TYPECHECK_ALL,
                **BACKGROUND,
                REIFY_REAPER_GRACE_SECS="1",
                **{cargo_knob("check", "FIFO"): str(fifo)},
            ),
            self.scratch,
        )
        self.addCleanup(launched.close)
        stub = await_handshake(reader, launched, "the cargo check step's handshake")
        launched.proc.send_signal(signal.SIGTERM)
        launched.proc.wait(timeout=HANG_GUARD_SECS)
        kill_pids(session_members(stub.sid))
        kill_strays(str(self.scratch))
        outcome = launched.finish()
        self.assertEqual(outcome.returncode, 143, outcome.stderr)
        lines = _lines(launched.root / SWEEP_LEDGER)
        self.assertEqual(len(lines), 1, outcome.stderr)
        self.assertEqual((json.loads(lines[0])["verdict"], json.loads(lines[0])["exit_code"]), ("fail", 143))

    def test_a_run_appends_one_record_its_steps_see_the_id_of(self):
        for name, status in (("pass", 0), ("fail", 124)):
            with self.subTest(scenario=name):
                self.assertEqual(self.outcome(name).returncode, status, self.outcome(name).stderr)
                record = self.only(self.seen(name).runs, "one ledger record", name)
                self.assertEqual((record["exit_code"], record["verdict"]), (status, "pass" if status == 0 else "fail"))
                self.assertRegex(record["run_id"], RUN_ID)
                self.assertIn(f"cargo REIFY_VERIFY_RUN_ID={record['run_id']}", self.seen(name).stub_env)

    def test_a_nested_run_records_nothing(self):
        self.assertEqual(self.outcome("nested").returncode, 0, self.outcome("nested").stderr)
        self.assertEqual(self.seen("nested").runs, ())
        self.assertIn("cargo REIFY_VERIFY_RUN_ID=outer-id", self.seen("nested").stub_env)

    def test_an_unwritable_ledger_keeps_the_exit_code_and_reports_on_stderr(self):
        outcome = self.outcome("unwritable")
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        reported = [line for line in outcome.stderr.splitlines() if line.startswith("verify-ledger.py: ")]
        self.assertEqual(len(reported), 1, outcome.stderr)
        self.assertTrue(reported[0].startswith("verify-ledger.py: finalize: "), reported[0])

    def test_the_default_ledger_refuses_a_run_beneath_an_infra_harness(self):
        harness = subprocess.run(
            ["/usr/bin/python3", str(REPO_ROOT / "scripts" / "verify-ledger.py"), "harness-ancestor",
             "--self-pid", str(os.getpid())],
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_SECS,
        )
        self.assertTrue(harness.stdout.strip(), "premise: this suite runs as an infra harness (python3 tests/infra/test_*.py)")
        self.assertEqual(self.outcome("harness").returncode, 0, self.outcome("harness").stderr)
        self.assertFalse(self.seen("harness").main_checkout_ledger, self.outcome("harness").stderr)

    def test_the_journal_is_removed(self):
        for name in self.SCENARIOS:
            with self.subTest(scenario=name):
                self.assertEqual(self.seen(name).journals, ())


class TestReleaseArtifactAssertion(unittest.TestCase):
    """A merge run whose stubbed release pre-build left no #4624 artifact fails at the BUILTIN asserting it."""

    SCENARIO = stubbed("the #4624 artifact is missing", *MERGE_ALL, DF_VERIFY_ROLE="merge")

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.SCENARIO])

    def test_a_missing_release_artifact_fails_the_run(self):
        outcome = run_py(self.SCENARIO).outcome
        self.assertEqual(outcome.returncode, 1, outcome.stderr)
        self.assertIn("reify-audit", last_line(outcome.stderr))


class TestRecordSeamsAreGates(unittest.TestCase):
    """`--print-gates` lists the two seams the run records run, so verify-pipeline-guard.sh routes an edit to
    either to the full gate (PRD D15)."""

    SEAMS = ("scripts/lib_main_checkout.sh", "scripts/verify-ledger.py")

    def test_print_gates_lists_both_record_seams(self):
        gates = subprocess.run(
            ["/usr/bin/python3", "-I", "-B", "scripts/verify.py", "--print-gates"],
            cwd=REPO_ROOT,
            env=base_env(),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_SECS,
        )
        self.assertEqual(gates.returncode, 0, gates.stderr)
        listed = gates.stdout.splitlines()
        for seam in self.SEAMS:
            with self.subTest(seam=seam):
                self.assertIn(seam, listed)


def _confirm_log(side) -> str:
    return _read(side.confirm_log)


def _failing_cargo_env(inputs: Path):
    """A HOME whose ~/.cargo/env fails when sourced."""
    cargo_env = inputs / "home" / ".cargo" / "env"
    cargo_env.parent.mkdir(parents=True)
    cargo_env.write_text("return 7\n", encoding="utf-8")
    return {"HOME": str(inputs / "home")}


class TestConfirmPurity(unittest.TestCase):
    """--confirm-failed prints the still-failing ids and nothing else; every step and diagnostic reaches only
    its private log, and a step's failure is a result, never the end of the run (PRD D10 Confirm, §5 B6 K1)."""

    MERGED = {
        "confirmed": stubbed("two of three recorded ids still fail", *CONFIRM_DEBUG, **OFFLINE, setup=confirm_state()),
        # A report path with no slash sits at the repo root; the confirm's scratch dir goes beside it.
        "confirmed, slash-less report": stubbed(
            "two of three recorded ids still fail, the report named with no slash",
            *CONFIRM_DEBUG,
            **OFFLINE,
            REIFY_VERIFY_CONFIRM_JUNIT="reify-confirm.xml",
            setup=confirm_state(),
        ),
        "confirmed in release": stubbed(
            "two of three recorded release ids still fail", *CONFIRM_RELEASE, **OFFLINE,
            setup=confirm_state(profile="release"),
        ),
        "no manifest": stubbed("nothing recorded", *CONFIRM_DEBUG, **OFFLINE, setup=confirm_state(manifest=None)),
        "generator refuses": stubbed(
            "--test-threads above the derived pool",
            *CONFIRM_DEBUG,
            "--test-threads=3",
            **OFFLINE,
            REIFY_NEXTEST_TEST_THREADS="2",
            setup=confirm_state(),
        ),
        "cargo env fails": stubbed("~/.cargo/env fails", *CONFIRM_DEBUG, **OFFLINE, setup=_failing_cargo_env),
    }
    TREE_DRIFT = stubbed(
        "a sidecar recorded for another tree", *CONFIRM_DEBUG, **OFFLINE, setup=confirm_state(tree_oid=OTHER_TREE)
    )
    # The merge role forces --profile both, which would widen each leg's one-profile rerun.
    MERGE_ROLE = stubbed(
        "a debug recording confirmed under the merge role", *CONFIRM_DEBUG, DF_VERIFY_ROLE="merge",
        setup=confirm_state(),
    )

    @classmethod
    def setUpClass(cls):
        runs = run_many_py(cls.MERGED.values(), _confirm_log, merged=True)
        cls.runs = dict(zip(cls.MERGED, runs))
        cls.tree_drift, cls.merge_role = run_many_py([cls.TREE_DRIFT, cls.MERGE_ROLE], _confirm_log)

    def merged(self, name) -> tuple[int, str]:
        outcome = self.runs[name][0].outcome
        return outcome.returncode, outcome.stdout

    def log(self, name) -> str:
        return self.runs[name][1]

    def test_only_the_still_failing_ids_are_printed_each_debug_id_naming_its_profile(self):
        returncode, output = self.merged("confirmed")
        expected = "".join(f"{name}{DEBUG_ID_SUFFIX}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((returncode, output), (100, expected), self.log("confirmed"))

    def test_a_slash_less_report_path_still_answers(self):
        """Reproduces defect finding:fk-b2717f17bfa4: the scratch dir was the report path itself."""
        returncode, output = self.merged("confirmed, slash-less report")
        expected = "".join(f"{name}{DEBUG_ID_SUFFIX}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((returncode, output), (100, expected), self.log("confirmed, slash-less report"))

    def test_a_release_id_is_printed_bare(self):
        returncode, output = self.merged("confirmed in release")
        expected = "".join(f"{name}\n" for name in sorted(STILL_FAILING))
        self.assertEqual((returncode, output), (100, expected), self.log("confirmed in release"))

    def test_the_log_holds_the_steps_output_and_no_echo(self):
        lines = self.log("confirmed").splitlines()
        self.assertIn(CONFIRM_SUMMARY, lines)
        self.assertEqual([line for line in lines if line.startswith("verify.sh: +")], [])

    def test_tree_drift_refuses_on_stderr_alone(self):
        outcome = self.tree_drift[0].outcome
        self.assertEqual(outcome.returncode, 64, self.tree_drift[1])
        self.assertEqual(outcome.stdout, "")
        self.assertEqual(
            outcome.stderr,
            "verify.sh: ERROR — confirm refused: tree drift — the debug manifest was recorded against tree "
            f"{OTHER_TREE}, but HEAD's tree is now {head_tree()}\n",
        )

    def test_a_role_forcing_both_profiles_is_refused_before_any_rerun(self):
        outcome, log = self.merge_role
        self.assertEqual(outcome.outcome.returncode, 64, outcome.outcome.stderr)
        self.assertEqual(outcome.outcome.stdout, "")
        lines = outcome.outcome.stderr.splitlines()
        self.assertEqual(len(lines), 1, outcome.outcome.stderr)
        self.assertTrue(
            lines[0].startswith("verify.sh: ERROR — --confirm-failed is refused under DF_VERIFY_ROLE=merge: "),
            lines[0],
        )
        self.assertEqual(log, "", "the refusal precedes the private log, so nothing was rerun")

    def test_no_manifest_and_no_detect_record_refuses(self):
        returncode, output = self.merged("no manifest")
        self.assertEqual(returncode, 64, self.log("no manifest"))
        lines = output.splitlines()
        self.assertEqual(len(lines), 1, output)
        self.assertTrue(lines[0].startswith("verify.sh: ERROR — confirm refused: "), lines[0])

    def test_a_generator_refusal_refuses_with_no_report(self):
        returncode, output = self.merged("generator refuses")
        self.assertEqual(returncode, 64, self.log("generator refuses"))
        self.assertEqual(
            output,
            "verify.sh: ERROR — confirm refused: no report — the debug subset pass produced no JUnit report at "
            f"<scratch>/{CONFIRM_JUNIT} (see <scratch>/{CONFIRM_LOG})\n",
        )
        refusals = [line for line in self.log("generator refuses").splitlines() if line.startswith("gen-nextest-config.sh: ERROR")]
        self.assertEqual(len(refusals), 1, self.log("generator refuses"))

    def test_a_failing_env_seam_exits_1_with_its_line_in_the_log_alone(self):
        self.assertEqual(self.merged("cargo env fails"), (1, ""), self.log("cargo env fails"))
        errors = [line for line in self.log("cargo env fails").splitlines() if line.startswith("verify.sh: ERROR — ")]
        self.assertEqual(len(errors), 1, self.log("cargo env fails"))
        self.assertIn("$HOME/.cargo/env", errors[0])
        self.assertNotIn("internal", errors[0])


@dataclass(frozen=True)
class RecordingSeen:
    """What a confirm or recording run left, read before its scratch dir is deleted."""

    log: tuple[str, ...]
    release_manifest: tuple[str, ...]


def _recording_seen(side) -> RecordingSeen:
    return RecordingSeen(_lines(side.confirm_log), _lines(side.confirm_manifest("release")))


class TestConfirmRecording(unittest.TestCase):
    """An offline run records the ids still failing in its confirm manifest, and a confirm run's knob warning
    reaches its log alone (PRD D10 Confirm, D8)."""

    RECORDING = stubbed(
        "an offline recording run whose nextest exits 100", *TEST_ALL, **OFFLINE, setup=nextest_reports_two_failures
    )
    BAD_TIMEOUT = stubbed(
        "a malformed REIFY_VERIFY_TEST_TIMEOUT", *CONFIRM_DEBUG, **OFFLINE, REIFY_VERIFY_TEST_TIMEOUT="soon",
        setup=confirm_state(),
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        apply_overlay([cls.RECORDING])
        cls.recording, cls.bad_timeout = run_many_py([cls.RECORDING, cls.BAD_TIMEOUT], _recording_seen)

    def test_a_recording_run_writes_the_still_failing_ids(self):
        """Defect 2's fix (#10313): the recorder sees nextest's own exit status."""
        side, seen = self.recording
        self.assertEqual(side.outcome.returncode, 100, side.outcome.stderr)
        self.assertEqual(sorted(seen.release_manifest), sorted(STILL_FAILING))

    def test_a_knob_warning_reaches_only_the_log(self):
        side, seen = self.bad_timeout
        self.assertNotIn(TIMEOUT_WARNING, side.outcome.stderr.splitlines())
        self.assertIn(TIMEOUT_WARNING, seen.log)


def _red_debug_pass(inputs: Path):
    """The debug pass reds and the release pass passes; slot events and the attempt sidecar land in `inputs`."""
    return {**nextest_reports_red_in("debug")(inputs), **_slot_events(inputs), **_attempt_sidecar(inputs)}


@dataclass(frozen=True)
class BuildSeen:
    """A test run's ledger record and stub log, read before its scratch dir is deleted."""

    runs: tuple[dict, ...]
    stub_log: str

    def step(self, phase: str) -> dict:
        (run,) = self.runs
        (step,) = [step for step in run["steps"] if step["phase"] == phase]
        return step

    def phases(self) -> list[str]:
        (run,) = self.runs
        return [step["phase"] for step in run["steps"]]


def _build_seen(side) -> BuildSeen:
    return BuildSeen(
        runs=tuple(json.loads(line) for line in _lines(side.run_ledger)),
        stub_log=_read(side.root / "stub.log"),
    )


class TestDebugBuildStep(unittest.TestCase):
    """The debug pass's build is its own step in the run's ledger record, ahead of its listing and run: a cargo
    step with its own sccache and concurrency snapshots and no JUnit split, whose failure ends a fail-fast run
    before the debug pass's listing and run begin, and is deferred by a role that does not fail fast, whose
    passes then still run (task 12901, plan.DEFERRING_COMMANDS; split into naming, build, listing and run by
    task 12926)."""

    MERGE = {"DF_VERIFY_ROLE": "merge"}
    PASS = stubbed("a merge test run", *TEST_ALL, **MERGE, setup=_attempt_sidecar)
    BUILD_KILLED = stubbed(
        "a merge test run whose debug build exits 124",
        *TEST_ALL,
        **MERGE,
        setup=combined(_attempt_sidecar, build_reds_in("debug", 124)),
    )
    OFFLINE_BUILD_RED = stubbed(
        "an offline test run whose debug build exits 101 and whose passes are green",
        *TEST_ALL,
        **OFFLINE,
        setup=combined(nextest_reports(ALL_PASS_JUNIT, 0), build_reds_in("debug", 101)),
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay([cls.PASS, cls.OFFLINE_BUILD_RED])
        cls.passed, cls.killed, cls.deferred = run_many_py(
            [cls.PASS, cls.BUILD_KILLED, cls.OFFLINE_BUILD_RED], _build_seen
        )

    def test_the_build_step_precedes_the_debug_pass(self):
        side, seen = self.passed
        self.assertEqual(side.outcome.returncode, 0, side.outcome.stderr)
        phases = seen.phases()
        self.assertEqual(phases.count("debug_nextest_build"), 1, phases)
        self.assertEqual(phases.count("debug_nextest_list"), 1, phases)
        build, listing, run = (phases.index(p) for p in ("debug_nextest_build", "debug_nextest_list", "debug_nextest"))
        self.assertLess(build, listing, phases)
        self.assertEqual(
            phases[listing + 1 : run], ["bookkeeping", "bookkeeping"],
            "only the describe open and the open call sit between them",
        )
        log = seen.stub_log.splitlines()
        debug_build = nextest_builds(log)[0]
        self.assertEqual(pass_of(debug_build), "debug", debug_build)
        self.assertIn(" -- --workspace ", debug_build)
        self.assertLess(log.index(debug_build), log.index(nextest_listings(log)[0]), log)
        self.assertLess(log.index(nextest_listings(log)[0]), log.index(nextest_test_runs(log)[0]), log)
        self.assertTrue(
            nextest_test_runs(log)[0].startswith(
                f"{NEXTEST_CALL}--binaries-metadata target/reify-verify/debug/binaries.json "
            ),
            log,
        )

    def test_the_build_step_takes_its_own_snapshots_and_no_junit_split(self):
        _, seen = self.passed
        build, run = seen.step("debug_nextest_build"), seen.step("debug_nextest")
        self.assertEqual(build["rc"], 0, build)
        self.assertIsNotNone(build["began_at"], build)
        self.assertEqual(set(build.get("sccache") or {}), {"before", "after"}, build)
        self.assertEqual(set(build.get("concurrency") or {}), {"before", "after"}, build)
        self.assertNotIn("nextest", build)
        self.assertIn("nextest", run, "premise: the debug pass's record carries its JUnit split")

    def test_a_killed_build_fails_the_run_before_the_debug_pass_begins(self):
        side, seen = self.killed
        self.assertEqual(side.outcome.returncode, 124, side.outcome.stderr)
        self.assertEqual(seen.step("debug_nextest_build")["rc"], 124)
        for phase in ("debug_nextest_list", "debug_nextest"):
            with self.subTest(phase=phase):
                self.assertIsNone(seen.step(phase)["began_at"])
        self.assertEqual(nextest_listings(seen.stub_log.splitlines()), (), seen.stub_log)
        last = last_line(side.outcome.stderr)
        self.assertTrue(last.startswith("verify.sh: FAILED (exit 124): "), last)
        self.assertIn(f"python3 -I -B {NEXTEST_BUILD_CALL}--programs target/reify-verify/debug/programs.txt ", last)
        self.assertIn(" -- --workspace ", last)

    def test_a_deferred_red_build_still_runs_both_passes(self):
        _, seen = self.deferred
        self.assertEqual(seen.step("debug_nextest_build")["rc"], 101, seen.runs)
        for phase in ("debug_nextest_list", "debug_nextest", "release_nextest_build", "release_nextest"):
            with self.subTest(phase=phase):
                self.assertIsNotNone(seen.step(phase)["began_at"], seen.runs)
        runs = nextest_test_runs(seen.stub_log.splitlines())
        self.assertEqual([pass_of(run) for run in runs], ["debug", "release"], seen.stub_log)

    def test_a_deferred_red_build_is_the_runs_status_and_its_one_failed_line(self):
        side, _ = self.deferred
        self.assertEqual(side.outcome.returncode, 101, side.outcome.stderr)
        self.assertNotIn("verify.sh: all checks passed", side.outcome.stderr)
        (failed,) = failed_lines(side.outcome)
        self.assertTrue(failed.startswith("verify.sh: FAILED (exit 101): "), failed)
        self.assertIn(f"python3 -I -B {NEXTEST_BUILD_CALL}", failed)
        self.assertEqual(pass_of(failed), "debug", failed)


@dataclass(frozen=True)
class DeferredSeen:
    """What a run whose debug pass reds left, read before its scratch dir is deleted; a manifest
    the run never wrote is None."""

    stub_log: str
    debug_manifest: tuple[str, ...] | None
    release_manifest: tuple[str, ...] | None
    acquired: tuple[int, ...]
    released: tuple[int, ...]
    runs: tuple[dict, ...]

    @property
    def nextest_runs(self) -> tuple[str, ...]:
        """The stub log's `cargo nextest run` calls, every one running tests; a pass's build and listing run none."""
        return nextest_test_runs(self.stub_log.splitlines())

    def phases_begun(self) -> list[str]:
        """The phase of each step the run's one ledger record says began, in plan order."""
        (run,) = self.runs
        return [step["phase"] for step in run["steps"] if step["began_at"] is not None]


def _written(path: Path) -> tuple[str, ...] | None:
    return _lines(path) if path.exists() else None


def _deferred_seen(side) -> DeferredSeen:
    events = side.inputs / SLOT_EVENTS
    return DeferredSeen(
        stub_log=_read(side.root / "stub.log"),
        debug_manifest=_written(side.confirm_manifest("debug")),
        release_manifest=_written(side.confirm_manifest("release")),
        acquired=tuple(event_rows(events, "ACQUIRE")),
        released=tuple(event_rows(events, "RELEASE")),
        runs=tuple(json.loads(line) for line in _lines(side.run_ledger)),
    )


class TestDeferredRedPass(unittest.TestCase):
    """A role that does not fail fast holds a red test pass and runs on through every later step; only a step
    that does not defer ends the run early when it fails, and the run's status is its first failure's. A
    fail-fast role stops at the red pass. Either way the run's cleanup lets the slot go (PRD D10, tasks 10837,
    12235)."""

    BOTH = ("test", "--scope", "all", "--profile", "both")
    OFFLINE_RUN = stubbed("an offline run whose debug pass reds", *BOTH, **OFFLINE, setup=_red_debug_pass)
    OFFLINE_LATE_RED = stubbed(
        "an offline run whose debug pass and freshness check red",
        *BOTH,
        **OFFLINE,
        setup=combined(_red_debug_pass, freshness_check_fails),
    )
    MERGE_RUN = stubbed("a merge run whose debug pass reds", *BOTH, DF_VERIFY_ROLE="merge", setup=_red_debug_pass)

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay([cls.OFFLINE_RUN, cls.OFFLINE_LATE_RED, cls.MERGE_RUN])
        cls.merge_phases = [step["phase"] for step in plan_steps(json_plan(cls.MERGE_RUN))]
        cls.offline, cls.late_red, cls.merge = run_many_py(
            [cls.OFFLINE_RUN, cls.OFFLINE_LATE_RED, cls.MERGE_RUN], _deferred_seen
        )

    def test_the_run_exits_with_the_red_pass_status(self):
        outcome = self.offline[0].outcome
        self.assertEqual(outcome.returncode, 100, outcome.stderr)
        self.assertNotIn("verify.sh: all checks passed", outcome.stderr)

    def test_both_passes_run_debug_first(self):
        seen = self.offline[1]
        self.assertEqual([pass_of(run) for run in seen.nextest_runs], ["debug", "release"], seen.stub_log)

    def test_one_failed_line_names_the_debug_pass(self):
        outcome = self.offline[0].outcome
        echoes = [
            line.removeprefix("verify.sh: + ")
            for line in outcome.stderr.splitlines()
            if line.startswith("verify.sh: + ") and "cargo nextest run " in line
        ]
        self.assertEqual(pass_of(echoes[0]), "debug", "premise: the first pass echoed is the debug pass")
        self.assertEqual(failed_lines(outcome), [f"verify.sh: FAILED (exit 100): {echoes[0]}"], outcome.stderr)

    def test_both_passes_record_on_the_same_run(self):
        seen = self.offline[1]
        self.assertEqual(sorted(seen.debug_manifest or ()), sorted(STILL_FAILING))
        self.assertEqual(seen.release_manifest, ())

    def test_the_steps_after_the_passes_still_begin(self):
        begun = self.offline[1].phases_begun()
        self.assertEqual(begun[-3:], ["release_nextest", "test_slot_release", "postflight"], self.offline[1].runs)

    def test_the_run_cleanup_lets_the_slot_go(self):
        seen = self.offline[1]
        self.assertEqual(len(seen.acquired), 1, seen)
        self.assertEqual(seen.released, seen.acquired)

    def test_the_step_after_the_region_runs(self):
        self.assertIn(LAST_STEP_TOOL, self.offline[1].stub_log)

    def test_a_later_red_ends_the_run_with_the_held_status(self):
        outcome = self.late_red[0].outcome
        self.assertEqual(outcome.returncode, 100, outcome.stderr)
        self.assertNotIn("verify.sh: all checks passed", outcome.stderr)

    def test_a_later_red_prints_its_own_failed_line_after_the_held_one(self):
        outcome = self.late_red[0].outcome
        failed = failed_lines(outcome)
        self.assertEqual(len(failed), 2, outcome.stderr)
        held, late = failed
        self.assertTrue(held.startswith("verify.sh: FAILED (exit 100): "), held)
        self.assertIn("cargo nextest run ", held)
        self.assertEqual(pass_of(held), "debug", held)
        self.assertTrue(late.startswith("verify.sh: FAILED (exit 1): "), late)
        self.assertTrue(late.endswith(LAST_STEP_TOOL), late)

    def test_a_fail_fast_role_stops_at_the_red_pass(self):
        self.assertIn("release_nextest", self.merge_phases, "premise: the merge plan runs a release pass")
        side, seen = self.merge
        self.assertEqual(side.outcome.returncode, 100, side.outcome.stderr)
        self.assertEqual([pass_of(run) for run in seen.nextest_runs], ["debug"], seen.stub_log)
        self.assertEqual(len(failed_lines(side.outcome)), 1, side.outcome.stderr)
        self.assertEqual(seen.released, seen.acquired)


PASS_LINE_KINDS = (
    ("naming", f"{NAMING_SCRIPT} "), ("describe-begin", f"{DESCRIBE_SCRIPT} begin "), ("build", NEXTEST_BUILD_CALL),
    ("listing", "cargo nextest list "), ("describe-open", f"{DESCRIBE_SCRIPT} open "), ("run", NEXTEST_CALL),
)
# The kinds of one pass's lines, in the order a pass calls them.
PASS_KINDS = [kind for kind, _ in PASS_LINE_KINDS]


def _pass_lines(stub_log: str, root: Path) -> tuple[tuple[str, str, str], ...]:
    """Each naming, describe, build, listing and run line of the stub log, in call order, as (kind, pass, line); the
    line normalised under the side's `root`, so two runs' generated config paths compare equal."""
    found = []
    for line in stub_log.splitlines():
        for kind, prefix in PASS_LINE_KINDS:
            if line.startswith(prefix):
                found.append((kind, pass_of(line), normalise_text(line, root)))
    return tuple(found)


@dataclass(frozen=True)
class PassLinesSeen:
    """A run's pass lines (_pass_lines) and ledger record, read before its scratch dir is deleted."""

    lines: tuple[tuple[str, str, str], ...]
    runs: tuple[dict, ...]

    def of(self, pass_name: str) -> dict[str, str]:
        """The pass's lines by kind; a kind the run called twice for that pass is refused."""
        lines = [(kind, line) for kind, name, line in self.lines if name == pass_name]
        kinds = [kind for kind, _ in lines]
        assert len(kinds) == len(set(kinds)), lines
        return dict(lines)

    def kinds(self, pass_name: str) -> list[str]:
        return [kind for kind, name, _ in self.lines if name == pass_name]

    def step(self, phase: str) -> dict:
        (run,) = self.runs
        (step,) = [step for step in run["steps"] if step["phase"] == phase]
        return step


def _pass_lines_seen(side) -> PassLinesSeen:
    return PassLinesSeen(
        lines=_pass_lines(_read(side.root / "stub.log"), side.root),
        runs=tuple(json.loads(line) for line in _lines(side.run_ledger)) if side.run_ledger.exists() else (),
    )


def _ids_expression(line: str) -> list[str]:
    """The ids of a line's `test(=<id>)` filter terms, in order."""
    return re.findall(r"test\(=([^)]*)\)", line)


class TestConfirmAndRetryRunTheWholePass(unittest.TestCase):
    """A confirm reruns its profile's whole pass, in order: naming, describe begin, build, listing, describe
    open, run, without the test-unit cache's two calls, which no render carries out. A failed_only retry rebuilds the programs its first attempt built: only its listing and run
    carry the ids, and it describes them as its first attempt did. On a role that does
    not fail fast, a pass whose build fails still starts its listing and run, which fail on the binaries
    metadata the failed build left absent, and the run's status is the build's (task 12926)."""

    OFFLINE_PLAN = stubbed("the offline debug test plan", "test", "--profile", "debug", **OFFLINE)
    CONFIRMED = stubbed("two of three recorded ids still fail", *CONFIRM_DEBUG, **OFFLINE, setup=confirm_state())
    FIRST = stubbed("a merge first attempt", *TEST_ALL, DF_VERIFY_ROLE="merge", setup=_attempt_sidecar)
    RETRY = stubbed("a failed_only retry", *TEST_ALL, DF_VERIFY_ROLE="merge", setup=_eligible_retry)
    BUILD_RED = stubbed(
        "an offline test run whose debug build exits 101",
        *TEST_ALL,
        **OFFLINE,
        setup=builds_feed_their_passes("debug", BUILD_FAILED),
    )

    @classmethod
    def setUpClass(cls):
        clone = the_clone()
        cls.addClassCleanup(clone.reset)
        plant_release_artifacts(clone)
        apply_overlay([cls.OFFLINE_PLAN, cls.FIRST, cls.RETRY, cls.BUILD_RED])
        cls.confirmed, cls.first, cls.retry, cls.build_red = run_many_py(
            [cls.CONFIRMED, cls.FIRST, cls.RETRY, cls.BUILD_RED], _pass_lines_seen
        )

    def test_a_confirm_names_builds_lists_and_runs_its_pass_in_order(self):
        side, seen = self.confirmed
        self.assertEqual(side.outcome.returncode, 100, side.outcome.stderr)
        self.assertEqual(seen.kinds("debug"), PASS_KINDS, seen.lines)
        self.assertEqual(
            [name for _, name, _ in seen.lines], ["debug"] * len(PASS_KINDS), "the confirm reruns its profile alone"
        )

    def test_a_confirm_narrows_its_listing_and_run_to_the_recorded_ids(self):
        _, seen = self.confirmed
        lines = seen.of("debug")
        for kind in ("listing", "run"):
            with self.subTest(kind=kind):
                self.assertEqual(sorted(_ids_expression(lines.get(kind, ""))), sorted(RECORDED), lines)
        for kind in ("naming", "describe-begin", "build", "describe-open"):
            with self.subTest(kind=kind):
                self.assertIn(kind, lines, "premise: the confirm ran it")
                self.assertEqual(_ids_expression(lines[kind]), [], lines)
                self.assertNotIn(" -E ", lines[kind], lines)

    def test_a_retry_rebuilds_the_first_attempts_programs(self):
        (first, first_seen), (retry, retry_seen) = self.first, self.retry
        self.assertEqual((first.outcome.returncode, retry.outcome.returncode), (0, 0), retry.outcome.stderr)
        first_lines, retry_lines = first_seen.of("debug"), retry_seen.of("debug")
        self.assertEqual(set(retry_lines), set(PASS_KINDS), retry_seen.lines)
        for kind in ("naming", "describe-begin", "build", "describe-open"):
            with self.subTest(kind=kind):
                self.assertEqual(retry_lines[kind], first_lines[kind])
        for kind in ("listing", "run"):
            with self.subTest(kind=kind):
                self.assertEqual(_ids_expression(first_lines[kind]), [], "premise: the first attempt is not narrowed")
                self.assertEqual(_ids_expression(retry_lines[kind]), ["reify_doc::tests::alpha"], retry_lines[kind])

    def test_a_failed_build_still_starts_its_listing_and_run_which_fail_on_its_absent_metadata(self):
        side, seen = self.build_red
        self.assertEqual(seen.kinds("debug"), PASS_KINDS, seen.lines)
        self.assertEqual(seen.step("debug_nextest_build")["rc"], BUILD_FAILED, seen.runs)
        for phase in ("debug_nextest_list", "debug_nextest"):
            with self.subTest(phase=phase):
                self.assertIsNotNone(seen.step(phase)["began_at"], seen.runs)
                self.assertEqual(seen.step(phase)["rc"], 1, seen.runs)
        for phase in ("release_nextest_build", "release_nextest_list", "release_nextest"):
            with self.subTest(phase=phase):
                self.assertEqual(seen.step(phase)["rc"], 0, "the green pass read its own build")

    def test_a_failed_build_is_the_runs_status_and_its_first_failed_line(self):
        side, _ = self.build_red
        self.assertEqual(side.outcome.returncode, BUILD_FAILED, side.outcome.stderr)
        failed = failed_lines(side.outcome)
        self.assertEqual(len(failed), 3, side.outcome.stderr)
        build, listing, run = failed
        self.assertTrue(build.startswith(f"{FAILED_PREFIX}(exit {BUILD_FAILED}): "), build)
        self.assertIn(NEXTEST_BUILD_CALL, build)
        self.assertIn("cargo nextest list ", listing)
        self.assertIn("cargo nextest run ", run)
        self.assertEqual({pass_of(line) for line in failed}, {"debug"}, failed)


if __name__ == "__main__":
    unittest.main(verbosity=2)
