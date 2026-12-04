#!/usr/bin/env python3
"""In-process unit oracle for scripts/jobserver-balancer.py.

The daemon's process-level behaviour (FIFO seeding, transfers under a live
poll loop, env validation by spawn) is tested by test_jobserver_balancer.sh.
This file loads the module once and calls its pure functions directly.

Stdlib unittest only: /usr/bin/python3, the interpreter the gate reaches, has
no pytest. Run directly or via the test_jobserver_balancer_units.sh wrapper.
"""

import contextlib
import fcntl
import importlib.util
import io
import os
import stat
import struct
import sys
import tempfile
import termios
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
BALANCER = REPO_ROOT / "scripts" / "jobserver-balancer.py"


def _load_balancer():
    spec = importlib.util.spec_from_file_location("jobserver_balancer", BALANCER)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {BALANCER}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    # The module reads its configuration from env at import: scrub every
    # override so the default constants asserted below are the module's own.
    with mock.patch.dict(os.environ):
        for key in [k for k in os.environ if k.startswith("REIFY_JOBSERVER_")]:
            del os.environ[key]
        spec.loader.exec_module(module)
    return module


jb = _load_balancer()


def _fionread(fd):
    buf = struct.pack("i", 0)
    return struct.unpack("i", fcntl.ioctl(fd, termios.FIONREAD, buf))[0]


class TransferBurstTest(unittest.TestCase):
    def _fifo_pair(self, donor_tokens):
        tmp = tempfile.TemporaryDirectory(prefix="test-burst-")
        self.addCleanup(tmp.cleanup)
        fds = []
        for name in ("donor", "recipient"):
            path = os.path.join(tmp.name, name)
            os.mkfifo(path)
            fd = os.open(path, os.O_RDWR | os.O_NONBLOCK)
            self.addCleanup(os.close, fd)
            fds.append(fd)
        donor, recipient = fds
        os.write(donor, b"+" * donor_tokens)
        return donor, recipient

    def test_burst_larger_than_supply_drains_the_donor(self):
        donor, recipient = self._fifo_pair(5)
        before = _fionread(donor) + _fionread(recipient)
        moved = jb.transfer_burst(donor, recipient, 9)
        self.assertEqual(moved, 5)
        self.assertEqual(_fionread(donor), 0)
        self.assertEqual(_fionread(recipient), 5)
        self.assertEqual(_fionread(donor) + _fionread(recipient), before)

    def test_burst_smaller_than_supply_moves_exactly_max_count(self):
        donor, recipient = self._fifo_pair(6)
        before = _fionread(donor) + _fionread(recipient)
        moved = jb.transfer_burst(donor, recipient, 3)
        self.assertEqual(moved, 3)
        self.assertEqual(_fionread(donor), 3)
        self.assertEqual(_fionread(recipient), 3)
        self.assertEqual(_fionread(donor) + _fionread(recipient), before)

    def test_tokens_are_conserved_across_successive_bursts(self):
        donor, recipient = self._fifo_pair(4)
        moved = jb.transfer_burst(donor, recipient, 2)
        moved += jb.transfer_burst(donor, recipient, 2)
        self.assertEqual(moved, 4)
        self.assertEqual(_fionread(donor) + _fionread(recipient), 4)


TOKENS = 8
BASELINE_TASK = max(1, TOKENS // 4)
BASELINE_MERGE = TOKENS - BASELINE_TASK


def _decide(free_merge, free_task, *, epsilon, idle_ticks, idle_threshold):
    action, count = jb.decide(
        free_merge=free_merge, free_task=free_task,
        tokens=TOKENS, baseline_merge=BASELINE_MERGE,
        baseline_task=BASELINE_TASK, epsilon=epsilon,
        idle_ticks=idle_ticks, idle_threshold=idle_threshold,
    )
    return action, count


class DecideMergeDemandedTest(unittest.TestCase):
    EPSILON = 1
    THRESHOLD = 5

    def test_empty_merge_pool_takes_all_task_spare(self):
        for k in range(1, TOKENS):
            with self.subTest(free_task=k):
                got = _decide(0, k, epsilon=self.EPSILON, idle_ticks=0,
                              idle_threshold=self.THRESHOLD)
                self.assertEqual(got, ("t2m", k))

    def test_empty_merge_pool_never_gives_back(self):
        for free_task in range(0, TOKENS + 1):
            for idle_ticks in (0, self.THRESHOLD - 1, self.THRESHOLD,
                               self.THRESHOLD + 2):
                with self.subTest(free_task=free_task, idle_ticks=idle_ticks):
                    action, _ = _decide(0, free_task, epsilon=self.EPSILON,
                                        idle_ticks=idle_ticks,
                                        idle_threshold=self.THRESHOLD)
                    self.assertNotEqual(action, "m2t")


class DecideGiveBackTest(unittest.TestCase):
    THRESHOLD = 5
    HELD_BY_TASK_CONSUMER = 2

    def _decide(self, free_merge, free_task):
        return _decide(free_merge, free_task, epsilon=jb.EPSILON,
                       idle_ticks=0, idle_threshold=self.THRESHOLD)

    def test_epsilon_is_a_positive_int(self):
        self.assertIsInstance(jb.EPSILON, int)
        self.assertGreaterEqual(jb.EPSILON, 1)

    def test_give_back_retains_epsilon_in_merge(self):
        for m in range(jb.EPSILON + 1, TOKENS - self.HELD_BY_TASK_CONSUMER):
            with self.subTest(free_merge=m):
                self.assertEqual(self._decide(m, 0), ("m2t", m - jb.EPSILON))

    def test_merge_at_epsilon_gives_nothing_back(self):
        self.assertEqual(self._decide(jb.EPSILON, 0), ("none", 0))

    def test_both_pools_empty_is_contention(self):
        self.assertEqual(self._decide(0, 0), ("none", 0))


class DecideIdleTest(unittest.TestCase):
    EPSILON = 1

    def test_idle_reset_ticks_is_a_positive_int(self):
        self.assertIsInstance(jb.IDLE_RESET_TICKS, int)
        self.assertGreaterEqual(jb.IDLE_RESET_TICKS, 1)

    def test_idle_and_contention_cases(self):
        thresh = jb.IDLE_RESET_TICKS
        cases = [
            ("idle, window not elapsed", 6, 2, thresh - 1, ("none", 0)),
            ("idle, elapsed, merge-heavy", 8, 0, thresh, ("m2t", 2)),
            ("idle, elapsed, task-heavy", 2, 6, thresh, ("t2m", 4)),
            ("idle, elapsed, at baseline", 6, 2, thresh, ("none", 0)),
            ("contention", 0, 0, 0, ("none", 0)),
        ]
        for name, free_merge, free_task, idle_ticks, want in cases:
            with self.subTest(name):
                got = _decide(free_merge, free_task, epsilon=self.EPSILON,
                              idle_ticks=idle_ticks, idle_threshold=thresh)
                self.assertEqual(got, want)


class ReadPressureTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-psi-")
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name

    def _fixture(self, name, text):
        path = os.path.join(self.dir, name)
        with open(path, "w") as f:
            f.write(text)
        return path

    def test_reads_avg10_of_the_some_line(self):
        path = self._fixture(
            "psi",
            "some avg10=73.21 avg60=12.34 avg300=5.00 total=123456\n"
            "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
        )
        result = jb.read_pressure(path)
        self.assertIsInstance(result, float)
        self.assertAlmostEqual(result, 73.21, delta=1e-6)

    def test_missing_file_fails_open(self):
        self.assertIsNone(jb.read_pressure(os.path.join(self.dir, "absent")))

    def test_file_without_some_line_fails_open(self):
        path = self._fixture("garbage",
                             "this is not a psi file\nno some line here\n")
        self.assertIsNone(jb.read_pressure(path))

    def test_default_proc_path(self):
        self.assertIsInstance(jb.PSI_PROC_PATH, str)
        self.assertEqual(jb.PSI_PROC_PATH, "/proc/pressure/cpu")


class PressureDecideTest(unittest.TestCase):
    HOLD = 50.0
    RELEASE = 40.0
    MAX = 8

    def _pd(self, avg10, free_task, held_back):
        return jb.pressure_decide(avg10, self.HOLD, self.RELEASE, free_task,
                                  held_back, self.MAX)

    def _check_table(self, avg10, cases):
        for free_task, held_back, want in cases:
            with self.subTest(avg10=avg10, free_task=free_task,
                              held_back=held_back):
                self.assertEqual(self._pd(avg10, free_task, held_back), want)

    def test_constants(self):
        self.assertIsInstance(jb.PRESSURE_HOLD_THRESHOLD, float)
        self.assertIsInstance(jb.PRESSURE_RELEASE_THRESHOLD, float)
        self.assertLess(jb.PRESSURE_RELEASE_THRESHOLD,
                        jb.PRESSURE_HOLD_THRESHOLD)
        self.assertIsInstance(jb.MAX_HELD_BACK, int)
        self.assertGreaterEqual(jb.MAX_HELD_BACK, 0)

    def test_high_pressure_holds_within_headroom(self):
        self._check_table(99.0, [
            (5, 3, ("hold", min(5, self.MAX - 3))),
            (3, 5, ("hold", min(3, self.MAX - 5))),
            (2, 7, ("hold", min(2, self.MAX - 7))),
            (0, 3, ("none", 0)),
            (5, 8, ("none", 0)),
            (0, 8, ("none", 0)),
        ])

    def test_low_pressure_releases_the_reservoir(self):
        self._check_table(10.0, [
            (5, 3, ("release", 3)),
            (5, 5, ("release", 5)),
            (5, 0, ("none", 0)),
            (0, 3, ("release", 3)),
        ])

    def test_hysteresis_band_takes_no_action(self):
        for avg10 in (40.0, 44.5, 49.0):
            self._check_table(avg10, [(5, hb, ("none", 0)) for hb in (0, 3, 8)])

    def test_unreadable_pressure_releases_and_never_holds(self):
        cases = [
            (5, 3, ("release", 3)),
            (0, 5, ("release", 5)),
            (5, 0, ("none", 0)),
        ]
        self._check_table(None, cases)
        for free_task, held_back, _ in cases:
            action, _ = self._pd(None, free_task, held_back)
            self.assertNotEqual(action, "hold")


class SuppressGivebackTest(unittest.TestCase):
    RELEASE = 40.0

    def _check(self, avg10, held_back, want):
        with self.subTest(avg10=avg10, held_back=held_back):
            self.assertIs(jb.suppress_giveback(avg10, self.RELEASE, held_back),
                          want)

    def test_pressure_at_or_above_release_suppresses(self):
        for avg10 in (40.0, 45.0, 99.0, 50.0):
            self._check(avg10, 0, True)

    def test_low_pressure_and_empty_reservoir_allow_give_back(self):
        for avg10 in (0.0, 10.0, 39.9):
            self._check(avg10, 0, False)

    def test_non_empty_reservoir_suppresses_under_low_pressure(self):
        for avg10 in (0.0, 10.0, 39.9):
            for held_back in (1, 3, 8):
                self._check(avg10, held_back, True)

    def test_unreadable_pressure_and_empty_reservoir_allow_give_back(self):
        self._check(None, 0, False)

    def test_non_empty_reservoir_suppresses_under_unreadable_pressure(self):
        for held_back in (1, 3, 8):
            self._check(None, held_back, True)


class ReadBootIdTest(unittest.TestCase):
    def test_unreadable_path_returns_the_dash_sentinel(self):
        self.assertEqual(
            jb.read_boot_id("/nonexistent/path/does-not-exist-5146"), "-")


class WriteOwnerStampTest(unittest.TestCase):
    def test_unwritable_path_warns_instead_of_raising(self):
        captured = io.StringIO()
        with contextlib.redirect_stderr(captured):
            jb.write_owner_stamp("/nonexistent/path/does-not-exist-5146/fifo",
                                 1234, "-")
        self.assertIn("WARNING", captured.getvalue())


class MakeFifoTest(unittest.TestCase):
    def test_removes_stale_owner_stamp_sidecars(self):
        with tempfile.TemporaryDirectory() as d:
            fifo = os.path.join(d, "fifo")
            stamp = fifo + jb.OWNER_STAMP_SUFFIX
            stamp_tmp = stamp + ".tmp"
            with open(stamp, "w") as f:
                f.write("999999999 stale-boot\n")
            with open(stamp_tmp, "w") as f:
                f.write("partial-write")

            jb.make_fifo(fifo)

            self.assertFalse(os.path.exists(stamp))
            self.assertFalse(os.path.exists(stamp_tmp))
            self.assertTrue(stat.S_ISFIFO(os.stat(fifo).st_mode))


if __name__ == "__main__":
    unittest.main()
