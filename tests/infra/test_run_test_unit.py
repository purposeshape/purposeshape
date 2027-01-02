#!/usr/bin/env python3
"""
test_run_test_unit.py — scripts/run-test-unit.sh, the prefix of every script
verify starts under dark-factory's test-unit cache (task 12931,
skip-unchanged-tests γ; PRD docs/prds/v0_6/skip-unchanged-tests.md, "One
prefix").

Each case runs the prefix itself, by absolute path, with a hand-made
environment, the stand-in client of units_client_stand_in.py and, as the test
unit, a child that writes down its argv and environment and exits as told.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_test_unit.sh.
"""

import json
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))

from run_all_fixture import write_executable, write_member  # noqa: E402
from units_client_stand_in import CLIENT_VARIABLE, SESSION_VARIABLES, StandIn  # noqa: E402

PREFIX = REPO_ROOT / "scripts" / "run-test-unit.sh"
POLICY_VARIABLE = "REIFY_TEST_UNITS_POLICY"
POLICY = "/checkout with a space/verify-units.toml"
HANDED = (*SESSION_VARIABLES, POLICY_VARIABLE)
HOST_EXCLUSIVE_MEMBER = "tests/infra/test_warm_lane_pool.sh"
ARGS = ("--exact", "a word", "", "--", "$HOME")

CHILD = """
import json, sys
seen, status = sys.argv[1:3]
with open("/proc/self/environ", "rb") as handle:
    pairs = [entry.split(b"=", 1) for entry in handle.read().split(b"\\0") if b"=" in entry]
with open(seen, "a", encoding="utf-8") as handle:
    handle.write(json.dumps({"argv": sys.argv[3:], "env": {k.decode(): v.decode() for k, v in pairs}}) + "\\n")
sys.exit(int(status))
"""


def options(unit, *, unit_class="infra"):
    return ("--class", unit_class, "--unit", str(unit), "--attempt", "2", "--limit", "600")


@dataclass(frozen=True)
class Ran:
    """One run of the prefix: its status and stderr, and what each start of the test unit saw."""

    status: int
    stderr: str
    units: tuple[dict, ...]


class PrefixCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="run-test-unit-")
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)
        self.stand_in = StandIn(self.scratch / "units")
        self.child = self.scratch / "child.py"
        self.child.write_text(CHILD, encoding="utf-8")
        self.seen = self.scratch / "seen.jsonl"
        self.unit = self.scratch / "a script.sh"
        write_executable(self.unit, "#!/bin/sh\nexit 0\n")

    def env(self, *groups, without=()):
        """A small environment holding the session and the policy, `groups` added in order, less `without`."""
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.scratch), "LC_ALL": "C.UTF-8", "OTHER": "kept"}
        for group in (self.stand_in.env, {POLICY_VARIABLE: POLICY}, *groups):
            env.update(group)
        return {name: value for name, value in env.items() if name not in without}

    def child_argv(self, status=0):
        return [sys.executable, "-IB", str(self.child), str(self.seen), str(status), *ARGS]

    def run_prefix(self, words, env):
        self.seen.unlink(missing_ok=True)
        proc = subprocess.run(
            ["bash", str(PREFIX), *words], env=env, cwd=self.scratch, stdin=subprocess.DEVNULL,
            capture_output=True, text=True,
        )
        lines = self.seen.read_text(encoding="utf-8").splitlines() if self.seen.exists() else []
        return Ran(proc.returncode, proc.stderr, tuple(json.loads(line) for line in lines))

    def run_unit(self, env, *, status=0, unit=None, unit_class="infra"):
        named = options(unit or self.unit, unit_class=unit_class)
        return self.run_prefix([*named, "--", *self.child_argv(status)], env)

    def assert_unit_ran_once(self, ran):
        """One start, with its argv verbatim and nothing of the session or of reify's hand-over."""
        self.assertEqual(len(ran.units), 1, ran.stderr)
        self.assertEqual(tuple(ran.units[0]["argv"]), ARGS)
        self.assertEqual(ran.units[0]["env"]["OTHER"], "kept")
        for name in HANDED:
            self.assertNotIn(name, ran.units[0]["env"])

    def assert_no_call(self, env, *, unit=None):
        """The unit runs once without the client, and its status is the prefix's."""
        for status in (0, 7):
            with self.subTest(status=status):
                ran = self.run_unit(env, status=status, unit=unit)
                self.assertEqual(ran.status, status, ran.stderr)
                self.assert_unit_ran_once(ran)
                self.assertEqual(self.stand_in.calls(), ())


class TestThroughTheClient(PrefixCase):
    def test_the_client_gets_the_options_as_given_the_policy_and_the_command_verbatim(self):
        ran = self.run_unit(self.env())
        self.assertEqual(ran.status, 0, ran.stderr)
        self.assert_unit_ran_once(ran)
        (call,) = self.stand_in.calls()
        self.assertEqual(
            call.argv, ("run", *options(self.unit), "--policy", POLICY, "--", *self.child_argv())
        )

    def test_the_client_itself_does_not_see_the_policys_variable(self):
        """What the client sees is the unit's recorded command, so a name of reify's would be part of it."""
        self.run_unit(self.env())
        (call,) = self.stand_in.calls()
        self.assertNotIn(POLICY_VARIABLE, call.env)
        for name in SESSION_VARIABLES:
            self.assertIn(name, call.env)

    def test_a_started_clients_status_is_the_prefixs_and_the_unit_is_not_started_for_it(self):
        for status in (1, 101, 126, 127):
            with self.subTest(status=status):
                self.stand_in.refuses_to_run(status)
                ran = self.run_unit(self.env())
                self.assertEqual((ran.status, ran.units), (status, ()))

    def test_the_units_status_comes_back_through_the_client(self):
        ran = self.run_unit(self.env(), status=7)
        self.assertEqual((ran.status, len(ran.units)), (7, 1), ran.stderr)


class TestWithoutTheClient(PrefixCase):
    def test_no_session(self):
        self.assert_no_call(self.env(without=(CLIENT_VARIABLE,)))
        self.assert_no_call(self.env({CLIENT_VARIABLE: ""}))
        self.assert_no_call(self.env(without=SESSION_VARIABLES))

    def test_no_policy_handed_over(self):
        self.assert_no_call(self.env(without=(POLICY_VARIABLE,)))
        self.assert_no_call(self.env({POLICY_VARIABLE: ""}))

    def test_a_client_that_cannot_start(self):
        unexecutable = self.scratch / "unexecutable"
        unexecutable.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        for client in (self.scratch / "nowhere", unexecutable, self.scratch):
            with self.subTest(client=client):
                self.assert_no_call(self.env({CLIENT_VARIABLE: str(client)}))

    def test_a_unit_that_is_no_file(self):
        self.assert_no_call(self.env(), unit=self.scratch / "nowhere.sh")


class TestHostExclusive(PrefixCase):
    """A host-exclusive infra script never goes through the client (the PRD's decision 5)."""

    def member(self, bucket):
        path = self.scratch / f"test_{bucket.replace('-', '_')}.sh"
        write_member(path, bucket, "#!/bin/sh\nexit 0\n")
        return path

    def assert_call(self, **unit):
        made = len(self.stand_in.calls())
        ran = self.run_unit(self.env(), **unit)
        self.assertEqual(ran.status, 0, ran.stderr)
        self.assert_unit_ran_once(ran)
        self.assertEqual(len(self.stand_in.calls()), made + 1)

    def test_a_host_exclusive_script_makes_no_call(self):
        self.assert_no_call(self.env(), unit=self.member("host-exclusive"))

    def test_a_script_whose_pragma_is_repeated_or_unknown_makes_no_call(self):
        for label, buckets in (("repeated", ("host-exclusive",) * 2), ("unknown", ("host-exclusiv",))):
            with self.subTest(pragma=label):
                path = self.scratch / f"test_{label}.sh"
                pragmas = "".join(f"# run-all-bucket: {bucket}\n" for bucket in buckets)
                write_executable(path, f"#!/bin/sh\n{pragmas}exit 0\n")
                self.assert_no_call(self.env(), unit=path)

    def test_a_relative_unit_is_read_in_this_checkout_whatever_the_cwd(self):
        self.assert_no_call(self.env(), unit=HOST_EXCLUSIVE_MEMBER)

    def test_every_other_script_makes_the_call(self):
        for unit in (self.member("pool"), self.member("intra-run-serial"), self.unit, "scripts/check_event_inventory.sh"):
            with self.subTest(unit=unit):
                self.assert_call(unit=unit)

    def test_the_rule_is_the_infra_classs(self):
        self.assert_call(unit=HOST_EXCLUSIVE_MEMBER, unit_class="gui")


class TestMalformed(PrefixCase):
    def test_no_command_is_refused(self):
        for words in ((), options(self.unit), (*options(self.unit), "--")):
            with self.subTest(words=words):
                ran = self.run_prefix(words, self.env())
                self.assertEqual((ran.status, ran.units, self.stand_in.calls()), (64, (), ()))
                self.assertEqual(len(ran.stderr.splitlines()), 1, ran.stderr)


if __name__ == "__main__":
    unittest.main()
