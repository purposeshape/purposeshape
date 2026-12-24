#!/usr/bin/env python3
"""
test_cpu_gov_instrument.py — unit tests for tests/infra/cpu_gov_instrument.py,
the measurement instrument of the cpu-load-governance gate
(tests/infra/test_cpu_load_governance.sh).

Covers the pure analyzers as functions and the samplers through the CLI verbs
the bash harness calls, against tempfile fixtures. Hermetic: no live PSI,
cgroup or /proc read, and no CPU burn.

The only time-related check is an ordering one (a second stamp is greater
than the first); no case asserts an elapsed bound.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_cpu_gov_instrument.sh.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
import cpu_gov_instrument as cgi  # noqa: E402  (imported after sys.path manipulation)

INSTRUMENT = INFRA_DIR / "cpu_gov_instrument.py"

QUIET_PSI = (
    "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\n"
    "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n"
)


def run_verb(*args: str) -> subprocess.CompletedProcess:
    """Run one instrument CLI verb; returns the completed process (text mode)."""
    return subprocess.run(
        [sys.executable, str(INSTRUMENT), *args],
        capture_output=True,
        text=True,
        check=False,
    )


class TempDirCase(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-cpu-gov-instrument.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(self._tmp.name)

    def write(self, name: str, text: str) -> Path:
        path = self.base / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path


class BusyFraction(unittest.TestCase):
    def test_half_busy_on_eight_cores(self):
        frac, cores = cgi.busy_fraction(
            "cpu  0 0 0 1000 0 0 0 0 0 0", "cpu  500 0 0 1500 0 0 0 0 0 0", 8
        )
        self.assertAlmostEqual(frac, 0.5, delta=0.01)
        self.assertAlmostEqual(cores, 4.0, delta=0.01)

    def test_identical_snapshots_are_idle(self):
        stat = "cpu  0 0 0 1000 0 0 0 0 0 0"
        self.assertEqual(cgi.busy_fraction(stat, stat, 8), (0.0, 0.0))

    def test_nproc_is_a_positive_int(self):
        self.assertIsInstance(cgi.NPROC, int)
        self.assertGreaterEqual(cgi.NPROC, 1)


class FairShareFloor(unittest.TestCase):
    def test_active_over_cores(self):
        self.assertAlmostEqual(cgi.fair_share_floor(48, 32), 1.5, places=9)
        self.assertAlmostEqual(cgi.fair_share_floor(32, 32), 1.0, places=9)
        self.assertAlmostEqual(cgi.fair_share_floor(16, 32), 0.5, places=9)

    def test_zero_cores_is_degenerate_zero(self):
        self.assertEqual(cgi.fair_share_floor(16, 0), 0.0)


class SlowdownWithinBound(unittest.TestCase):
    def test_band(self):
        cases = [
            ((1.6, 1.5, 4), True),
            ((2.0, 1.5, 4), True),
            ((12.0, 1.5, 4), False),
            ((0.5, 1.5, 4), False),
            ((7.0, 1.5, 4), False),
            ((6.0, 1.5, 4), True),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.slowdown_within_bound(*args), want)


class ShareGeProportional(unittest.TestCase):
    def test_cases(self):
        cases = [
            ((75, 25, 300, 100, 0.05), True),
            ((60, 40, 300, 100, 0.05), False),
            ((70, 30, 300, 100, 0.05), True),
            ((0, 0, 300, 100, 0.05), False),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.share_ge_proportional(*args), want)


class PsiBelowBand(unittest.TestCase):
    def test_cases(self):
        cases = [
            ((40.0, 50.0), True),
            ((60.0, 50.0), False),
            ((50.0, 50.0), False),
            ((0.0, 50.0), True),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.psi_below_band(*args), want)


class StallFractionContended(unittest.TestCase):
    def test_cases(self):
        cases = [
            ((0, 900000, 1000000, 0.5), True),
            ((0, 100000, 1000000, 0.5), False),
            ((0, 500000, 1000000, 0.5), True),
            ((500000, 100000, 1000000, 0.5), False),
            ((0, 900000, 0, 0.5), False),
            ((1000000, 1000000, 1000000, 0.5), False),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.stall_fraction_contended(*args), want)


class CliSamplers(TempDirCase):
    def test_psi_avg10_reads_a_quiet_fixture(self):
        proc = run_verb("psi-avg10", str(self.write("psi", QUIET_PSI)))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout.strip(), "0.0")

    def test_psi_some_total_reads_the_total(self):
        fixture = self.write(
            "stall",
            "some avg10=0.00 avg60=0.00 avg300=0.00 total=123456\n"
            "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
        )
        proc = run_verb("psi-some-total", str(fixture))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout.strip(), "123456")

    def test_psi_some_total_without_a_total_is_unavailable(self):
        fixture = self.write(
            "malformed",
            "some avg10=0.00 avg60=0.00 avg300=0.00\n"
            "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
        )
        proc = run_verb("psi-some-total", str(fixture))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout.strip(), "unavailable")

    def test_cgroup_usage_stamped_prints_usage_and_stamp(self):
        stat = self.write("cg/cpu.stat", "usage_usec 424242\nuser_usec 1\nsystem_usec 2\n")
        proc = run_verb("cgroup-usage-stamped", str(stat))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertRegex(proc.stdout.strip(), r"^424242 [0-9]+$")

    def test_cgroup_usage_stamped_on_an_absent_path_is_unavailable(self):
        proc = run_verb("cgroup-usage-stamped", str(self.base / "absent" / "cpu.stat"))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout.strip(), "unavailable")

    def test_cgroup_usage_stamped_stamps_an_advancing_clock(self):
        stat = self.write("cg/cpu.stat", "usage_usec 424242\n")
        first = run_verb("cgroup-usage-stamped", str(stat))
        second = run_verb("cgroup-usage-stamped", str(stat))
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(second.returncode, 0, second.stderr)
        first_stamp = int(first.stdout.split()[1])
        second_stamp = int(second.stdout.split()[1])
        self.assertGreater(second_stamp, first_stamp)

    def test_busy_fraction_on_identical_snapshots(self):
        stat = self.write("stat", "cpu  100 0 50 800 10 0 0 0 0 0\n")
        proc = run_verb("busy-fraction", str(stat), str(stat))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        fields = proc.stdout.split()
        self.assertEqual(len(fields), 2, proc.stdout)
        for field in fields:
            float(field)


if __name__ == "__main__":
    unittest.main()
