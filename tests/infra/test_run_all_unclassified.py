#!/usr/bin/env python3
"""
test_run_all_unclassified.py — tests/infra/run_all.sh fails closed on a member
without a valid bucket pragma (task 9303, run-all-runner υ).

A member's run_all.sh bucket is its one `# run-all-bucket: <bucket>` line in
its first 20 lines. A discovered member without one (no pragma, an unknown
bucket token, or a pragma outside the window) is still discovered and still
counted, but run_all.sh never runs it: it records a named FAIL whose detail
gives the reason, and runs the rest of the members.

EXECUTES the real run_all.sh on a tempdir fixture INFRA_DIR under
run_all_fixture.run_all_env (private pool lock and flaky ledger, PSI gate
off). Three classified members (one per bucket) pass; three unclassified ones
would touch a marker file if they ever ran. Cases cover the default pool
path, the legacy all-serial path, the H3 exclusion, the member subset,
`--scope host-infra` and the member_finish records on the event channel.
Assertions are on verdicts, markers and records; the one time bound is a
hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_unclassified.sh.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import verify_events  # noqa: E402  (imported after sys.path manipulation)
from verify_events_lib import read_events  # noqa: E402
from run_all_fixture import run_all_env, write_executable, write_member  # noqa: E402
from run_all_lib_probe import run_lib  # noqa: E402

RUN_ALL = INFRA_DIR / "run_all.sh"
CLASSIFICATION_LIB = INFRA_DIR / "run-all-classification-lib.sh"
HANG_GUARD_S = 600

GOOD = {
    "test_ok.sh": "pool",
    "test_serial_ok.sh": "intra-run-serial",
    "test_hx_ok.sh": "host-exclusive",
}
# name -> (header lines after the shebang, a token the FAIL reason must carry)
BAD = {
    "test_nopragma.sh": ("", "run-all-bucket:"),
    "test_badbucket.sh": ("# run-all-bucket: poool\n", "poool"),
    "test_late.sh": ("".join(f"# filler {i}\n" for i in range(2, 21)) + "# run-all-bucket: pool\n",
                     "run-all-bucket:"),
}
PASSING = "#!/usr/bin/env bash\nexit 0\n"


def marker_body(header):
    return "#!/usr/bin/env bash\n" + header + 'touch "$FIXTURE_STATE/$(basename "$0").ran"\nexit 0\n'


def fail_detail_blocks(stdout):
    """name -> the lines of its `--- FAILED-DETAIL: <name> ---` block."""
    blocks = {}
    for m in re.finditer(r"^--- FAILED-DETAIL: (\S+) ---\n(.*?)^--- END FAILED-DETAIL: \1 ---$",
                         stdout, re.M | re.S):
        blocks[m.group(1)] = m.group(2).splitlines()
    return blocks


class RunAllUnclassified(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # The refusal prints the lib's remedy, so the pragma key and window
        # are spelled only in the lib.
        proc = run_lib(CLASSIFICATION_LIB, "classification_pragma_remedy")
        if proc.returncode != 0 or not proc.stdout.strip():
            raise AssertionError(f"classification_pragma_remedy: rc={proc.returncode} {proc.stderr}")
        cls.remedy = proc.stdout.strip()

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="ra-unclassified-"))
        self.addCleanup(shutil.rmtree, self.root, True)
        self.infra = self.root / "infra"
        self.state = self.root / "state"
        self.tmp = self.root / "tmp"
        for d in (self.infra, self.state, self.tmp):
            d.mkdir()
        for name, bucket in GOOD.items():
            write_member(self.infra / name, bucket, PASSING)
        for name, (header, _) in BAD.items():
            write_executable(self.infra / name, marker_body(header))
        lines = (self.infra / "test_late.sh").read_text().splitlines()
        self.assertTrue(lines[20].startswith("# run-all-bucket:"), "test_late.sh's pragma is not line 21")

    def run_all(self, *flags, **knobs):
        channel = self.root / "channel.jsonl"
        channel.unlink(missing_ok=True)
        env = run_all_env(
            self.root,
            TMPDIR=str(self.tmp),
            FIXTURE_STATE=str(self.state),
            REIFY_VERIFY_EVENT_LOG=str(channel),
            REIFY_LANE_X_FLOCK_LOCK=str(self.root / "lane-x.lock"),
            **knobs,
        )
        result = subprocess.run(
            ["bash", str(RUN_ALL), str(self.infra), *flags],
            env=env, capture_output=True, text=True, timeout=HANG_GUARD_S,
        )
        return result, read_events(channel)

    def assert_no_bad_member_ran(self, result):
        ran = sorted(p.name for p in self.state.glob("*.ran"))
        self.assertEqual(ran, [], result.stdout + result.stderr)

    def assert_fail_closed(self, result, events, runnable):
        out = result.stdout
        self.assertEqual(result.returncode, 1, out + result.stderr)
        self.assert_no_bad_member_ran(result)
        for name in BAD:
            self.assertIn(f"  RESULT: FAIL ({name})", out.splitlines())
        for name in runnable:
            self.assertIn(f"  RESULT: PASS ({name})", out.splitlines())
        failed = re.search(r"^=== FAILED: (.*) ===$", out, re.M)
        self.assertIsNotNone(failed, out)
        self.assertEqual(sorted(failed.group(1).split()), sorted(BAD))
        blocks = fail_detail_blocks(out)
        for name, (_, token) in BAD.items():
            with self.subTest(member=name):
                lines = [ln for ln in blocks.get(name, []) if "FAIL:" in ln and name in ln]
                self.assertNotEqual(lines, [], f"no FAIL: line naming {name}: {blocks.get(name)}")
                self.assertIn(token, lines[0])
                self.assertIn(self.remedy, lines[0])
        summary = re.search(r"^=== Summary: (\d+) discovered", out, re.M)
        self.assertIsNotNone(summary, out)
        self.assertEqual(int(summary.group(1)), len(runnable) + len(BAD))
        verdicts = {r["member"]: r["verdict"]
                    for r in verify_events.select(events, event="member_finish")}
        for name in BAD:
            self.assertEqual(verdicts.get(name), "FAIL", verdicts)

    # (a) + (f)
    def test_the_pool_path_fails_each_unclassified_member_unrun(self):
        result, events = self.run_all(REIFY_RUN_ALL_POOL_CONCURRENCY="2")
        self.assertIn("INFO: run_all.sh pool: N=", result.stderr + result.stdout)
        self.assert_fail_closed(result, events, GOOD)

    # (b)
    def test_the_legacy_path_fails_each_unclassified_member_unrun(self):
        result, events = self.run_all(REIFY_RUN_ALL_POOL_DISABLE="1")
        self.assert_fail_closed(result, events, GOOD)

    # (c)
    def test_the_host_infra_exclusion_still_fails_each_unclassified_member(self):
        result, events = self.run_all(REIFY_RUN_ALL_EXCLUDE_HOST_INFRA="1")
        runnable = [n for n in GOOD if GOOD[n] != "host-exclusive"]
        self.assert_fail_closed(result, events, runnable)
        self.assertNotIn("--- Running: test_hx_ok.sh ---", result.stdout)

    # (d)
    def test_the_member_subset_fails_a_named_unclassified_member_unrun(self):
        result, events = self.run_all(REIFY_RUN_ALL_MEMBER_SUBSET="test_nopragma.sh test_ok.sh")
        out = result.stdout.splitlines()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assert_no_bad_member_ran(result)
        self.assertIn("  RESULT: FAIL (test_nopragma.sh)", out)
        self.assertIn("  RESULT: PASS (test_ok.sh)", out)
        for name in ("test_serial_ok.sh", "test_hx_ok.sh", "test_badbucket.sh", "test_late.sh"):
            self.assertIn(f"  RESULT: SKIP ({name})", out)

    # (e)
    def test_host_infra_scope_runs_only_the_host_exclusive_member(self):
        result, events = self.run_all("--scope", "host-infra")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assert_no_bad_member_ran(result)
        running = re.findall(r"^--- Running: (\S+) ---$", result.stdout, re.M)
        self.assertEqual(running, ["test_hx_ok.sh"])
        started = {r["member"] for r in verify_events.select(events, event="member_start")}
        self.assertEqual(started, {"test_hx_ok.sh"})
        for exclude in ("0", "1"):
            with self.subTest(exclude=exclude):
                default, _ = self.run_all(REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=exclude)
                for name in BAD:
                    self.assertIn(f"  RESULT: FAIL ({name})", default.stdout.splitlines())


class RunAllClassifierFailure(unittest.TestCase):
    """The classifier scan itself failing is not "some members unclassified".

    One awk pass reads every member's header, so a single unreadable member
    makes the whole scan fail, leaving no reason map and no bucket maps. The
    run must stop with an ERROR that shows the scan's own message, before any
    member runs, rather than drop every member to the serial phase and run it.
    """

    UNREADABLE = "test_unreadable.sh"

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("root reads a mode-000 file, so it cannot make the scan fail")
        self.root = Path(tempfile.mkdtemp(prefix="ra-classifier-failure-"))
        self.addCleanup(shutil.rmtree, self.root, True)
        self.infra = self.root / "infra"
        self.state = self.root / "state"
        self.tmp = self.root / "tmp"
        for d in (self.infra, self.state, self.tmp):
            d.mkdir()
        for name, bucket in GOOD.items():
            write_member(self.infra / name, bucket, marker_body(""))
        unreadable = self.infra / self.UNREADABLE
        write_member(unreadable, "pool", marker_body(""))
        unreadable.chmod(0)
        self.addCleanup(unreadable.chmod, 0o755)

    def run_all(self, **knobs):
        env = run_all_env(
            self.root,
            TMPDIR=str(self.tmp),
            FIXTURE_STATE=str(self.state),
            REIFY_LANE_X_FLOCK_LOCK=str(self.root / "lane-x.lock"),
            **knobs,
        )
        return subprocess.run(
            ["bash", str(RUN_ALL), str(self.infra)],
            env=env, capture_output=True, text=True, timeout=HANG_GUARD_S,
        )

    def test_a_failed_scan_stops_the_run_before_any_member_runs(self):
        for label, knobs in (("pool", {"REIFY_RUN_ALL_POOL_CONCURRENCY": "2"}),
                             ("legacy", {"REIFY_RUN_ALL_POOL_DISABLE": "1"})):
            with self.subTest(path=label):
                for marker in self.state.glob("*.ran"):
                    marker.unlink()
                result = self.run_all(**knobs)
                both = result.stdout + result.stderr
                self.assertEqual(result.returncode, 1, both)
                ran = sorted(p.name for p in self.state.glob("*.ran"))
                self.assertEqual(ran, [], both)
                self.assertNotIn("--- Running:", result.stdout)
                errors = [ln for ln in result.stderr.splitlines() if ln.startswith("ERROR: run_all.sh")]
                self.assertNotEqual(errors, [], both)
                # The scan's own message, which names the member, is shown.
                self.assertIn(self.UNREADABLE, result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
