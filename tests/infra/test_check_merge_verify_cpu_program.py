#!/usr/bin/env python3
"""
test_check_merge_verify_cpu_program.py — stdlib unittest for
scripts/check-merge-verify-cpu-program.py, the read-only before_done predicate
of reify task 5254 (introduced by #9751).

WHAT RUNS THIS: not the gate directly. run_all.sh discovers `test_*.sh` only
(via classification_discovered_set in run-all-classification-lib.sh), so the
discovered member is the thin wrapper
tests/infra/test_check_merge_verify_cpu_program.sh, which invokes this file.

The tool is driven only through its CLI, the interface the DeterministicRunner
uses: each test asserts the exit code and parses the LAST non-empty stdout line
as the JSON verdict. Every test builds a throwaway project root under a tempfile
dir holding the two stores the tool reads (data/orchestrator/runs.db and the
offline-lane pass records); no fixture file is committed.
"""

import json
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOL_PATH = REPO_ROOT / "scripts" / "check-merge-verify-cpu-program.py"

NOW = datetime(2026, 12, 2, 12, 0, tzinfo=timezone.utc)
NOTE_CAP_CHARS = 400

OFFLINE_LEGS = ("legacy_numeric", "legacy_infra")

BASELINE_RUNNER = "local"

THRESHOLD_ARGS = {
    "--window-days": "14",
    "--min-runner-sample": "5",
    "--max-passing-median-min": "49",
    "--max-gates-per-landed": "2.26",
    "--max-coverage-age-days": "7",
}

# The columns the tool reads: a subset of dark-factory's real `events` schema.
EVENTS_DDL = """
CREATE TABLE events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp  TEXT,
    event_type TEXT,
    data       TEXT
)
"""


class ProjectFixture:
    """A project root holding the orchestrator stores the predicate reads."""

    def __init__(self, root: Path):
        self.root = root
        self.orchestrator_dir = root / "data" / "orchestrator"
        self.runs_db = self.orchestrator_dir / "runs.db"
        self.offline_lane_dir = self.orchestrator_dir / "offline-lane"
        self._pass_count = 0
        self.orchestrator_dir.mkdir(parents=True)
        self._db = sqlite3.connect(self.runs_db, isolation_level=None)
        self._db.execute("PRAGMA synchronous = OFF")
        self._db.execute(EVENTS_DDL)

    def close(self):
        self._db.close()

    def event(self, event_type, data, age_days=1.0):
        self.raw_event(event_type, json.dumps(data), age_days)

    def raw_event(self, event_type, raw_data, age_days=1.0):
        timestamp = (NOW - timedelta(days=age_days)).isoformat()
        self._db.execute(
            "INSERT INTO events (timestamp, event_type, data) VALUES (?, ?, ?)",
            (timestamp, event_type, raw_data),
        )

    def gate(self, minutes, passed=True, age_days=1.0, runner=BASELINE_RUNNER):
        self.event(
            "merge_verify",
            {"passed": passed, "duration_ms": int(minutes * 60_000), "runner": runner},
            age_days,
        )

    def landing(self, state="done", age_days=1.0):
        self.event("merge_finalized", {"state": state}, age_days)

    def pass_dir(self, leg, age_days=1.0):
        """A fresh, empty pass directory named the way the producer names them."""
        self._pass_count += 1
        started = NOW - timedelta(days=age_days)
        path = self.offline_lane_dir / leg / f"{started:%Y%m%dT%H%M%S}-{self._pass_count:06x}"
        path.mkdir(parents=True)
        return path

    def offline_pass(self, leg, age_days=1.0, ended_by="exit", returncode=0):
        ended_at = (NOW - timedelta(days=age_days)).isoformat()
        detect = {"ended_by": ended_by, "ended_at": ended_at, "returncode": returncode}
        return self.offline_record(leg, {"detect": detect}, age_days)

    def offline_record(self, leg, record, age_days=1.0):
        path = self.pass_dir(leg, age_days)
        (path / "record.json").write_text(
            record if isinstance(record, str) else json.dumps(record)
        )
        return path

    def healthy(self, passing_minutes=40.0, passing=10, failed=2, landings=10,
                legs=OFFLINE_LEGS):
        for _ in range(passing):
            self.gate(passing_minutes)
        for _ in range(failed):
            self.gate(30.0, passed=False)
        for _ in range(landings):
            self.landing()
        for leg in legs:
            self.offline_pass(leg)
        return self

    def args(self, omit=(), runners=(BASELINE_RUNNER,)):
        argv = ["--project-root", str(self.root), "--now", NOW.isoformat()]
        for flag, value in THRESHOLD_ARGS.items():
            if flag not in omit:
                argv += [flag, value]
        if "--runner" not in omit:
            for runner in runners:
                argv += ["--runner", runner]
        return argv


@dataclass(frozen=True)
class CliResult:
    returncode: int
    stdout: str
    stderr: str

    @property
    def last_line(self):
        lines = [line for line in self.stdout.splitlines() if line.strip()]
        return lines[-1] if lines else ""

    @property
    def verdict(self):
        return json.loads(self.last_line)


class PredicateCase(unittest.TestCase):

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.project = ProjectFixture(Path(tmp.name))
        self.addCleanup(self.project.close)

    def run_cli(self, argv=None):
        proc = subprocess.run(
            [sys.executable, str(TOOL_PATH), *(argv or self.project.args())],
            capture_output=True, text=True,
        )
        return CliResult(proc.returncode, proc.stdout, proc.stderr)

    def assertExit(self, result, code):
        self.assertEqual(
            result.returncode, code,
            f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}",
        )

    def assertUnreadable(self, result):
        self.assertExit(result, 2)
        self.assertEqual(result.verdict["verdict"], "unreadable")


class TestSavings(PredicateCase):

    def test_healthy_layout_passes_within_the_note_cap(self):
        self.project.healthy()
        result = self.run_cli()
        self.assertExit(result, 0)
        self.assertEqual(result.verdict["verdict"], "pass")
        self.assertEqual(result.verdict["failed"], [])
        self.assertLessEqual(len(result.last_line), NOTE_CAP_CHARS)

    def test_slow_passing_gates_fail_the_median(self):
        self.project.healthy(passing_minutes=60.0)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["verdict"], "regression")
        self.assertIn("passing_gate_median", result.verdict["failed"])

    def test_median_exactly_at_the_limit_passes(self):
        limit = float(THRESHOLD_ARGS["--max-passing-median-min"])
        self.project.healthy(passing_minutes=limit)
        result = self.run_cli()
        self.assertExit(result, 0)
        self.assertEqual(result.verdict["passing_median_min"], {"local": limit})

    def test_median_just_over_the_limit_fails_though_it_displays_at_it(self):
        limit = float(THRESHOLD_ARGS["--max-passing-median-min"])
        self.project.healthy(passing_minutes=limit + 0.04)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["passing_gate_median"])

    def test_ratio_just_over_the_limit_fails_though_it_displays_at_it(self):
        self.project.healthy(passing=10, failed=42, landings=23)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["gates_per_landed"])

    def test_too_many_gates_per_landing_fail_the_ratio(self):
        self.project.healthy(failed=20)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("gates_per_landed", result.verdict["failed"])
        self.assertNotIn("passing_gate_median", result.verdict["failed"])

    def test_events_before_the_window_do_not_count(self):
        self.project.healthy()
        for _ in range(5):
            self.project.gate(120.0, age_days=15)
        for _ in range(30):
            self.project.gate(30.0, passed=False, age_days=20)
        self.assertExit(self.run_cli(), 0)

    def test_events_after_now_do_not_count(self):
        self.project.healthy()
        for _ in range(30):
            self.project.gate(120.0, age_days=-1)
        self.assertExit(self.run_cli(), 0)

    def test_zero_landings_is_an_insufficient_sample_not_a_pass(self):
        self.project.healthy(landings=0)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("gates_per_landed", result.verdict["failed"])
        self.assertIsNone(result.verdict["gates_per_landed"])
        self.assertIn("insufficient_sample", result.stderr)

    def test_finalizations_that_did_not_land_are_not_landings(self):
        self.project.healthy(landings=0)
        for _ in range(10):
            self.project.landing(state="blocked")
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("gates_per_landed", result.verdict["failed"])

    def test_zero_passing_gates_is_an_insufficient_sample(self):
        self.project.healthy(passing=0)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("passing_gate_median", result.verdict["failed"])
        self.assertEqual(result.verdict["passing_median_min"], {"local": None})

    def test_missing_runs_db_is_unreadable(self):
        self.project.healthy()
        self.project.runs_db.unlink()
        self.assertUnreadable(self.run_cli())

    def test_malformed_gate_event_is_unreadable_never_dropped(self):
        self.project.healthy()
        self.project.event("merge_verify", {"passed": True, "runner": "laptop"})
        self.assertUnreadable(self.run_cli())

    def test_gate_event_with_a_boolean_duration_is_unreadable(self):
        self.project.healthy()
        self.project.event(
            "merge_verify", {"passed": True, "duration_ms": True, "runner": "local"})
        self.assertUnreadable(self.run_cli())

    def test_landing_event_without_a_state_is_unreadable(self):
        self.project.healthy()
        self.project.event("merge_finalized", {"task_id": 5254})
        self.assertUnreadable(self.run_cli())

    def test_event_data_that_is_not_json_is_unreadable(self):
        self.project.healthy()
        self.project.raw_event("merge_finalized", "{ not json")
        self.assertUnreadable(self.run_cli())

    def test_event_data_that_is_not_an_object_is_unreadable(self):
        self.project.healthy()
        self.project.event("merge_finalized", ["done"])
        self.assertUnreadable(self.run_cli())

    def test_required_args_have_no_defaults(self):
        self.project.healthy()
        for flag in (*THRESHOLD_ARGS, "--runner"):
            with self.subTest(flag=flag):
                result = self.run_cli(self.project.args(omit=(flag,)))
                self.assertExit(result, 2)
                self.assertIn(flag, result.stderr.strip().splitlines()[-1])


class TestCoverage(PredicateCase):

    def test_stale_heavy_leg_fails_its_lane(self):
        self.project.healthy(legs=("legacy_infra",))
        self.project.offline_pass("legacy_numeric", age_days=8)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["verdict"], "regression")
        self.assertIn("heavy_and_ignored", result.verdict["failed"])
        self.assertNotIn("host_infra", result.verdict["failed"])

    def test_leg_just_over_the_max_age_is_stale_though_it_displays_at_it(self):
        max_age_days = float(THRESHOLD_ARGS["--max-coverage-age-days"])
        self.project.healthy(legs=("legacy_infra",))
        self.project.offline_pass("legacy_numeric", age_days=max_age_days + 0.04 / 24)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["heavy_and_ignored"])

    def test_killed_passes_are_not_execution(self):
        self.project.healthy(legs=("legacy_infra",))
        for _ in range(3):
            self.project.offline_pass("legacy_numeric", ended_by="signal")
        self.project.offline_pass("legacy_numeric", age_days=8)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("heavy_and_ignored", result.verdict["failed"])

    def test_in_flight_pass_proves_nothing_yet(self):
        self.project.healthy(legs=("legacy_infra",))
        self.project.offline_record("legacy_numeric", {"detect": None})
        self.project.offline_pass("legacy_numeric", age_days=8)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("heavy_and_ignored", result.verdict["failed"])

    def test_lane_that_never_ran_is_a_regression_not_unreadable(self):
        self.project.healthy(legs=("legacy_numeric",))
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("host_infra", result.verdict["failed"])
        self.assertIsNone(result.verdict["coverage_age_h"]["host_infra"])
        self.assertIn("never_ran", result.stderr)

    def test_completed_red_pass_counts_as_executing(self):
        self.project.healthy(legs=("legacy_numeric",))
        self.project.offline_pass("legacy_infra", returncode=1)
        self.assertExit(self.run_cli(), 0)

    def test_unparseable_record_is_skipped_not_trusted(self):
        self.project.healthy()
        self.project.offline_record("legacy_numeric", "{ not json")
        self.assertExit(self.run_cli(), 0)

    def test_pass_without_record_is_skipped(self):
        self.project.healthy()
        self.project.pass_dir("legacy_infra")
        self.assertExit(self.run_cli(), 0)

    def test_unusable_detect_blocks_are_skipped(self):
        self.project.healthy()
        self.project.offline_record("legacy_numeric", {"detect": ["exit"]})
        self.project.offline_record("legacy_numeric", {"detect": {"ended_by": "exit"}})
        self.project.offline_record(
            "legacy_infra", {"detect": {"ended_by": "exit", "ended_at": "yesterday"}})
        self.assertExit(self.run_cli(), 0)

    def test_completion_time_without_an_offset_is_skipped_not_trusted(self):
        self.project.healthy(legs=("legacy_infra",))
        self.project.offline_record(
            "legacy_numeric",
            {"detect": {"ended_by": "exit", "ended_at": "2026-12-01T12:00:00"}})
        self.project.offline_pass("legacy_numeric", age_days=8)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["heavy_and_ignored"])

    def test_healthy_verdict_reports_both_lanes_within_the_note_cap(self):
        self.project.healthy()
        result = self.run_cli()
        self.assertExit(result, 0)
        self.assertEqual(result.verdict["verdict"], "pass")
        self.assertEqual(
            set(result.verdict["coverage_age_h"]), {"heavy_and_ignored", "host_infra"})
        self.assertLessEqual(len(result.last_line), NOTE_CAP_CHARS)

    def test_every_check_failing_still_fits_the_note_cap(self):
        self.project.healthy(passing=0, landings=0, legs=())
        result = self.run_cli(self.project.args(runners=("local", "laptop", "verify-trial")))
        self.assertExit(result, 1)
        self.assertEqual(
            set(result.verdict["failed"]),
            {"passing_gate_median", "gates_per_landed", "heavy_and_ignored", "host_infra"})
        self.assertLessEqual(len(result.last_line), NOTE_CAP_CHARS)


class TestRunnerAxis(PredicateCase):

    def add_gates(self, runner, minutes, count):
        for _ in range(count):
            self.project.gate(minutes, runner=runner)

    def test_fast_unnamed_runner_cannot_mask_a_slow_baseline_runner(self):
        self.project.healthy(passing_minutes=60.0, landings=20)
        self.add_gates("verify-trial", 20.0, 30)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["passing_gate_median"])
        self.assertEqual(result.verdict["passing_median_min"], {"local": 60.0})

    def test_unnamed_runners_are_reported_not_judged(self):
        self.project.healthy(landings=20)
        self.add_gates("laptop", 120.0, 30)
        result = self.run_cli()
        self.assertExit(result, 0)
        self.assertIn("laptop", result.stderr)

    def test_named_runners_are_judged_separately_not_pooled(self):
        self.project.healthy(passing=20, landings=20)
        self.add_gates("laptop", 60.0, 10)
        result = self.run_cli(self.project.args(runners=("local", "laptop")))
        self.assertExit(result, 1)
        self.assertEqual(result.verdict["failed"], ["passing_gate_median"])
        self.assertEqual(
            result.verdict["passing_median_min"], {"local": 40.0, "laptop": 60.0})

    def test_named_runner_exactly_at_the_sample_floor_is_judged(self):
        floor = int(THRESHOLD_ARGS["--min-runner-sample"])
        self.project.healthy(passing=floor)
        result = self.run_cli()
        self.assertExit(result, 0)
        self.assertEqual(result.verdict["passing_gates"], {"local": floor})

    def test_named_runner_under_the_sample_floor_is_insufficient(self):
        self.project.healthy(passing=3, landings=20)
        self.add_gates("verify-trial", 20.0, 30)
        result = self.run_cli()
        self.assertExit(result, 1)
        self.assertIn("passing_gate_median", result.verdict["failed"])
        self.assertIn("insufficient_sample", result.stderr)
        self.assertEqual(result.verdict["passing_gates"], {"local": 3})

    def test_named_runner_absent_from_the_window_is_insufficient(self):
        self.project.healthy()
        result = self.run_cli(self.project.args(runners=("locla",)))
        self.assertExit(result, 1)
        self.assertIn("passing_gate_median", result.verdict["failed"])
        self.assertEqual(result.verdict["passing_median_min"], {"locla": None})

    def test_gate_event_without_a_runner_is_unreadable(self):
        self.project.healthy()
        self.project.event("merge_verify", {"passed": True, "duration_ms": 60_000})
        self.assertUnreadable(self.run_cli())


if __name__ == "__main__":
    unittest.main()
