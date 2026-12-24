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

import dataclasses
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


class Parsers(unittest.TestCase):
    def test_parse_decimal_accepts_non_negative_decimals(self):
        cases = [("0", 0.0), ("2.75", 2.75), ("3.", 3.0), (".5", 0.5), ("57", 57.0)]
        for text, want in cases:
            with self.subTest(text=text):
                self.assertEqual(cgi.parse_decimal(text), want)

    def test_parse_decimal_rejects_everything_else(self):
        for text in ("", "unavailable", "abc", "-1", "nan", "1e3", "1.2.3", "."):
            with self.subTest(text=text):
                self.assertIsNone(cgi.parse_decimal(text))

    def test_parse_count(self):
        self.assertEqual(cgi.parse_count("0"), 0)
        self.assertEqual(cgi.parse_count("124"), 124)
        for text in ("", "1.0", "-1", "abc", "0\n0", "2x"):
            with self.subTest(text=text):
                self.assertIsNone(cgi.parse_count(text))

    def test_exited_zero_reads_only_an_exact_zero(self):
        for rc in (0, "0", "00"):
            with self.subTest(rc=rc):
                self.assertIs(cgi.exited_zero(rc), True)
        for rc in (1, "124", "", "unavailable", "-0", "0\n0"):
            with self.subTest(rc=rc):
                self.assertIs(cgi.exited_zero(rc), False)

    def test_parse_stamped_sample(self):
        self.assertEqual(
            cgi.parse_stamped_sample("1000000 5000000"),
            cgi.StampedSample(usage_us=1000000, stamp_us=5000000),
        )
        for text in ("", "unavailable", "123", "abc 5000000", "1000000 5000000 9", "1.5 2"):
            with self.subTest(text=text):
                self.assertIsNone(cgi.parse_stamped_sample(text))


class MeasureWindow(unittest.TestCase):
    """Ports ROW1-1-WINDOW-VACUITY-1..8c and ROW2-1-BAND-WINDOW-VACUITY-1..5."""

    def assertWindow(self, got, delta_us, window_us, saturation):
        self.assertIsNotNone(got)
        self.assertEqual(got.delta_us, delta_us)
        self.assertEqual(got.window_us, window_us)
        self.assertAlmostEqual(got.saturation, saturation, places=6)

    def test_divides_by_the_measured_window(self):
        # 6.0 CPU-s over a MEASURED 3.6 s window on 2 cores; a nominal 3 s
        # budget would have read 1.0 and hidden the deficit.
        self.assertWindow(
            cgi.measure_window("1000000 5000000", "7000000 8600000", 2),
            6000000, 3600000, 0.833333,
        )
        self.assertWindow(cgi.measure_window("0 0", "6000000 3000000", 2), 6000000, 3000000, 1.0)

    def test_band_window_fraction(self):
        # 14.0 CPU-s over a measured 10 s window on 2 cores reads 0.7 (starved).
        self.assertWindow(cgi.measure_window("0 0", "14000000 10000000", 2), 14000000, 10000000, 0.7)

    def test_counter_wrap_clamps_delta_to_zero(self):
        self.assertWindow(cgi.measure_window("9000000 1000000", "100 4000000", 2), 0, 3000000, 0.0)

    def test_unusable_inputs_give_none(self):
        good_before, good_after = "1000000 5000000", "7000000 8600000"
        cases = [
            ("unavailable", "6000000 3000000", 2),
            ("0 0", "unavailable", 2),
            ("100 5000000", "200 5000000", 2),  # non-advancing stamp
            ("123", "6000000 3000000", 2),  # one field
            ("abc 5000000", "6000000 8000000", 2),
            (good_before, "abc 8600000", 2),
            ("1000000 5000000 9", good_after, 2),  # three fields
            (good_before, good_after, "x"),
            (good_before, good_after, "2x"),
            (good_before, good_after, 0),
        ]
        for before, after, cores in cases:
            with self.subTest(before=before, after=after, cores=cores):
                self.assertIsNone(cgi.measure_window(before, after, cores))


class ProbeSample(unittest.TestCase):
    """Ports ROW3-1-BASE-SAMPLE-VACUITY-1..8."""

    def test_unusable_probes_give_none(self):
        cases = [(124, ""), (1, "1.000000"), (0, ""), (0, "0.000000"), (0, "abc"), ("", "2.0"), ("abc", "2.0")]
        for rc, raw in cases:
            with self.subTest(rc=rc, raw=raw):
                self.assertIsNone(cgi.probe_sample(rc, raw))

    def test_a_genuine_baseline_passes_through(self):
        self.assertEqual(cgi.probe_sample(0, "2.750000"), 2.75)
        self.assertEqual(cgi.probe_sample("0", "2.750000"), 2.75)


class SlowdownBand(unittest.TestCase):
    def test_band(self):
        band = cgi.SlowdownBand
        cases = [
            ((3.0, 1.5, 4), band.WITHIN),
            ((6.0, 1.5, 4), band.WITHIN),  # `<=` k*floor is inclusive
            ((7.0, 1.5, 4), band.ABOVE_BOUND),
            ((10.5, 40, 4), band.ABOVE_BOUND),  # the ceiling alone binds
            ((10.0, 40, 4), band.ABOVE_BOUND),  # strict `<` ceiling
            ((0.5, 1.5, 4), band.BELOW_FLOOR),
            ((1.6, 1.5, 4), band.WITHIN),
            ((12.0, 1.5, 4), band.ABOVE_BOUND),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.slowdown_band(*args), want)

    def test_ceiling_constant(self):
        self.assertEqual(cgi.SLOWDOWN_CEILING, 10.0)


class Avg10Contended(unittest.TestCase):
    def test_cases(self):
        cases = [(90.0, True), (99, True), (89.99, False), (None, False)]
        for avg10, want in cases:
            with self.subTest(avg10=avg10):
                self.assertIs(cgi.avg10_contended(avg10), want)


class ForeignLoad(unittest.TestCase):
    """Ports ROW3-1-FOREIGN-LOAD-VACUITY-1..6."""

    def test_cases(self):
        cases = [
            ((True, True, 0.5), True),
            ((True, True, 0.95), False),
            ((True, False, 0.5), False),
            ((False, True, 0.5), False),
            ((True, True, None), False),
            ((True, True, 0.85), False),  # strict `<` at the floor
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.is_foreign_load(*args), want)

    def test_floor_is_a_parameter(self):
        self.assertIs(cgi.is_foreign_load(True, True, 0.5, 0.4), False)


# Defaults case: 3 active sources on 2 confine cores, K 4 => floor 1.5, bound 6.0.
# A starved slice window (0.5 of 2 cores over 10 s) and a quiet avg10 unless a
# case overrides them.
ROW3_DEFAULTS = dict(
    t_base_rc="0",
    t_base_raw="3.000000",
    t_mix_rc="0",
    t_mix_raw="9.000000",
    active=3,
    cores=2,
    k=4,
    avg10="30",
    avg10_rc="0",
    usage_before="0 0",
    usage_after="10000000 10000000",
    saturation_floor=0.85,
)


def row3(**overrides):
    return cgi.row3_verdict(**{**ROW3_DEFAULTS, **overrides})


class Row3Verdict(unittest.TestCase):
    """Ports ROW3-1-UNUSABLE-VACUITY-1..8 and ROW3-1-CONTENDED-VACUITY-1..5."""

    def assertVerdict(self, verdict, outcome, reason=None):
        self.assertIs(verdict.outcome, outcome, verdict.line())
        if reason is not None:
            self.assertIs(verdict.reason, reason, verdict.line())

    def test_unusable_probes_skip(self):
        cases = [
            dict(t_base_raw="unavailable", t_mix_raw="3.0"),
            dict(t_base_raw="abc", t_mix_raw="3.0"),
            dict(t_base_raw="0", t_mix_raw="3.0"),
            dict(t_base_raw="2.0", t_mix_raw="0"),
            dict(t_base_raw="2.0", t_mix_raw="unavailable"),
            dict(t_mix_rc="124", t_mix_raw="9.0"),
            # The #5999 replay: a timed-out baseline probe once collapsed to a
            # literal 1 and manufactured slowdown 9.0 > bound 6.0.
            dict(t_base_rc="124", t_base_raw="", t_mix_raw="9.000000"),
        ]
        for overrides in cases:
            with self.subTest(**overrides):
                self.assertVerdict(row3(**overrides), cgi.Outcome.SKIP, cgi.Reason.PROBE_UNUSABLE)

    def test_a_genuine_baseline_is_evaluated(self):
        # Slowdown 9.0 / 3.0 = 3.0 is inside the bound: evaluated, not skipped.
        self.assertVerdict(row3(t_base_raw="3.000000", t_mix_raw="9.000000"), cgi.Outcome.PASS)

    def test_below_floor_skips(self):
        self.assertVerdict(
            row3(t_base_raw="2.0", t_mix_raw="1.0"), cgi.Outcome.SKIP, cgi.Reason.BELOW_FLOOR
        )

    def test_above_bound_with_foreign_load_skips(self):
        self.assertVerdict(
            row3(t_base_raw="1.0", t_mix_raw="9.0", avg10="99", avg10_rc="0"),
            cgi.Outcome.SKIP,
            cgi.Reason.FOREIGN_LOAD,
        )

    def test_above_bound_without_foreign_load_fails(self):
        self.assertVerdict(row3(t_base_raw="1.0", t_mix_raw="9.0", avg10="30"), cgi.Outcome.FAIL)

    def test_unreadable_psi_is_not_foreign_load(self):
        # avg10 defaults to 99 when the read failed (rc != 0): not evidence.
        self.assertVerdict(row3(t_base_raw="1.0", t_mix_raw="9.0", avg10="99", avg10_rc="1"), cgi.Outcome.FAIL)

    def test_saturating_slice_is_not_foreign_load(self):
        # The slice consumed 0.95 of its cores: self-inflicted, still FAIL.
        self.assertVerdict(
            row3(t_base_raw="1.0", t_mix_raw="9.0", avg10="99", usage_after="19000000 10000000"),
            cgi.Outcome.FAIL,
        )

    def test_within_bound_passes_even_when_contended(self):
        self.assertVerdict(
            row3(t_base_raw="3.0", t_mix_raw="9.0", avg10="99"), cgi.Outcome.PASS, cgi.Reason.WITHIN_BOUND
        )

    def test_ceiling_breach(self):
        # 40 active sources on 1 core: floor 40, so only the ceiling binds 10.5.
        ceiling = dict(t_base_raw="1.0", t_mix_raw="10.5", active=40, cores=1)
        self.assertVerdict(row3(**ceiling, avg10="99", usage_after="5000000 10000000"), cgi.Outcome.SKIP, cgi.Reason.FOREIGN_LOAD)
        self.assertVerdict(row3(**ceiling, avg10="30"), cgi.Outcome.FAIL)

    def test_line_renders_outcome_reason_detail_on_one_line(self):
        line = row3().line()
        self.assertNotIn("\n", line)
        outcome, reason, _detail = line.split(" ", 2)
        self.assertEqual(outcome, "PASS")
        self.assertEqual(reason, cgi.Reason.WITHIN_BOUND.value)

    def test_verdict_is_frozen(self):
        verdict = row3()
        with self.assertRaises(dataclasses.FrozenInstanceError):
            verdict.outcome = cgi.Outcome.FAIL


class Row3VerdictCli(unittest.TestCase):
    """The verb the live ROW3-1 cycle calls: active 3, cores 2, K 4, so floor
    1.5 and bound 6.0."""

    def verb(self, t_mix_raw, t_base_raw="1.000000"):
        return run_verb(
            "row3-verdict",
            "--t-base-rc=0",
            f"--t-base-raw={t_base_raw}",
            "--t-mix-rc=0",
            f"--t-mix-raw={t_mix_raw}",
            "--active=3",
            "--cores=2",
            "--k=4",
            "--avg10=30",
            "--avg10-rc=0",
            "--usage-before=0 0",
            "--usage-after=10000000 10000000",
            "--saturation-floor=0.85",
        )

    def test_a_within_band_sample_passes(self):
        proc = self.verb("3.000000", t_base_raw="1.500000")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("PASS "), proc.stdout)

    def test_boundary_at_k_times_floor_passes(self):
        proc = self.verb("6.000000")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("PASS "), proc.stdout)

    def test_just_above_k_times_floor_fails(self):
        proc = self.verb("6.000001")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("FAIL "), proc.stdout)

    def test_prints_exactly_one_line(self):
        proc = self.verb("6.000000")
        self.assertEqual(proc.stdout.count("\n"), 1, proc.stdout)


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



class BandInconclusive(unittest.TestCase):
    """Ports ROW2-1-BAND-VACUITY-1..5: threshold 50, floor 0.85, stall threshold 0.5."""

    def band(self, avg10, usage_fraction, stall_after=900000, window_us=1000000, stall_before=0):
        return cgi.band_inconclusive(avg10, 50, usage_fraction, stall_before, stall_after, window_us, 0.85, 0.5)

    def test_foreign_replay_is_inconclusive(self):
        self.assertIs(self.band(57, 0.30), True)

    def test_saturating_slice_is_not_inconclusive(self):
        # Non-vacuity crux: same in-band avg10 and stall, but the slice
        # saturates its own budget, so the FAIL stays reachable.
        self.assertIs(self.band(57, 0.95), False)

    def test_below_band_and_contended_are_other_branches(self):
        self.assertIs(self.band(30, 0.30), False)
        self.assertIs(self.band(95, 0.30), False)

    def test_missing_samples_are_not_evidence(self):
        self.assertIs(self.band(57, None), False)
        self.assertIs(self.band(57, 0.30, stall_after=None), False)
        self.assertIs(self.band(57, 0.30, window_us=None), False)


# ROW2-1 defaults: threshold 50 on 2 cores, saturation floor 0.85, stall
# threshold 0.5, a starved slice (0.3 of 2 cores over 10 s) and high stall.
ROW2_1_DEFAULTS = dict(
    avg10="30",
    threshold=50,
    usage_before="0 0",
    usage_after="6000000 10000000",
    cores=2,
    stall_before="0",
    stall_after="9000000",
    saturation_floor=0.85,
    stall_threshold=0.5,
)


def row2_1(**overrides):
    return cgi.row2_1_verdict(**{**ROW2_1_DEFAULTS, **overrides})


class Row2_1Verdict(unittest.TestCase):
    def assertVerdict(self, verdict, outcome, reason=None):
        self.assertIs(verdict.outcome, outcome, verdict.line())
        if reason is not None:
            self.assertIs(verdict.reason, reason, verdict.line())

    def test_non_numeric_avg10_skips(self):
        for avg10 in ("unavailable", "abc", ""):
            with self.subTest(avg10=avg10):
                self.assertVerdict(row2_1(avg10=avg10), cgi.Outcome.SKIP, cgi.Reason.AVG10_NON_NUMERIC)

    def test_contended_avg10_skips(self):
        self.assertVerdict(row2_1(avg10="95"), cgi.Outcome.SKIP, cgi.Reason.AVG10_CONTENDED)

    def test_in_band_foreign_load_skips(self):
        self.assertVerdict(row2_1(avg10="57"), cgi.Outcome.SKIP, cgi.Reason.BAND_FOREIGN_LOAD)

    def test_below_threshold_passes(self):
        self.assertVerdict(row2_1(avg10="30"), cgi.Outcome.PASS)

    def test_in_band_with_saturating_usage_fails(self):
        self.assertVerdict(row2_1(avg10="57", usage_after="19000000 10000000"), cgi.Outcome.FAIL)

    def test_measured_window_cases(self):
        """Ports ROW2-1-BAND-WINDOW-VACUITY-6..8: avg10 57, 0.7 of 2 cores over 10 s."""
        window = dict(avg10="57", usage_before="0 0", usage_after="14000000 10000000")
        self.assertVerdict(
            row2_1(**window, stall_after="6000000"), cgi.Outcome.SKIP, cgi.Reason.BAND_FOREIGN_LOAD
        )
        # 0.45 over the MEASURED 10 s window is not contended.
        self.assertVerdict(row2_1(**window, stall_after="4500000"), cgi.Outcome.FAIL)
        # An unreadable sample never masks a regression.
        self.assertVerdict(
            row2_1(**{**window, "usage_before": "unavailable"}, stall_after="6000000"), cgi.Outcome.FAIL
        )


class Row2_2Verdict(unittest.TestCase):
    def test_cases(self):
        cases = [
            (("3", 3, "30"), cgi.Outcome.PASS, None),
            (("2", 3, "95"), cgi.Outcome.SKIP, cgi.Reason.AVG10_CONTENDED),
            (("2", 3, "30"), cgi.Outcome.FAIL, None),
            # A two-line count is not an integer: not progressed.
            (("0\n0", 3, "30"), cgi.Outcome.FAIL, None),
        ]
        for args, outcome, reason in cases:
            with self.subTest(args=args):
                verdict = cgi.row2_2_verdict(*args)
                self.assertIs(verdict.outcome, outcome, verdict.line())
                if reason is not None:
                    self.assertIs(verdict.reason, reason, verdict.line())

    def test_threshold_is_ceil_ninety_percent(self):
        # ceil(0.9 * 10) = 9 and ceil(0.9 * 11) = 10.
        self.assertIs(cgi.row2_2_verdict("9", 10, "30").outcome, cgi.Outcome.PASS)
        self.assertIs(cgi.row2_2_verdict("9", 11, "30").outcome, cgi.Outcome.FAIL)


class VerdictLine(unittest.TestCase):
    def test_a_newline_in_the_detail_is_flattened(self):
        line = cgi.Verdict(cgi.Outcome.SKIP, cgi.Reason.READ_FAILED, "a\nb").line()
        self.assertNotIn("\n", line)
        self.assertEqual(line, "SKIP read-failed a b")


class Row2VerdictCli(unittest.TestCase):
    def test_row2_1_verb(self):
        args = [
            "row2-1-verdict",
            "--avg10=30",
            "--threshold=50",
            "--usage-before=0 0",
            "--usage-after=6000000 10000000",
            "--cores=2",
            "--stall-before=0",
            "--stall-after=9000000",
            "--saturation-floor=0.85",
            "--stall-threshold=0.5",
        ]
        proc = run_verb(*args)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("PASS "), proc.stdout)
        proc = run_verb(*[a if a != "--avg10=30" else "--avg10=57" for a in args])
        self.assertTrue(proc.stdout.startswith("SKIP "), proc.stdout)

    def test_row2_2_verb(self):
        proc = run_verb("row2-2-verdict", "--done=2", "--active=3", "--avg10=30")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("FAIL "), proc.stdout)
        proc = run_verb("row2-2-verdict", "--done=3", "--active=3", "--avg10=30")
        self.assertTrue(proc.stdout.startswith("PASS "), proc.stdout)


class SaturationMeetsFloor(unittest.TestCase):
    """Ports ROW1-1-VACUITY-1/2 onto the production comparison."""

    def test_just_below_the_floor_is_rejected(self):
        self.assertIs(cgi.saturation_meets_floor(849999 / 1000000, 0.85), False)

    def test_at_the_floor_is_accepted(self):
        self.assertIs(cgi.saturation_meets_floor(850000 / 1000000, 0.85), True)


class MeasurementInactive(unittest.TestCase):
    """Ports ROW1-1-INACTIVE-VACUITY-1..4."""

    def test_cases(self):
        cases = [
            ((0.001, 0.001, 0.02), True),
            ((0.5, 0.001, 0.02), False),
            ((0.001, 0.9, 0.02), False),
            ((0.001, None, 0.02), False),
        ]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.measurement_inactive(*args), want)


class StallFraction(unittest.TestCase):
    def test_windowed_fraction(self):
        self.assertAlmostEqual(cgi.stall_fraction(0, 900000, 1000000), 0.9, places=9)

    def test_degenerate_cases_give_no_reading(self):
        self.assertIsNone(cgi.stall_fraction(500000, 100000, 1000000))  # counter wrap
        self.assertIsNone(cgi.stall_fraction(0, 900000, 0))  # non-positive window

    def test_stall_contended(self):
        cases = [((0.5, 0.5), True), ((0.9, 0.5), True), ((0.49, 0.5), False), ((None, 0.5), False)]
        for args, want in cases:
            with self.subTest(args=args):
                self.assertIs(cgi.stall_contended(*args), want)


# ROW1-1 defaults: 2 cores, floor 0.85, stall threshold 0.5, inactive floor
# 0.02; a saturating 3 s window (6.0 CPU-s) with near-zero stall.
ROW1_DEFAULTS = dict(
    usage_before="0 0",
    usage_after="6000000 3000000",
    stall_before="0",
    stall_after="1000",
    cores=2,
    saturation_floor=0.85,
    stall_threshold=0.5,
    inactive_floor=0.02,
)


def row1(**overrides):
    return cgi.row1_verdict(**{**ROW1_DEFAULTS, **overrides})


class Row1Verdict(unittest.TestCase):
    def assertVerdict(self, verdict, outcome, reason=None):
        self.assertIs(verdict.outcome, outcome, verdict.line())
        if reason is not None:
            self.assertIs(verdict.reason, reason, verdict.line())

    def test_unreadable_or_non_advancing_samples_skip(self):
        for overrides in (
            dict(usage_before="unavailable"),
            dict(usage_after="unavailable"),
            dict(usage_before="100 5000000", usage_after="200 5000000"),
        ):
            with self.subTest(**overrides):
                self.assertVerdict(row1(**overrides), cgi.Outcome.SKIP, cgi.Reason.UNREADABLE_SAMPLE)

    def test_zero_delta_skips(self):
        self.assertVerdict(
            row1(usage_before="9000000 1000000", usage_after="100 4000000"), cgi.Outcome.SKIP, cgi.Reason.ZERO_DELTA
        )

    def test_contended_stall_skips(self):
        # ROW1-1-STALL-VACUITY-1: 0.9 of a 1 s window stalled.
        self.assertVerdict(
            row1(usage_after="1000000 1000000", stall_after="900000"), cgi.Outcome.SKIP, cgi.Reason.STALL_CONTENDED
        )

    def test_counter_wrap_is_not_contended(self):
        verdict = row1(stall_before="500000", stall_after="100000")
        self.assertIsNot(verdict.reason, cgi.Reason.STALL_CONTENDED, verdict.line())

    def test_a_wrapped_stall_counter_never_licenses_the_inactive_skip(self):
        # A wrap is no stall reading, like an unreadable sample: the low usage still FAILs.
        self.assertVerdict(
            row1(usage_after="6000 3000000", stall_before="500000", stall_after="100000"),
            cgi.Outcome.FAIL,
            cgi.Reason.BELOW_SATURATION,
        )

    def test_near_zero_usage_and_stall_skip_inactive(self):
        self.assertVerdict(
            row1(usage_after="6000 3000000", stall_after="1000"), cgi.Outcome.SKIP, cgi.Reason.INACTIVE
        )

    def test_unavailable_stall_falls_through_to_saturation(self):
        # Neither contended nor inactive: the low usage still FAILs.
        self.assertVerdict(row1(usage_after="6000 3000000", stall_after="unavailable"), cgi.Outcome.FAIL)

    def test_measured_window_deficit_fails(self):
        # ROW1-1-WINDOW-VACUITY-1's crux: 6.0 CPU-s over a MEASURED 3.6 s
        # window on 2 cores is 0.833333 < 0.85; a nominal 3 s budget read 1.0.
        self.assertVerdict(
            row1(usage_before="1000000 5000000", usage_after="7000000 8600000"),
            cgi.Outcome.FAIL,
            cgi.Reason.BELOW_SATURATION,
        )

    def test_saturation_at_or_above_the_floor_passes(self):
        self.assertVerdict(row1(), cgi.Outcome.PASS, cgi.Reason.SATURATED)


class Row1VerdictCli(unittest.TestCase):
    def test_row1_verb(self):
        args = [
            "row1-verdict",
            "--usage-before=0 0",
            "--usage-after=6000000 3000000",
            "--stall-before=0",
            "--stall-after=1000",
            "--cores=2",
            "--saturation-floor=0.85",
            "--stall-threshold=0.5",
            "--inactive-floor=0.02",
        ]
        proc = run_verb(*args)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("PASS "), proc.stdout)
        proc = run_verb(*[a if a != "--usage-after=6000000 3000000" else "--usage-after=4000000 3000000" for a in args])
        self.assertTrue(proc.stdout.startswith("FAIL "), proc.stdout)


class UsageDelta(unittest.TestCase):
    def test_cases(self):
        self.assertEqual(cgi.usage_delta(100, 350), 250)
        self.assertEqual(cgi.usage_delta(500, 100), 0)  # counter wrap clamps to 0
        self.assertIsNone(cgi.usage_delta(None, 100))
        self.assertIsNone(cgi.usage_delta(100, None))


class DilutionCorridor(unittest.TestCase):
    """The open corridor (fair share + tol, floor - tol) at W 300/100, tol 0.10:
    (0.60, 0.65)."""

    def test_inside_the_corridor(self):
        self.assertIs(cgi.in_dilution_corridor(10367459, 5945387, 300, 100, 0.10), True)  # 0.6355

    def test_at_or_above_the_floor_is_outside(self):
        self.assertIs(cgi.in_dilution_corridor(11214247, 4615047, 300, 100, 0.10), False)  # 0.7084

    def test_the_lower_edge_is_strict(self):
        self.assertIs(cgi.in_dilution_corridor(8918081, 5945387, 300, 100, 0.10), True)
        self.assertIs(cgi.in_dilution_corridor(8918080, 5945387, 300, 100, 0.10), False)

    def test_an_empty_measurement_is_outside(self):
        self.assertIs(cgi.in_dilution_corridor(0, 0, 300, 100, 0.10), False)


class ShareAtRow4Weights(unittest.TestCase):
    """Ports CONFINE-VACUITY-1/2: share_ge_proportional at ROW4-1's (300, 100, 0.10)."""

    def test_equal_usage_is_rejected(self):
        self.assertIs(cgi.share_ge_proportional(50, 50, 300, 100, 0.10), False)

    def test_three_to_one_is_accepted(self):
        self.assertIs(cgi.share_ge_proportional(75, 25, 300, 100, 0.10), True)


def row4(merge_delta, task_delta, hot, task_before="0", merge_before="0"):
    return cgi.row4_verdict(task_before, str(task_delta), merge_before, str(merge_delta), 300, 100, 0.10, hot)


class Row4Verdict(unittest.TestCase):
    def assertVerdict(self, verdict, outcome, reason=None):
        self.assertIs(verdict.outcome, outcome, verdict.line())
        if reason is not None:
            self.assertIs(verdict.reason, reason, verdict.line())

    def test_an_unreadable_side_skips_never_passes(self):
        """Ports QUIET-VACUITY-6/7."""
        for merge, task in (("unavailable", "5945387"), ("10367459", "unavailable")):
            with self.subTest(merge=merge, task=task):
                self.assertVerdict(row4(merge, task, True), cgi.Outcome.SKIP, cgi.Reason.READ_FAILED)
        self.assertVerdict(
            row4("10367459", "5945387", True, task_before="unavailable"), cgi.Outcome.SKIP, cgi.Reason.READ_FAILED
        )

    def test_both_deltas_zero_skips(self):
        self.assertVerdict(row4(0, 0, True), cgi.Outcome.SKIP, cgi.Reason.ZERO_DELTA)

    def test_quiet_vacuity_replays(self):
        """Ports QUIET-VACUITY-1/2/3."""
        self.assertVerdict(row4(10367459, 5945387, True), cgi.Outcome.SKIP, cgi.Reason.DILUTION_CORRIDOR)
        self.assertVerdict(row4(10367459, 5945387, False), cgi.Outcome.FAIL)
        self.assertVerdict(row4(11214247, 4615047, True), cgi.Outcome.PASS)

    def test_corridor_vacuity_replays_on_a_hot_box(self):
        """Ports CORRIDOR-VACUITY-1/2/3/3b."""
        self.assertVerdict(row4(5948000, 5945387, True), cgi.Outcome.FAIL)  # 0.500110
        self.assertVerdict(row4(0, 5945387, True), cgi.Outcome.FAIL)  # starved merge slice
        self.assertVerdict(row4(8918081, 5945387, True), cgi.Outcome.SKIP, cgi.Reason.DILUTION_CORRIDOR)
        self.assertVerdict(row4(8918080, 5945387, True), cgi.Outcome.FAIL)

    def test_deltas_are_after_minus_before(self):
        self.assertVerdict(
            row4(11214247 + 1000, 4615047 + 1000, False, task_before="1000", merge_before="1000"), cgi.Outcome.PASS
        )


class Row4VerdictCli(unittest.TestCase):
    """The 0.6355 dilution-corridor sample: SKIP on a hot box, FAIL on a quiet one."""

    def verb(self, hot):
        return run_verb(
            "row4-verdict",
            "--task-before=0",
            "--task-after=5945387",
            "--merge-before=0",
            "--merge-after=10367459",
            "--w-merge=300",
            "--w-task=100",
            "--tol=0.10",
            f"--hot={hot}",
        )

    def test_row4_verb_on_a_hot_box(self):
        proc = self.verb("1")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("SKIP "), proc.stdout)

    def test_hot_0_reaches_the_verdict_as_quiet(self):
        proc = self.verb("0")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue(proc.stdout.startswith("FAIL "), proc.stdout)

    def test_a_hot_value_other_than_0_or_1_is_a_usage_error(self):
        for hot in ("2", "yes", ""):
            with self.subTest(hot=hot):
                proc = self.verb(hot)
                self.assertEqual(proc.returncode, 2, proc.stderr)
                self.assertEqual(proc.stdout, "")


if __name__ == "__main__":
    unittest.main()
