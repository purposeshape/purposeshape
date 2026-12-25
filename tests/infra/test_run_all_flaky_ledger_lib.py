#!/usr/bin/env python3
"""
test_run_all_flaky_ledger_lib.py — tests/infra/run_all_flaky_ledger_lib.sh,
alone (task 8689, run-all-runner δ).

The lib is run_all.sh's durable FLAKY ledger: _ra_flaky_ledger_append writes
one JSON line per member that passed only on its serial retry,
_ra_flaky_chronic_check warns on a chronic offender, and
_ra_flaky_chronic_window resolves the chronic scan's N/M knobs. Every input
arrives as an argument or a knob; the lib reads no run_all.sh global.

Every case goes through run_all_lib_probe.run_lib: a fresh strict bash that
sources only this lib and calls its functions with arguments, so a read of a
run_all.sh global on an exercised path aborts the case. The ledger cases are
gated on jq (and the append on flock) the way test_run_all_flaky.sh gates its
ledger assertions: without them the lib fails open by design.

The only time bound is the probe's hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_flaky_ledger_lib.sh.
"""

import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from run_all_lib_probe import fixture_git, run_lib  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "run_all_flaky_ledger_lib.sh"

HAVE_JQ = shutil.which("jq") is not None
HAVE_FLOCK = shutil.which("flock") is not None
NEEDS_JQ = unittest.skipUnless(HAVE_JQ, "jq not on PATH; the ledger fails open without it")
NEEDS_JQ_AND_FLOCK = unittest.skipUnless(
    HAVE_JQ and HAVE_FLOCK, "jq or flock not on PATH; the ledger append fails open without them")

CHRONIC_WARNING = (
    "WARNING: chronic flaky member test_x.sh "
    "(flaky in 3 of last 20 recorded runs; N=3)"
)


class FlakyLedgerLib(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-flaky-ledger-lib.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(os.path.realpath(self._tmp.name))
        # A plain dir under the base must not resolve into a repo enclosing TMPDIR.
        self.ceiling = {"GIT_CEILING_DIRECTORIES": str(self.base)}

    def run_ok(self, body, *args, **env):
        proc = run_lib(LIB, body, *args, **self.ceiling, **env)
        self.assertEqual(proc.returncode, 0, f"rc={proc.returncode} stderr={proc.stderr!r}")
        return proc

    def git(self, repo, *args):
        fixture_git(repo, *args, **self.ceiling)

    def task_branch_repo(self):
        repo = self.base / "repo"
        infra = repo / "tests" / "infra"
        infra.mkdir(parents=True)
        self.git(repo, "init", "-q")
        self.git(repo, "checkout", "-q", "-b", "task/4242")
        self.git(repo, "commit", "-q", "--allow-empty", "-m", "fixture")
        return infra

    def append(self, ledger, infra, **env):
        return self.run_ok('_ra_flaky_ledger_append "$1" "$2" merge 123-9 test_x.sh',
                           ledger, infra, **env)

    def write_ledger(self, runs):
        """One JSON line per (run_id, test), in the order given."""
        ledger = self.base / "flaky.jsonl"
        ledger.write_text(
            "".join(json.dumps({"run_id": run_id, "test": test}) + "\n" for run_id, test in runs),
            encoding="utf-8")
        return ledger

    def chronic(self, ledger, n, m):
        return self.run_ok('_ra_flaky_chronic_check "$1" "$2" "$3" test_x.sh', ledger, n, m)

    # ── Sourcing ─────────────────────────────────────────────────────────
    def test_sourcing_alone_is_clean(self):
        proc = self.run_ok(":")
        self.assertEqual(proc.stderr, "")
        self.assertEqual(proc.stdout, "")

    # ── _ra_flaky_ledger_append ──────────────────────────────────────────
    @NEEDS_JQ_AND_FLOCK
    def test_append_records_the_task_branch(self):
        ledger = self.base / "ledgers" / "flaky.jsonl"
        self.append(ledger, self.task_branch_repo())
        (line,) = ledger.read_text(encoding="utf-8").splitlines()
        record = json.loads(line)
        self.assertEqual(
            {k: record[k] for k in ("test", "role", "run_id", "branch", "task")},
            {"test": "test_x.sh", "role": "merge", "run_id": "123-9",
             "branch": "task/4242", "task": "4242"})

    @NEEDS_JQ_AND_FLOCK
    def test_append_outside_a_repo_records_unknown(self):
        plain = self.base / "plain"
        plain.mkdir()
        ledger = self.base / "flaky.jsonl"
        self.append(ledger, plain)
        (line,) = ledger.read_text(encoding="utf-8").splitlines()
        record = json.loads(line)
        self.assertEqual((record["branch"], record["task"]), ("unknown", "unknown"))

    def test_append_disabled_writes_nothing(self):
        plain = self.base / "plain"
        plain.mkdir()
        ledger = self.base / "flaky.jsonl"
        self.append(ledger, plain, REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE="1")
        self.assertFalse(ledger.exists())

    def test_append_under_an_unwritable_parent_fails_open(self):
        plain = self.base / "plain"
        plain.mkdir()
        blocker = self.base / "blocker"
        blocker.write_text("not a dir\n", encoding="utf-8")
        proc = self.append(blocker / "flaky.jsonl", plain)
        self.assertEqual(proc.stdout, "")
        self.assertEqual(blocker.read_text(encoding="utf-8"), "not a dir\n")

    # ── _ra_flaky_chronic_check ──────────────────────────────────────────
    @NEEDS_JQ
    def test_chronic_offender_warns_once_on_stderr(self):
        ledger = self.write_ledger([("r1", "test_x.sh"), ("r2", "test_x.sh"),
                                    ("r2", "test_y.sh"), ("r3", "test_x.sh")])
        proc = self.chronic(ledger, 3, 20)
        self.assertEqual(proc.stdout, "")
        warnings = [l for l in proc.stderr.splitlines() if CHRONIC_WARNING in l]
        self.assertEqual(len(warnings), 1, proc.stderr)
        self.assertEqual(len(proc.stderr.splitlines()), 1, proc.stderr)

    @NEEDS_JQ
    def test_below_threshold_is_silent(self):
        ledger = self.write_ledger([("r1", "test_x.sh"), ("r2", "test_x.sh"), ("r3", "test_x.sh")])
        proc = self.chronic(ledger, 4, 20)
        self.assertEqual((proc.stdout, proc.stderr), ("", ""))

    @NEEDS_JQ
    def test_window_counts_only_the_last_m_runs(self):
        ledger = self.write_ledger([("r1", "test_x.sh"), ("r2", "test_x.sh"), ("r3", "test_x.sh"),
                                    ("r4", "test_y.sh"), ("r5", "test_y.sh")])
        proc = self.chronic(ledger, 3, 2)
        self.assertEqual((proc.stdout, proc.stderr), ("", ""))

    def test_absent_ledger_is_silent(self):
        proc = self.chronic(self.base / "absent.jsonl", 3, 20)
        self.assertEqual((proc.stdout, proc.stderr), ("", ""))

    # ── _ra_flaky_chronic_window ─────────────────────────────────────────
    def window(self, **knobs):
        return self.run_ok('_ra_flaky_chronic_window n m; echo "$n $m"', **knobs).stdout.strip()

    def test_window_defaults(self):
        self.assertEqual(self.window(), "3 20")

    def test_window_malformed_n_falls_back(self):
        for bad in ("abc", "0"):
            with self.subTest(bad):
                self.assertEqual(self.window(REIFY_RUN_ALL_FLAKY_CHRONIC_N=bad), "3 20")

    def test_window_takes_a_valid_m(self):
        self.assertEqual(self.window(REIFY_RUN_ALL_FLAKY_CHRONIC_M="7"), "3 7")


if __name__ == "__main__":
    unittest.main()
