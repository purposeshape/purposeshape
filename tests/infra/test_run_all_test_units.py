#!/usr/bin/env python3
"""
test_run_all_test_units.py — run_all.sh's members under dark-factory's
test-unit cache (task 12931, skip-unchanged-tests γ; PRD
docs/prds/v0_6/skip-unchanged-tests.md, "One prefix").

Each case runs the real tests/infra/run_all.sh on a fixture INFRA_DIR, in
run_all_fixture.run_all_env's environment plus the session of the stand-in
client of units_client_stand_in.py and the policy verify hands over. A fixture
member writes each environment it is started with beside itself.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_test_units.sh.
"""

import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))

from run_all_fixture import run_all_env, write_member  # noqa: E402
from run_all_lib_probe import fixture_git  # noqa: E402
from units_client_stand_in import CLIENT_VARIABLE, SESSION_VARIABLES, StandIn  # noqa: E402

RUN_ALL = INFRA_DIR / "run_all.sh"
POLICY_VARIABLE = "REIFY_TEST_UNITS_POLICY"
POLICY = "/checkout/verify-units.toml"
HANDED = (*SESSION_VARIABLES, POLICY_VARIABLE)
DEFAULT_LIMIT = "1200"
# A hang guard only: no assertion reads elapsed time.
HANG_GUARD_S = 300

SEES = '#!/usr/bin/env bash\nenv -0 > "$(mktemp "${0%.sh}.env.XXXXXX")"\n'
PASSES = SEES + 'echo "body of ${0##*/}"\n'
FAILS = SEES + "exit 3\n"
FAILS_ONCE = SEES + 'starts=("${0%.sh}".env.*)\n[ "${#starts[@]}" -gt 1 ]\n'


@dataclass(frozen=True)
class Ran:
    """One run_all.sh run: its status and its two streams."""

    status: int
    stdout: str
    stderr: str


class MembersCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="run-all-test-units-")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.stand_in = StandIn(self.root / "units")
        self.infra = self.root / "infra"
        self.infra.mkdir()

    def member(self, name, bucket="pool", text=PASSES):
        write_member(self.infra / name, bucket, text)

    def run_all(self, *scope, session=True, runner=RUN_ALL, infra=None, **overrides):
        """run_all.sh on the fixture members, or on `infra`'s argv words when given."""
        handed = {**self.stand_in.env, POLICY_VARIABLE: POLICY} if session else {}
        env = run_all_env(self.root, **{**handed, **overrides})
        for name in HANDED:
            if name not in handed and name not in overrides:
                env.pop(name, None)
        proc = subprocess.run(
            ["bash", str(runner), *scope, *([str(self.infra)] if infra is None else infra)],
            env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=HANG_GUARD_S,
        )
        return Ran(proc.returncode, proc.stdout, proc.stderr)

    def environments(self, name):
        """The environment of each start of member `name`, in no order."""
        stem = name.removesuffix(".sh")
        raw = [path.read_bytes().split(b"\0") for path in self.infra.glob(f"{stem}.env.*")]
        return [dict(entry.decode().split("=", 1) for entry in entries if entry) for entries in raw]

    def assert_started(self, name, times):
        """`name`'s body ran `times` times, and no start saw the session or the hand-over."""
        seen = self.environments(name)
        self.assertEqual(len(seen), times, name)
        for env in seen:
            for variable in HANDED:
                self.assertNotIn(variable, env, name)

    def assert_passed(self, ran):
        self.assertEqual(ran.status, 0, ran.stdout + ran.stderr)

    def call(self, name, attempt=1, limit=DEFAULT_LIMIT, unit=None):
        """The argv of the `run` call that starts fixture member `name`."""
        path = str(self.infra / name)
        return (
            "run", "--class", "infra", "--unit", unit or path, "--attempt", str(attempt), "--limit", limit,
            "--policy", POLICY, "--", "bash", path,
        )

    def assert_calls(self, *expected):
        """These calls and no others, in any order: the pool starts its members concurrently."""
        self.assertEqual(sorted(call.argv for call in self.stand_in.calls()), sorted(expected))


class TestMembersGoThroughTheClient(MembersCase):
    def test_a_pool_run(self):
        self.member("test_a.sh")
        self.member("test_b.sh", "intra-run-serial")
        ran = self.run_all()
        self.assert_passed(ran)
        self.assertIn("run_all.sh pool: N=", ran.stdout + ran.stderr)
        self.assert_calls(self.call("test_a.sh"), self.call("test_b.sh"))
        for name in ("test_a.sh", "test_b.sh"):
            self.assert_started(name, 1)
            self.assertIn(f"body of {name}", ran.stdout)

    def test_the_limit_is_the_members_budget(self):
        self.member("test_a.sh")
        self.assert_passed(self.run_all(REIFY_RUN_ALL_MEMBER_TIMEOUT="345"))
        self.assert_calls(self.call("test_a.sh", limit="345"))

    def test_a_retry_carries_its_attempt(self):
        self.member("test_flaky.sh", text=FAILS_ONCE)
        ran = self.run_all()
        self.assert_passed(ran)
        self.assertIn("FLAKY (passed on serial retry)", ran.stdout)
        self.assert_calls(self.call("test_flaky.sh"), self.call("test_flaky.sh", attempt=2))
        self.assert_started("test_flaky.sh", 2)

    def test_the_serial_branches(self):
        self.member("test_a.sh")
        for label, knob in (
            ("legacy", {"REIFY_RUN_ALL_POOL_DISABLE": "1"}),
            ("subset", {"REIFY_RUN_ALL_MEMBER_SUBSET": "test_a.sh"}),
        ):
            with self.subTest(branch=label):
                (self.stand_in.session / "calls.jsonl").unlink(missing_ok=True)
                ran = self.run_all(**knob)
                self.assert_passed(ran)
                self.assertNotIn("run_all.sh pool: N=", ran.stdout + ran.stderr)
                self.assert_calls(self.call("test_a.sh"))

    def test_a_member_of_the_checkout_is_named_by_its_path_in_it(self):
        """A copy of the runner with the fixture member as its only one, run as the gate runs it: with no argument."""
        checkout = self.root / "checkout"
        shutil.copytree(REPO_ROOT / "scripts", checkout / "scripts", symlinks=True)
        self.infra = checkout / "tests" / "infra"
        self.infra.mkdir(parents=True)
        for path in INFRA_DIR.iterdir():
            if path.is_file() and not path.name.startswith("test_"):
                shutil.copy2(path, self.infra)
        self.member("test_a.sh")
        ran = self.run_all(runner=self.infra / RUN_ALL.name, infra=())
        self.assert_passed(ran)
        self.assert_calls(self.call("test_a.sh", unit="tests/infra/test_a.sh"))
        self.assert_started("test_a.sh", 1)

    def test_a_replayed_member_passes_without_its_body(self):
        self.member("test_a.sh")
        self.stand_in.replays()
        ran = self.run_all()
        self.assert_passed(ran)
        self.assertIn("RESULT: PASS", ran.stdout)
        self.assertNotIn("body of", ran.stdout)
        self.assert_started("test_a.sh", 0)


class TestHostExclusiveMembers(MembersCase):
    """They run and are reported, without the client, on every branch that runs them."""

    def setUp(self):
        super().setUp()
        self.member("test_host.sh", "host-exclusive")
        self.member("test_pool.sh")

    def assert_ran_without_the_client(self, ran):
        self.assert_passed(ran)
        self.assertIn("body of test_host.sh", ran.stdout)
        self.assert_started("test_host.sh", 1)
        self.assertNotIn(str(self.infra / "test_host.sh"), [call.value("--unit") for call in self.stand_in.calls()])

    def test_a_full_run(self):
        self.assert_ran_without_the_client(self.run_all())
        self.assert_calls(self.call("test_pool.sh"))

    def test_a_subset_run(self):
        self.assert_ran_without_the_client(self.run_all(REIFY_RUN_ALL_MEMBER_SUBSET="test_host.sh"))
        self.assert_calls()

    def test_the_host_infra_scope(self):
        lock = str(self.root / "lane-x.lock")
        self.assert_ran_without_the_client(self.run_all("--scope", "host-infra", REIFY_LANE_X_FLOCK_LOCK=lock))
        self.assert_calls()


class TestWithoutTheClient(MembersCase):
    """No call is made, every member runs once with its own verdict, and none sees the hand-over."""

    def assert_runs_by_itself(self, **run):
        self.member("test_a.sh")
        self.member("test_b.sh", "intra-run-serial", text=FAILS)
        ran = self.run_all(REIFY_RUN_ALL_POOL_DISABLE="1", **run)
        self.assertEqual(ran.status, 1, ran.stdout + ran.stderr)
        self.assertIn("RESULT: PASS", ran.stdout)
        self.assertIn("RESULT: FAIL", ran.stdout)
        self.assert_calls()
        for name in ("test_a.sh", "test_b.sh"):
            self.assert_started(name, 1)

    def test_no_session(self):
        self.assert_runs_by_itself(session=False)

    def test_a_client_that_does_not_exist(self):
        self.assert_runs_by_itself(**{CLIENT_VARIABLE: str(self.root / "nowhere")})


class TestContentSkip(MembersCase):
    """With `infra` on, run_all.sh's own content skip stands down, in the run the session is for alone."""

    def skip_keys(self, infra, name):
        """Commit member `name` in `infra`, a repository of its own, with a state ledger that holds it
        content-clean; the ledger, and the knobs that make the content skip skip it."""
        write_member(infra / name, "pool", PASSES)
        for words in (("init", "-q"), ("add", "-A"), ("commit", "-q", "-m", "fixture")):
            fixture_git(infra, *words)
        closures, ledger = self.root / f"{name}.closures", self.root / f"{name}.ledger"
        closures.write_text(f"{name}\n", encoding="utf-8")
        green = fixture_git(infra, "rev-parse", "HEAD").strip()
        ledger.write_text(f"__MERGES__ 0\n{name} {green} {int(time.time())} 0\n", encoding="utf-8")
        return ledger, {
            "DF_VERIFY_ROLE": "merge",
            "REIFY_RUN_ALL_CONTENT_SKIP": "1",
            "REIFY_RUN_ALL_SKIP_STATE": str(ledger),
            "RUN_ALL_SKIP_CLOSURES_MANIFEST": str(closures),
        }

    def setUp(self):
        super().setUp()
        self.stand_in = StandIn(self.root / "units-on", on=("infra",))

    def test_this_runs_ledger_is_left_alone(self):
        ledger, keys = self.skip_keys(self.infra, "test_a.sh")
        before = ledger.read_bytes()
        ran = self.run_all(**keys)
        self.assert_passed(ran)
        self.assertNotIn("content-clean", ran.stdout)
        self.assert_calls(self.call("test_a.sh"))
        self.assertEqual(ledger.read_bytes(), before)
        skipped = self.run_all(session=False, **keys)
        self.assertIn("SKIP (content-clean): test_a.sh", skipped.stdout, "the ledger held nothing to skip")

    def test_a_run_inside_a_member_still_skips(self):
        inner = self.root / "inner"
        inner.mkdir()
        _, keys = self.skip_keys(inner, "test_inner.sh")
        keys["REIFY_RUN_ALL_POOL_LOCK"] = str(self.root / "inner-pool.lock")
        words = shlex.join(["env", *(f"{name}={value}" for name, value in keys.items()), "bash", str(RUN_ALL), str(inner)])
        self.member("test_outer.sh", text=f"{SEES}{words}\n")
        ran = self.run_all()
        self.assert_passed(ran)
        self.assertIn("SKIP (content-clean): test_inner.sh", ran.stdout)
        self.assert_calls(self.call("test_outer.sh"))


if __name__ == "__main__":
    unittest.main()
