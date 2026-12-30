#!/usr/bin/env python3
"""
test_run_with_occt_units.py — .cargo/run-with-occt.sh, the cargo target runner,
under dark-factory's test-unit cache (task 12929, skip-unchanged-tests β2; PRD
docs/prds/v0_6/skip-unchanged-tests.md, "One prefix").

Each case runs the runner itself, by absolute path as cargo does, with a
hand-made environment, the stand-in client of units_client_stand_in.py and, as
the test, a child that writes down its argv and environment and exits as told.
tests/infra/test_test_programs_build.py runs the same prefix under a real
nextest.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_with_occt_units.sh.
"""

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))

from units_client_stand_in import CLIENT_VARIABLE, SESSION_VARIABLES, StandIn  # noqa: E402

RUNNER = REPO_ROOT / ".cargo" / "run-with-occt.sh"
POLICY = "/checkout with a space/verify-units.toml"
NEXTEST = {
    "NEXTEST_ATTEMPT_ID": "run-id:reify-core::units$grid::snaps#1",
    "NEXTEST_BINARY_ID": "reify-core::units",
    "NEXTEST_TEST_NAME": "grid::snaps",
    "NEXTEST_ATTEMPT": "1",
}
HANDED = {
    "REIFY_TEST_UNITS_PASS": "debug",
    "REIFY_TEST_UNITS_LIMIT_SECS": "1200",
    "REIFY_TEST_UNITS_POLICY": POLICY,
}
ARGS = ("--exact", "grid::snaps", "a word", "", "--", "$HOME")
# Loader dirs that hold nothing, so the runner adds nothing to the test's environment.
NO_LOADER_DIRS = {
    "REIFY_NATIVE_LD_SNAP_DIR": "/nonexistent/snap",
    "REIFY_NATIVE_LD_DEPS_DIR": "/nonexistent/deps",
    "REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS": "/nonexistent/system",
}

CHILD = """
import json, sys
seen, status = sys.argv[1:3]
with open("/proc/self/environ", "rb") as handle:
    pairs = [entry.split(b"=", 1) for entry in handle.read().split(b"\\0") if b"=" in entry]
with open(seen, "a", encoding="utf-8") as handle:
    handle.write(json.dumps({"argv": sys.argv[3:], "env": {k.decode(): v.decode() for k, v in pairs}}) + "\\n")
sys.exit(int(status))
"""


@dataclass(frozen=True)
class Ran:
    """One run of the runner: its status and stderr, and what each start of the test saw."""

    status: int
    stderr: str
    tests: tuple[dict, ...]


class RunnerCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="run-with-occt-units-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.stand_in = StandIn(self.scratch / "units")
        self.child = self.scratch / "child.py"
        self.child.write_text(CHILD, encoding="utf-8")
        self.seen = self.scratch / "seen.jsonl"

    def env(self, *groups, without=()):
        """A small environment, the loader knobs and `groups` added in order, less the names in `without`."""
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.scratch), "LC_ALL": "C.UTF-8", "OTHER": "kept"}
        for group in (NO_LOADER_DIRS, *groups):
            env.update(group)
        return {name: value for name, value in env.items() if name not in without}

    def child_argv(self, status=0):
        return [sys.executable, "-IB", str(self.child), str(self.seen), str(status), *ARGS]

    def run_runner(self, env, *, status=0, runner=RUNNER):
        self.seen.unlink(missing_ok=True)
        proc = subprocess.run(
            [str(runner), *self.child_argv(status)], env=env, cwd=self.scratch, stdin=subprocess.DEVNULL,
            capture_output=True, text=True,
        )
        lines = self.seen.read_text(encoding="utf-8").splitlines() if self.seen.exists() else []
        return Ran(proc.returncode, proc.stderr, tuple(json.loads(line) for line in lines))

    def assert_test_ran_once(self, ran, *, unseen=()):
        self.assertEqual(len(ran.tests), 1, ran.stderr)
        self.assertEqual(tuple(ran.tests[0]["argv"]), ARGS)
        for name in unseen:
            self.assertNotIn(name, ran.tests[0]["env"])


class TestPrefix(RunnerCase):
    """nextest is running a test, a session is set and verify handed over the pass: the client starts the test."""

    def one_run_call(self, *groups, without=()):
        ran = self.run_runner(self.env(NEXTEST, self.stand_in.env, HANDED, *groups, without=without))
        self.assertEqual(ran.status, 0, ran.stderr)
        self.assert_test_ran_once(ran, unseen=(*SESSION_VARIABLES, *HANDED))
        calls = self.stand_in.calls()
        self.assertEqual([call.name for call in calls], ["run"])
        return calls[0]

    def test_the_client_gets_the_unit_the_attempt_the_policy_the_limit_and_the_argv_verbatim(self):
        self.assertEqual(
            self.one_run_call().argv,
            (
                "run", "--class", "rust", "--unit", "reify-core::units@debug$grid::snaps", "--attempt", "1",
                "--policy", POLICY, "--limit", "1200", "--", *self.child_argv(),
            ),
        )

    def test_the_pass_is_part_of_the_unit(self):
        call = self.one_run_call({"REIFY_TEST_UNITS_PASS": "debug+gui"})
        self.assertEqual(call.value("--unit"), "reify-core::units@debug+gui$grid::snaps")

    def test_a_retry_carries_its_attempt_number(self):
        self.assertEqual(self.one_run_call({"NEXTEST_ATTEMPT": "2"}).value("--attempt"), "2")

    def test_no_limit_handed_over_gives_no_limit_word(self):
        for env in ({"REIFY_TEST_UNITS_LIMIT_SECS": ""}, None):
            with self.subTest(limit=env):
                call = self.one_run_call(env or {}, without=() if env else ("REIFY_TEST_UNITS_LIMIT_SECS",))
                self.assertNotIn("--limit", call.argv)
                (self.stand_in.session / "calls.jsonl").unlink()

    def test_the_client_itself_does_not_see_the_hand_over(self):
        """What the client sees is the unit's recorded command, so a name of reify's would be part of it."""
        call = self.one_run_call()
        for name in HANDED:
            self.assertNotIn(name, call.env)

    def test_a_started_clients_status_is_the_runners_and_the_test_is_not_started_for_it(self):
        for status in (1, 101, 126, 127):
            with self.subTest(status=status):
                self.stand_in.refuses_to_run(status)
                ran = self.run_runner(self.env(NEXTEST, self.stand_in.env, HANDED))
                self.assertEqual((ran.status, ran.tests), (status, ()))

    def test_the_tests_status_comes_back_through_the_client(self):
        self.assertEqual(self.run_runner(self.env(NEXTEST, self.stand_in.env, HANDED), status=7).status, 7)


class TestNoPrefix(RunnerCase):
    """No call is made, and the test's environment is what the runner gave it before there was a cache."""

    def assert_untouched(self, env):
        ran = self.run_runner(env, status=7)
        self.assertEqual(ran.status, 7, ran.stderr)
        self.assert_test_ran_once(ran)
        self.assertEqual(self.stand_in.calls(), ())
        # bash adds these three to any child of a script; LD_LIBRARY_PATH is the loader lib's own export.
        seen = {k: v for k, v in ran.tests[0]["env"].items() if k not in ("PWD", "SHLVL", "_", "LD_LIBRARY_PATH")}
        self.assertEqual(seen, env)

    def test_a_listing_or_cargo_run_is_not_prefixed(self):
        """nextest sets NEXTEST_ATTEMPT_ID only when it runs a test."""
        self.assert_untouched(self.env(NEXTEST, self.stand_in.env, HANDED, without=("NEXTEST_ATTEMPT_ID",)))

    def test_no_session_is_not_prefixed(self):
        self.assert_untouched(self.env(NEXTEST))
        self.assert_untouched(self.env(NEXTEST, HANDED))
        self.assert_untouched(self.env(NEXTEST, {CLIENT_VARIABLE: ""}, HANDED))

    def test_a_nextest_no_verify_step_started_is_not_prefixed(self):
        """A nextest inside a test, or one run by hand, holds the session at most, never the pass."""
        self.assert_untouched(self.env(NEXTEST, self.stand_in.env))


class TestClientThatCannotStart(RunnerCase):
    """The runner starts the test itself, once, and its status is the test's."""

    def assert_runs_the_test_itself(self, client):
        for status in (0, 7):
            with self.subTest(client=client, status=status):
                env = self.env(NEXTEST, self.stand_in.env, HANDED, {CLIENT_VARIABLE: str(client)})
                ran = self.run_runner(env, status=status)
                self.assertEqual(ran.status, status, ran.stderr)
                self.assert_test_ran_once(ran, unseen=(*SESSION_VARIABLES, *HANDED))
        self.assertEqual(self.stand_in.calls(), ())

    def test_a_missing_client(self):
        self.assert_runs_the_test_itself(self.scratch / "nowhere")

    def test_a_client_that_is_not_executable(self):
        self.stand_in.client.chmod(0o644)
        self.assert_runs_the_test_itself(self.stand_in.client)

    def test_a_client_that_is_a_directory(self):
        self.assert_runs_the_test_itself(self.scratch)

    def test_a_client_whose_interpreter_is_gone(self):
        broken = self.scratch / "broken"
        broken.write_text("#!/nonexistent/interpreter\n", encoding="utf-8")
        broken.chmod(0o755)
        self.assert_runs_the_test_itself(broken)


class TestLoaderPathFirst(RunnerCase):
    def test_a_runner_without_its_loader_lib_starts_neither(self):
        copy = self.scratch / "repo" / ".cargo" / RUNNER.name
        copy.parent.mkdir(parents=True)
        shutil.copy(RUNNER, copy)
        ran = self.run_runner(self.env(NEXTEST, self.stand_in.env, HANDED), runner=copy)
        self.assertNotEqual(ran.status, 0)
        self.assertIn("lib_native_ld_path.sh", ran.stderr)
        self.assertEqual((ran.tests, self.stand_in.calls()), ((), ()))


if __name__ == "__main__":
    unittest.main()
