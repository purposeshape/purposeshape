#!/usr/bin/env python3
"""
test_run_all_output_lib.py — tests/infra/run_all_output_lib.sh, alone
(task 8689, run-all-runner δ).

The lib holds everything run_all.sh prints inside one member's block (the
header, the sanitized replay, the RESULT verdict), the Summary's FAILED-DETAIL
block, the out file's fail-detail and times sidecars, and the result tallies
the verdicts record (failures, failed_names, flaky_names,
member_subset_skipped).

Every case goes through run_all_lib_probe.run_lib: a fresh strict bash that
sources only this lib and calls its functions with arguments, so any read of
a run_all.sh global on an exercised path aborts the case. member_finish
records are read through scripts/verify_events_lib.read_events and
verify_events.select, never an ad-hoc parse of the channel.

The only time bound is the probe's hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_output_lib.sh.
"""

import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))
from run_all_lib_probe import run_lib  # noqa: E402  (imported after sys.path manipulation)
from verify_events import select  # noqa: E402
from verify_events_lib import read_events  # noqa: E402

LIB = INFRA_DIR / "run_all_output_lib.sh"

MARKER_LINES = (
    "@@REIFY_CLOCK_STOP@@\n"
    "@@REIFY_SLOT_TIMEOUT@@ reason=x\n"
    "lib_test_semaphore.sh: failed to acquire test slot within 0s\n"
)
SANITIZED_FRAGMENTS = (
    "@@REIFY_QUOTED_CLOCK_STOP@@",
    "@@REIFY_QUOTED_SLOT_TIMEOUT@@",
    "lib_test_semaphore.sh[quoted]: failed to acquire",
)
LIVE_FRAGMENTS = (
    "@@REIFY_CLOCK_",
    "@@REIFY_SLOT_",
    "lib_test_semaphore.sh: failed to acquire",
)


class OutputLib(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-output-lib.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(self._tmp.name)

    def write(self, name, text):
        path = self.base / name
        path.write_text(text, encoding="utf-8")
        return path

    def run_ok(self, body, *args, **kw):
        proc = run_lib(LIB, body, *args, **kw)
        self.assertEqual(proc.returncode, 0, f"rc={proc.returncode} stderr={proc.stderr!r}")
        return proc

    def assert_sanitized(self, text):
        for fragment in SANITIZED_FRAGMENTS:
            self.assertIn(fragment, text)
        for fragment in LIVE_FRAGMENTS:
            self.assertNotIn(fragment, text)

    def member_finishes(self, log):
        return select(read_events(log), event="member_finish")

    # ── Sourcing ─────────────────────────────────────────────────────────
    def test_sourcing_alone_is_clean(self):
        proc = self.run_ok(":")
        self.assertEqual(proc.stderr, "")
        self.assertEqual(proc.stdout, "")

    def test_sourcing_twice_is_a_no_op(self):
        proc = self.run_ok('failures=5; source "$1"; echo "$failures"', LIB)
        self.assertEqual(proc.stdout, "5\n")
        self.assertEqual(proc.stderr, "")

    # ── The sanitizer chain's three application sites ────────────────────
    def test_emit_sanitized_rewrites_every_marker_family(self):
        out = self.write("m.out", MARKER_LINES)
        proc = self.run_ok('_ra_emit_sanitized "$1" m.sh', out)
        self.assert_sanitized(proc.stdout)
        self.assertEqual(
            proc.stderr.count(
                "INFO: run_all.sh neutralized 1 captured slot-deadline line(s) from m.sh"),
            1, proc.stderr)

    def test_emit_sanitized_of_a_missing_file_is_silent(self):
        proc = self.run_ok('_ra_emit_sanitized "$1" m.sh', self.base / "absent.out")
        self.assertEqual(proc.stdout, "")
        self.assertEqual(proc.stderr, "")

    def test_sanitize_stream_rewrites_stdin(self):
        proc = self.run_ok("_ra_sanitize_stream", stdin=MARKER_LINES)
        self.assert_sanitized(proc.stdout)

    def test_collect_fail_detail_keeps_fail_lines_sanitized(self):
        out = self.write("m.out", (
            "  FAIL: a\n"
            "HARNESS_X FAIL k=v\n"
            "  RESULT: FAIL (n)\n"
            "ok\n"
            "  FAIL: saw @@REIFY_CLOCK_STOP@@\n"
        ))
        proc = self.run_ok('_ra_collect_fail_detail "$1"', out)
        self.assertEqual(proc.stdout.splitlines(), [
            "  FAIL: a",
            "HARNESS_X FAIL k=v",
            "  FAIL: saw @@REIFY_QUOTED_CLOCK_STOP@@",
        ])

    # ── Recorder: FAIL ───────────────────────────────────────────────────
    def test_fail_verdict_tallies_and_detail_block(self):
        out = self.write("m.out", "noise\n  FAIL: a\n")
        proc = self.run_ok(
            '_ra_write_fail_detail "$1" 1; '
            '_ra_record_result m.sh 1 "$1"; '
            'echo "failures=$failures"; '
            'echo "failed=${failed_names[*]}"; '
            '_ra_emit_fail_detail m.sh',
            out)
        self.assertEqual(proc.stdout.splitlines(), [
            "  RESULT: FAIL (m.sh)",
            "failures=1",
            "failed=m.sh",
            "--- FAILED-DETAIL: m.sh ---",
            "  FAIL: a",
            "--- END FAILED-DETAIL: m.sh ---",
        ])

    def test_fail_detail_is_bounded_in_both_projections(self):
        out = self.write("m.out", "  FAIL: one\n  FAIL: two\n  FAIL: three\n")
        log = self.base / "events.jsonl"
        proc = self.run_ok(
            '_ra_write_fail_detail "$1" 1; '
            '_ra_record_result m.sh 1 "$1"; '
            '_ra_emit_fail_detail m.sh',
            out,
            REIFY_RUN_ALL_FAIL_DETAIL_MAX="2",
            REIFY_VERIFY_EVENT_LOG=str(log))
        lines = proc.stdout.splitlines()
        start = lines.index("--- FAILED-DETAIL: m.sh ---")
        self.assertEqual(lines[start + 1:], [
            "... (1 earlier FAIL line(s) omitted; see per-test output above) ...",
            "  FAIL: two",
            "  FAIL: three",
            "--- END FAILED-DETAIL: m.sh ---",
        ])
        (record,) = self.member_finishes(log)
        self.assertEqual(record["verdict"], "FAIL")
        self.assertEqual(record["fail_detail"], ["  FAIL: two", "  FAIL: three"])
        self.assertEqual(record["fail_detail_omitted"], 1)

    def test_write_fail_detail_on_a_pass_removes_the_sidecar(self):
        out = self.write("m.out", "  FAIL: stale\n")
        proc = self.run_ok(
            '_ra_write_fail_detail "$1" 1; '
            'd="$(_ra_fail_detail_file "$1")"; [ -f "$d" ] && echo present; '
            '_ra_write_fail_detail "$1" 0; [ -e "$d" ] || echo removed',
            out)
        self.assertEqual(proc.stdout.splitlines(), ["present", "removed"])

    # ── Recorder: PASS, flaky, times ─────────────────────────────────────
    def test_pass_verdict_leaves_failures_at_zero(self):
        out = self.write("m.out", "ok\n")
        proc = self.run_ok('_ra_record_result m.sh 0 "$1"; echo "failures=$failures"', out)
        self.assertEqual(proc.stdout.splitlines(), ["  RESULT: PASS (m.sh)", "failures=0"])

    def test_retried_pass_is_flaky(self):
        out = self.write("m.out", "ok\n")
        log = self.base / "events.jsonl"
        proc = self.run_ok(
            '_ra_record_result m.sh 0 "$1" --retried; '
            'echo "flaky=${flaky_names[*]}"; echo "failures=$failures"',
            out, REIFY_VERIFY_EVENT_LOG=str(log))
        self.assertEqual(proc.stdout.splitlines(), [
            "  RESULT: PASS (m.sh) [flaky: passed on serial retry]",
            "flaky=m.sh",
            "failures=0",
        ])
        (record,) = self.member_finishes(log)
        self.assertEqual(record["verdict"], "FLAKY_PASS")
        self.assertEqual(record["attempt"], 2)

    def test_times_sidecar_reaches_the_record(self):
        out = self.write("m.out", "ok\n")
        log = self.base / "events.jsonl"
        self.run_ok(
            '_ra_write_times "$1" 5 1000000 3000000; _ra_record_result m.sh 0 "$1"',
            out, REIFY_VERIFY_EVENT_LOG=str(log))
        (record,) = self.member_finishes(log)
        self.assertEqual(record["duration_ms"], 2)
        self.assertEqual(
            (record["queued_ns"], record["started_ns"], record["ended_ns"]),
            (5, 1000000, 3000000))

    def test_non_integer_rc_is_a_usage_error(self):
        out = self.write("m.out", "ok\n")
        proc = run_lib(LIB, '_ra_record_result m.sh x "$1"', out)
        self.assertEqual(proc.returncode, 64, proc.stderr)
        self.assertIn("_ra_record_result", proc.stderr)

    # ── Framing ──────────────────────────────────────────────────────────
    def test_subset_skip_framing_and_tally(self):
        proc = self.run_ok(
            '_ra_record_subset_skip m.sh; echo "skipped=${member_subset_skipped[*]}"')
        self.assertEqual(proc.stdout.splitlines(), [
            "",
            "--- Skipped (member-subset): m.sh ---",
            "  RESULT: SKIP (m.sh)",
            "skipped=m.sh",
        ])

    def test_member_header(self):
        proc = self.run_ok("_ra_emit_member_header m.sh")
        self.assertEqual(proc.stdout, "\n--- Running: m.sh ---\n")

    def test_replay_of_a_retried_member_frames_both_attempts(self):
        first = self.write("m.a1.out", "first @@REIFY_CLOCK_STOP@@\n")
        second = self.write("m.out", "second @@REIFY_SLOT_TIMEOUT@@\n")
        proc = self.run_ok(
            "_ra_replay_member m.sh \"$1\" --retried \"$2\" 'concurrent pool'",
            second, first)
        self.assertEqual(proc.stdout.splitlines(), [
            "--- attempt 1 (concurrent pool) ---",
            "first @@REIFY_QUOTED_CLOCK_STOP@@",
            "--- attempt 2 (serial retry) ---",
            "second @@REIFY_QUOTED_SLOT_TIMEOUT@@",
        ])

    def test_replay_with_a_bad_label_is_a_usage_error(self):
        first = self.write("m.a1.out", "first\n")
        second = self.write("m.out", "second\n")
        proc = run_lib(LIB, '_ra_replay_member m.sh "$1" --retried "$2" elsewhere',
                       second, first)
        self.assertEqual(proc.returncode, 64, proc.stderr)
        self.assertIn("_ra_replay_member", proc.stderr)


if __name__ == "__main__":
    unittest.main()
