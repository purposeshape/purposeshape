#!/usr/bin/env python3
"""
test_verify_test_counts.py — verify's test-count attestation for dark-factory's
verify cache (task 11975).

When dark-factory names a path in DF_VERIFY_TEST_COUNTS, a verify run that
executed every step of its plan writes there how many tests it selected and
how many it reported; dark-factory's verify cache records a tree green only
when the two agree. Pinned here, in process and through verify.py:

- the dark-factory contract the attestation module writes (its env name,
  schema, the counts' invariants and the atomic write);
- each reader in reify_verify.testcounts, one per plan.CountedBy, over real
  files in a scratch directory: what it counts, and that every input it
  cannot count is an Unknown naming why, never an exception; and
  verify_events_lib.first_run, the run fold the run_all reader shares with
  the verify ledger;

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_test_counts.sh.
"""

import dataclasses
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import verify_events_lib  # noqa: E402
from executor_harness import ALL_PASS_JUNIT, TWO_FAILURES_JUNIT  # noqa: E402

from reify_verify import attestation, testcounts  # noqa: E402
from reify_verify.attestation import TestCounts  # noqa: E402
from reify_verify.testcounts import Unknown  # noqa: E402


class ScratchDir(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.dir = Path(scratch.name)


class ReaderCase(ScratchDir):
    def assert_unknown(self, reading, *named: str) -> None:
        """`reading` is an Unknown whose reason names each of `named`."""
        self.assertIsInstance(reading, Unknown, reading)
        for part in named:
            self.assertIn(part, reading.reason)


class TestAttestationContract(ScratchDir):
    """The file dark-factory reads: named by DF_VERIFY_TEST_COUNTS, exactly three fields, written whole."""

    def test_the_variable_and_the_schema(self):
        self.assertEqual(attestation.TEST_COUNTS_ENV, "DF_VERIFY_TEST_COUNTS")
        self.assertEqual(attestation.SCHEMA, "df.verify-test-counts/1")

    def test_counts_are_frozen_and_add(self):
        counts = TestCounts(3, 2)
        with self.assertRaises(dataclasses.FrozenInstanceError):
            counts.selected = 4
        self.assertEqual(TestCounts(3, 2) + TestCounts(4, 4), TestCounts(7, 6))
        self.assertEqual(TestCounts(0, 0) + TestCounts(1, 1), TestCounts(1, 1))

    def test_counts_dark_factory_would_refuse_are_never_built(self):
        cases = (
            ("a negative selection", -1, 0),
            ("a negative report", 2, -1),
            ("a float", 1.0, 1),
            ("a string", "1", 1),
            ("a bool selection", True, 1),
            ("a bool report", 1, False),
            ("None", None, 0),
            ("more reported than selected", 2, 3),
        )
        for label, selected, reported in cases:
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    TestCounts(selected, reported)
                message = str(raised.exception)
                self.assertIn(f"selected={selected!r}", message)
                self.assertIn(f"reported={reported!r}", message)

    def test_equal_and_short_reports_are_built(self):
        self.assertEqual((TestCounts(5, 5).selected, TestCounts(5, 5).reported), (5, 5))
        self.assertEqual((TestCounts(5, 4).selected, TestCounts(5, 4).reported), (5, 4))

    def test_the_file_holds_exactly_the_three_fields(self):
        path = self.dir / "counts.json"
        attestation.write(path, TestCounts(5, 4))
        self.assertEqual(
            json.loads(path.read_text(encoding="utf-8")),
            {"schema": "df.verify-test-counts/1", "selected": 5, "reported": 4},
        )
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_the_write_replaces_an_existing_file(self):
        path = self.dir / "counts.json"
        path.write_text("stale", encoding="utf-8")
        attestation.write(path, TestCounts(1, 1))
        self.assertEqual(json.loads(path.read_text(encoding="utf-8"))["selected"], 1)
        self.assertEqual(os.listdir(self.dir), ["counts.json"])

    def test_a_directory_that_does_not_exist_is_an_error_and_creates_nothing(self):
        path = self.dir / "absent" / "counts.json"
        with self.assertRaises(OSError):
            attestation.write(path, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), [])

    def test_a_failed_replace_leaves_no_temporary_file(self):
        target = self.dir / "a-directory"
        target.mkdir()
        with self.assertRaises(OSError):
            attestation.write(target, TestCounts(1, 1))
        self.assertEqual(os.listdir(self.dir), ["a-directory"])
        self.assertEqual(os.listdir(target), [])


class TestNextestCounts(ReaderCase):
    """A pass's tests are its JUnit report's testcases, vouched for as the whole selection by exit 0 alone."""

    def report(self, text: str | None) -> Path:
        path = self.dir / "reify-confirm.xml"
        if text is not None:
            path.write_text(text, encoding="utf-8")
        return path

    def test_a_green_pass_reports_every_testcase(self):
        self.assertEqual(testcounts.nextest_counts(self.report(ALL_PASS_JUNIT), 0), TestCounts(1, 1))
        self.assertEqual(testcounts.nextest_counts(self.report(TWO_FAILURES_JUNIT), 0), TestCounts(3, 3))

    def test_a_red_pass_is_unknown(self):
        self.assert_unknown(testcounts.nextest_counts(self.report(TWO_FAILURES_JUNIT), 100), "100")

    def test_an_absent_report_is_unknown(self):
        path = self.report(None)
        self.assert_unknown(testcounts.nextest_counts(path, 0), str(path))

    def test_a_malformed_report_is_unknown(self):
        path = self.report(ALL_PASS_JUNIT[: len(ALL_PASS_JUNIT) // 2])
        self.assert_unknown(testcounts.nextest_counts(path, 0), str(path))


def event(pid: int, name: str, **fields) -> dict:
    return {"v": 1, "ts_ns": 1, "pid": pid, "event": name, **fields}


def run_start(pid: int, discovered) -> dict:
    return event(pid, "run_start", run_id="r", scope="all", branch="pool", discovered=discovered)


def member_finish(pid: int, member: str, attempt: int = 1, verdict: str = "PASS") -> dict:
    rc = None if verdict == "SKIP" else int(verdict == "FAIL")
    return event(pid, "member_finish", member=member, attempt=attempt, rc=rc, verdict=verdict)


def run_finish(pid: int, discovered: int) -> dict:
    return event(pid, "run_finish", discovered=discovered, failures=0, failed=[], flaky=[], skipped=[])


class TestRunAllCounts(ReaderCase):
    """The pool's members: selected is its run_start's discovered, reported each member that finished."""

    def events(self, *records: dict) -> Path:
        path = self.dir / "run-all.jsonl"
        path.write_text("".join(json.dumps(record) + "\n" for record in records), encoding="utf-8")
        return path

    def test_every_member_finished(self):
        path = self.events(
            run_start(7, 3),
            member_finish(7, "test_a.sh"),
            member_finish(7, "test_b.sh", 1, "FAIL"),
            member_finish(7, "test_c.sh"),
            member_finish(7, "test_b.sh", 2, "PASS"),
            run_finish(7, 3),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(3, 3))

    def test_an_unfinished_member_is_reported_short(self):
        path = self.events(run_start(7, 3), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh"))
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(3, 2))

    def test_a_member_subset_skip_is_reported(self):
        path = self.events(
            run_start(7, 2), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh", 0, "SKIP"),
            run_finish(7, 2),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(2, 2))

    def test_a_nested_runs_records_are_not_this_runs(self):
        path = self.events(
            run_start(7, 2),
            member_finish(7, "test_a.sh"),
            run_start(8, 5),
            member_finish(8, "test_x.sh"),
            member_finish(8, "test_y.sh"),
            run_finish(8, 5),
            member_finish(7, "test_b.sh"),
            run_finish(7, 2),
            member_finish(9, "test_z.sh"),
        )
        self.assertEqual(testcounts.run_all_counts(path), TestCounts(2, 2))

    def test_no_run_start_is_unknown(self):
        path = self.events(member_finish(7, "test_a.sh"))
        self.assert_unknown(testcounts.run_all_counts(path), str(path))

    def test_an_absent_file_is_unknown(self):
        path = self.dir / "never-written.jsonl"
        self.assert_unknown(testcounts.run_all_counts(path), str(path))

    def test_a_discovered_count_that_is_not_an_int_is_unknown(self):
        for discovered in ("3", None, True, 2.0):
            with self.subTest(discovered=discovered):
                path = self.events(run_start(7, discovered), member_finish(7, "test_a.sh"))
                self.assert_unknown(testcounts.run_all_counts(path), "discovered")

    def test_more_members_finished_than_discovered_is_unknown(self):
        path = self.events(run_start(7, 1), member_finish(7, "test_a.sh"), member_finish(7, "test_b.sh"))
        self.assert_unknown(testcounts.run_all_counts(path), str(path))


def vitest_module(project: str, module: str, collected: bool, selected: int, reported: int) -> dict:
    return {"project": project, "module": module, "collected": collected, "selected": selected, "reported": reported}


class TestVitestCounts(ReaderCase):
    """The gui reporter's lines, one per vitest run: the latest entry for a (project, module) wins."""

    def lines(self, *runs) -> Path:
        path = self.dir / "vitest.jsonl"
        text = "".join((run if isinstance(run, str) else json.dumps({"v": 1, "modules": run})) + "\n" for run in runs)
        path.write_text(text, encoding="utf-8")
        return path

    def test_one_run_sums_its_modules(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 3, 3), vitest_module("shared", "src/b.test.ts", True, 2, 1)]
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(5, 4))

    def test_a_module_is_keyed_by_its_project_too(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 1, 1), vitest_module("fresh", "src/a.test.ts", True, 2, 2)]
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(3, 3))

    def test_a_retry_replaces_the_modules_it_re_runs(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", True, 3, 3), vitest_module("shared", "src/b.test.ts", True, 2, 1)],
            [vitest_module("shared", "src/b.test.ts", True, 2, 2)],
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(5, 5))

    def test_a_module_last_left_uncollected_is_unknown(self):
        cases = (
            ("in its only run", ([vitest_module("shared", "src/a.test.ts", False, 0, 0)],)),
            (
                "in the retry",
                (
                    [vitest_module("shared", "src/a.test.ts", True, 3, 3)],
                    [vitest_module("shared", "src/a.test.ts", False, 0, 0)],
                ),
            ),
        )
        for label, runs in cases:
            with self.subTest(label):
                self.assert_unknown(testcounts.vitest_counts(self.lines(*runs)), "src/a.test.ts")

    def test_a_module_collected_by_the_retry_is_known(self):
        path = self.lines(
            [vitest_module("shared", "src/a.test.ts", False, 0, 0)],
            [vitest_module("shared", "src/a.test.ts", True, 4, 4)],
        )
        self.assertEqual(testcounts.vitest_counts(path), TestCounts(4, 4))

    def test_a_run_with_no_module_counts_nothing(self):
        self.assertEqual(testcounts.vitest_counts(self.lines([])), TestCounts(0, 0))

    def test_a_line_it_cannot_read_is_unknown(self):
        good = vitest_module("shared", "src/a.test.ts", True, 1, 1)
        cases = (
            ("not json", "{not json"),
            ("another version", json.dumps({"v": 2, "modules": [good]})),
            ("modules not a list", json.dumps({"v": 1, "modules": {}})),
            ("a string count", json.dumps({"v": 1, "modules": [{**good, "selected": "1"}]})),
            ("a bool count", json.dumps({"v": 1, "modules": [{**good, "reported": True}]})),
            ("a missing field", json.dumps({"v": 1, "modules": [{k: v for k, v in good.items() if k != "collected"}]})),
            ("more reported than selected", json.dumps({"v": 1, "modules": [{**good, "reported": 2}]})),
        )
        for label, line in cases:
            with self.subTest(label):
                path = self.lines([good], line)
                self.assert_unknown(testcounts.vitest_counts(path), str(path))

    def test_an_absent_or_empty_file_is_unknown(self):
        absent = self.dir / "never-written.jsonl"
        self.assert_unknown(testcounts.vitest_counts(absent), str(absent))
        empty = self.dir / "empty.jsonl"
        empty.write_text("", encoding="utf-8")
        self.assert_unknown(testcounts.vitest_counts(empty), str(empty))


class TestInfraLeafCounts(ReaderCase):
    """A selective leaf runs each regular file its glob matches, so a green loop reported every one."""

    GLOB = "tests/infra/test_a*.sh"

    def setUp(self):
        super().setUp()
        infra = self.dir / "tests" / "infra"
        infra.mkdir(parents=True)
        for name in ("test_a1.sh", "test_a2.sh", "test_b1.sh"):
            (infra / name).write_text("exit 0\n", encoding="utf-8")
        (infra / "test_a_directory.sh").mkdir()

    def test_a_green_loop_reports_every_regular_file(self):
        self.assertEqual(testcounts.infra_leaf_counts(self.GLOB, self.dir, 0), TestCounts(2, 2))

    def test_a_red_loop_is_unknown(self):
        self.assert_unknown(testcounts.infra_leaf_counts(self.GLOB, self.dir, 1), self.GLOB)

    def test_a_glob_matching_nothing_counts_nothing(self):
        self.assertEqual(testcounts.infra_leaf_counts("tests/infra/test_zz*.sh", self.dir, 0), TestCounts(0, 0))


class TestInfraScriptCounts(ReaderCase):
    """The static test check is one member, run when its guard file exists."""

    def test_a_present_guard_is_one_member(self):
        guard = self.dir / "sync_comments_test.sh"
        guard.write_text("exit 0\n", encoding="utf-8")
        self.assertEqual(testcounts.infra_script_counts(guard, 0), TestCounts(1, 1))

    def test_an_absent_or_non_file_guard_is_none(self):
        directory = self.dir / "a-directory"
        directory.mkdir()
        for guard in (self.dir / "absent.sh", directory):
            with self.subTest(guard=guard.name):
                self.assertEqual(testcounts.infra_script_counts(guard, 0), TestCounts(0, 0))

    def test_a_red_check_is_unknown(self):
        guard = self.dir / "sync_comments_test.sh"
        guard.write_text("exit 1\n", encoding="utf-8")
        self.assert_unknown(testcounts.infra_script_counts(guard, 1), str(guard))


class TestFirstRun(unittest.TestCase):
    """verify_events_lib.first_run: the first run_start's records through its run_finish, by its pid."""

    def test_the_first_runs_own_records(self):
        records = [
            member_finish(9, "test_early.sh"),
            run_start(7, 1),
            member_finish(8, "test_nested.sh"),
            member_finish(7, "test_a.sh"),
            run_finish(7, 1),
            member_finish(7, "test_after.sh"),
        ]
        self.assertEqual(verify_events_lib.first_run(records), [records[1], records[3], records[4]])

    def test_without_a_run_start_every_record(self):
        records = [member_finish(9, "test_a.sh"), member_finish(8, "test_b.sh")]
        self.assertEqual(verify_events_lib.first_run(records), records)


if __name__ == "__main__":
    unittest.main(verbosity=2)
