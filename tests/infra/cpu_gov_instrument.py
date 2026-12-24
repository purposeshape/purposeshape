#!/usr/bin/env python3
"""
cpu_gov_instrument.py — measurement instrument for the cpu-load-governance
integration-gate harness (task 4634, §8 rows 1-4).

Reuses the busy_fraction / NPROC primitives from the
tasks-4519/4521 sibling instrument (scripts/jobserver-tuning-harness.py)
via importlib.util.spec_from_file_location — the Block-7 precedent established
in scripts/jobserver-acceptance.py:38-50 (hyphenated filename not importable
by name; module-level config runs on exec_module, no side effects).

Adds non-destructive "FIONREAD-style" samplers for the cpu-governance substrate:
  read_psi_avg10(proc_path)  — parse avg10 from /proc/pressure/cpu-formatted file
  read_psi_total(proc_path)  — parse some-line total= (cumulative stall usec)
                                from a PSI-formatted file
  read_cgroup_cpu_usage(path)— read usage_usec from cgroup cpu.stat

Pure analyzers (all hermetic, no I/O):
  fair_share_floor(active, cores)              → active / cores
  slowdown_band(s, floor, k)                   → BELOW_FLOOR / WITHIN / ABOVE_BOUND
  share_ge_proportional(merge, task, w_m, w_t, tol) → merge/(merge+task) >= w_m/(w_m+w_t) - tol
  psi_below_band(avg10, thresh)                → avg10 < thresh
  stall_fraction(before, after, window_us)     → (after-before)/window_us, None if degenerate
  stall_fraction_contended(before, after, window_us, thresh) → stall_fraction >= thresh

Row verdicts: each live ROW verdict of test_cpu_load_governance.sh is decided
by ONE function here, which takes the raw captured samples (bash strings)
plus the resolved knobs and returns a Verdict (PASS / FAIL / SKIP, a Reason,
and a one-line detail). The bash cycle only decides whether a measurement
window exists at all, then reports the verdict line.
  row1_verdict(...)    ROW1-1, a lone governed source's saturation
  row2_1_verdict(...)  ROW2-1, the task slice's avg10 under the mix
  row2_2_verdict(...)  ROW2-2, the mix sources' completion count
  row3_verdict(...)    ROW3-1, slowdown of a governed probe under the mix
  row4_verdict(...)    ROW4-1, the merge slice's weighted CPU share

CLI subcommands (used by the bash harness; unit-tested by
tests/infra/test_cpu_gov_instrument.py):
  busy-fraction <before> <after>  print "fraction busy_cores" from /proc/stat files
  psi-avg10 [proc_path]         print avg10 float or "unavailable"
  psi-some-total [proc_path]    print some-line total int or "unavailable"
  cgroup-usage <path>           print usage_usec integer from cpu.stat
  cgroup-usage-stamped <path>   print "usage_usec monotonic_usec" (stamp taken at the read)
  row1-verdict, row2-1-verdict, row2-2-verdict, row3-verdict, row4-verdict --opt=value ...
                                print that row's verdict line "<OUTCOME> <reason> <detail>"
"""

import argparse
import enum
import importlib.util
import pathlib
import re
import sys
import time
from dataclasses import dataclass

# ──────────────────────────────────────────────────────────────────────────────
# Reuse ε primitives from scripts/jobserver-tuning-harness.py via importlib
# (Block-7 precedent; runs module-level config only — no heavy side effects).
# ──────────────────────────────────────────────────────────────────────────────

_SELF = pathlib.Path(__file__).resolve()
_REPO_ROOT = _SELF.parent.parent.parent  # tests/infra/../../.. → repo root
_HARNESS_PATH = _REPO_ROOT / "scripts" / "jobserver-tuning-harness.py"

_spec = importlib.util.spec_from_file_location("jth", str(_HARNESS_PATH))
_harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_harness)

# busy_fraction backs the busy-fraction verb, with NPROC as its core count.
busy_fraction = _harness.busy_fraction
NPROC = _harness.NPROC


# ──────────────────────────────────────────────────────────────────────────────
# Non-destructive samplers
# ──────────────────────────────────────────────────────────────────────────────


def read_psi_avg10(proc_path: str = "/proc/pressure/cpu") -> float | None:
    """Parse avg10 from a /proc/pressure/cpu-formatted file.

    Mirrors the awk parser in scripts/cpu-admit.sh:62-68:
        /^some/ { for each field: if starts with 'avg10=' strip prefix, print, exit }

    Returns the avg10 float on success, or None on any read/parse failure
    (fail-open mirrors cpu-admit.sh C-A4 behaviour).
    """
    try:
        with open(proc_path, "r") as f:
            for line in f:
                if line.startswith("some "):
                    for field in line.split():
                        if field.startswith("avg10="):
                            return float(field[len("avg10="):])
    except (OSError, ValueError):
        pass
    return None


def read_psi_total(proc_path: str = "/proc/pressure/cpu") -> int | None:
    """Parse the `some`-line `total=` field from a PSI-formatted file.

    Mirrors read_psi_avg10 above, but returns the cumulative CPU-stall
    counter (microseconds) instead of the 10s-decayed avg10 — used for a
    windowed before/after stall-fraction delta (task 4967 / esc-4031-154)
    bracketed over the SAME window as a usage_usec measurement, rather than
    a single post-hoc decayed-average read that under-reports contention
    accrued over a short window.

    Returns the total int on success, or None on any read/parse failure
    (fail-open, mirrors read_psi_avg10).
    """
    try:
        with open(proc_path, "r") as f:
            for line in f:
                if line.startswith("some "):
                    for field in line.split():
                        if field.startswith("total="):
                            return int(field[len("total="):])
    except (OSError, ValueError):
        pass
    return None


def read_cgroup_cpu_usage(cgroup_path: str) -> int | None:
    """Read usage_usec from a cgroup-v2 cpu.stat file.

    Accepts either:
      - an absolute path to a cpu.stat file, or
      - a cgroup relative path (e.g. "/user.slice/user-1000.slice/...") which
        is resolved to /sys/fs/cgroup<rel>/cpu.stat.

    Returns the usage_usec integer on success, or None on failure.
    """
    # Reject empty or whitespace-only paths — cannot silently fall back to root cgroup.
    # An empty rel-path would resolve to /sys/fs/cgroup/cpu.stat (root cgroup), causing
    # both task and merge to read the same usage_usec and producing a false share ≈ 0.5.
    if not cgroup_path or not cgroup_path.strip():
        return None

    # Resolve path: if the given path is a cgroup relative (starts with '/' but
    # does not contain 'cpu.stat'), prefix /sys/fs/cgroup and append cpu.stat.
    path = cgroup_path
    if not path.endswith("cpu.stat"):
        # Strip a leading '0::' prefix (from /proc/self/cgroup format).
        if path.startswith("0::"):
            path = path[3:]
        path = "/sys/fs/cgroup" + path.rstrip("/") + "/cpu.stat"

    try:
        with open(path, "r") as f:
            for line in f:
                parts = line.split()
                if len(parts) == 2 and parts[0] == "usage_usec":
                    return int(parts[1])
    except (OSError, ValueError):
        pass
    return None


# ──────────────────────────────────────────────────────────────────────────────
# Pure analyzers — hermetic, no I/O
# ──────────────────────────────────────────────────────────────────────────────


def fair_share_floor(active: float, cores: float) -> float:
    """Compute the unavoidable slowdown floor under contention.

    Under perfect work-conserving scheduling with *active* equal-weight tasks
    sharing *cores* CPUs, each task runs at cores/active speed → slowdown ≥
    active/cores.  This is the physically unavoidable lower bound; an assertion
    should check slowdown ≥ this floor (not ≥ 0) to be honest about contention.

    Returns active / cores (or 0.0 if cores <= 0).
    """
    if cores <= 0:
        return 0.0
    return active / cores


SLOWDOWN_CEILING = 10.0
"""Absolute anti-runaway slowdown ceiling: a slowdown at or above it is out of
band whatever the fair-share floor (the #4415 oversubscription class)."""


class SlowdownBand(enum.Enum):
    BELOW_FLOOR = "below-floor"
    WITHIN = "within"
    ABOVE_BOUND = "above-bound"


def slowdown_band(slowdown: float, floor: float, k: float) -> SlowdownBand:
    """Place a slowdown against the fair-share band [floor, k * floor].

    ABOVE_BOUND when slowdown >= SLOWDOWN_CEILING (checked first, so a large
    floor can never dissolve the ceiling) or slowdown > k * floor (inclusive
    upper edge). BELOW_FLOOR when slowdown < floor: faster than the fair-share
    model allows, a modeling mismatch rather than a governance verdict.
    WITHIN otherwise.
    """
    if slowdown >= SLOWDOWN_CEILING:
        return SlowdownBand.ABOVE_BOUND
    if slowdown < floor:
        return SlowdownBand.BELOW_FLOOR
    if slowdown > k * floor:
        return SlowdownBand.ABOVE_BOUND
    return SlowdownBand.WITHIN


def share_ge_proportional(
    merge_usage: float,
    task_usage: float,
    w_merge: float,
    w_task: float,
    tol: float = 0.05,
) -> bool:
    """Return True if the merge slice received at least its proportional share.

    Proportional floor = w_merge / (w_merge + w_task).
    Observed share = merge_usage / (merge_usage + task_usage).

    Returns True iff observed_share >= floor - tol.

    Synthetic-fixture assertions (from step-1 spec):
      (75, 25, 300, 100, 0.05) → True   (0.75 >= 0.75 - 0.05 = 0.70)
      (60, 40, 300, 100, 0.05) → False  (0.60 < 0.70)
    """
    total = merge_usage + task_usage
    if total <= 0:
        return False
    observed = merge_usage / total
    proportional_floor = w_merge / (w_merge + w_task)
    return observed >= (proportional_floor - tol)


def psi_below_band(avg10: float, thresh: float) -> bool:
    """Return True if the PSI avg10 value is below the admission threshold.

    Mirrors the admission check in scripts/cpu-admit.sh C-A1:
      avg10 < threshold → admit immediately.

    Synthetic-fixture assertions (from step-1 spec):
      (40, 50) → True   (40 < 50)
      (60, 50) → False  (60 >= 50)
    """
    return avg10 < thresh


def stall_fraction(total_before: int, total_after: int, window_us: float) -> float | None:
    """The windowed PSI stall fraction, (total_after - total_before) / window_us.

    The fraction of the measurement window during which >=1 worker was
    runnable-but-not-scheduled (the `some`-line `total=` cumulative stall
    counter, cgroup cpu.pressure).  Unlike a single post-hoc read of the
    10s-decayed avg10 field, this is an exact, non-decaying, window-scoped
    delta bracketed over the SAME window as the usage_usec measurement it
    accompanies — it cannot under-report mid-window contention the way a
    decayed average does (task 4967 / esc-4031-154).

    None on the degenerate cases, which carry no reading: a non-positive
    window, or a counter wrap (total_after < total_before).
    """
    if window_us <= 0 or total_after < total_before:
        return None
    return (total_after - total_before) / window_us


def stall_contended(fraction: float | None, threshold: float) -> bool:
    """True iff a windowed stall fraction is a reading at or above threshold.

    A missing reading (None: an unreadable sample or a degenerate window) is
    never contended.
    """
    return fraction is not None and fraction >= threshold


def stall_fraction_contended(
    total_before: int,
    total_after: int,
    window_us: float,
    threshold: float,
) -> bool:
    """True iff the windowed stall fraction (stall_fraction) is contended
    (stall_contended): a degenerate window never is."""
    return stall_contended(stall_fraction(total_before, total_after, window_us), threshold)


# ──────────────────────────────────────────────────────────────────────────────
# Boundary parsers — the one home for "bash string → typed value"
# ──────────────────────────────────────────────────────────────────────────────

_DECIMAL_RE = re.compile(r"[0-9]+(\.[0-9]*)?|\.[0-9]+")
_COUNT_RE = re.compile(r"[0-9]+")
_STAMPED_RE = re.compile(r"([0-9]+) ([0-9]+)")


def parse_decimal(text: str | int) -> float | None:
    """A non-negative plain decimal ("3", "2.75", "3.", ".5"), else None.

    Rejects signs, exponents, nan/inf, sentinels such as "unavailable", and
    anything with more than one decimal point.
    """
    text = str(text)
    if _DECIMAL_RE.fullmatch(text) is None:
        return None
    return float(text)


def parse_count(text: str | int) -> int | None:
    """A non-negative integer made of digits only, else None."""
    text = str(text)
    if _COUNT_RE.fullmatch(text) is None:
        return None
    return int(text)


def exited_zero(rc: str | int) -> bool:
    """True iff a captured exit status reads as exactly 0 (parse_count)."""
    return parse_count(rc) == 0


@dataclass(frozen=True)
class StampedSample:
    """One `cgroup-usage-stamped` line: cumulative usage and its read stamp."""

    usage_us: int
    stamp_us: int


def parse_stamped_sample(text: str) -> StampedSample | None:
    """Exactly two space-separated integer fields "<usage_us> <stamp_us>", else None."""
    match = _STAMPED_RE.fullmatch(str(text))
    if match is None:
        return None
    return StampedSample(int(match.group(1)), int(match.group(2)))


# ──────────────────────────────────────────────────────────────────────────────
# Measurement building blocks
# ──────────────────────────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Window:
    """Usage over the window MEASURED between two stamped reads."""

    delta_us: int
    window_us: int
    saturation: float


def measure_window(before: str, after: str, cores: str | int) -> Window | None:
    """Usage delta, measured window and saturation of `cores` over that window.

    The window is the interval between the two stamps, never a nominal sleep.
    A counter wrap clamps the delta to 0. None when either sample does not
    parse, cores is not a positive integer, or the stamp did not advance.
    """
    b = parse_stamped_sample(before)
    a = parse_stamped_sample(after)
    n = parse_count(cores)
    if b is None or a is None or not n or a.stamp_us <= b.stamp_us:
        return None
    delta = max(0, a.usage_us - b.usage_us)
    window = a.stamp_us - b.stamp_us
    return Window(delta, window, delta / (n * window))


def probe_sample(rc: str | int, raw: str) -> float | None:
    """A timed probe's elapsed seconds, or None when it cannot be trusted.

    The exit status decides first: stdout alone cannot tell an errored probe
    that printed a plausible number from a genuine measurement. None unless
    rc is exactly 0 and raw is a decimal strictly above 0.
    """
    if not exited_zero(rc):
        return None
    value = parse_decimal(raw)
    if value is None or value <= 0:
        return None
    return value


def measurement_unusable(t_base: float | None, t_mix: float | None) -> bool:
    """True when either probe is missing or non-positive: no ratio can be formed."""
    return any(v is None or v <= 0 for v in (t_base, t_mix))


CONTENDED_AVG10 = 90.0
"""A task-slice avg10 at or above this reads as foreign contention on the
pinned CPUs, far beyond cpu-admit's own admission ceiling."""


def avg10_contended(avg10: float | None) -> bool:
    """True iff a parsed avg10 reading is at or above CONTENDED_AVG10."""
    return avg10 is not None and avg10 >= CONTENDED_AVG10


def is_foreign_load(
    contended: bool,
    avg10_read_ok: bool,
    usage_fraction: float | None,
    floor: float = 0.85,
) -> bool:
    """True iff a high avg10 is evidence of FOREIGN load rather than self-load.

    All of: the avg10 reading is contended, it came from a genuine PSI read
    (an unreadable file must not manufacture contention), and the slice is
    STARVED (usage_fraction strictly below floor). A slice saturating its own
    budget while contended is the over-admission failure itself, not foreign
    load; an unreadable usage fraction is no evidence either.
    """
    return (
        contended
        and avg10_read_ok
        and usage_fraction is not None
        and usage_fraction < floor
    )


# ──────────────────────────────────────────────────────────────────────────────
# Row verdicts
# ──────────────────────────────────────────────────────────────────────────────


class Outcome(enum.Enum):
    PASS = "PASS"
    FAIL = "FAIL"
    SKIP = "SKIP"


class Reason(enum.Enum):
    """Why a row reached its outcome: one closed set across every row.

    One member per condition, shared by every row that reaches it, and each
    contention reason names the signal that decided it: AVG10_CONTENDED is
    avg10_contended alone, STALL_CONTENDED the windowed stall, FOREIGN_LOAD
    is_foreign_load (contended avg10 on a starved slice), BAND_FOREIGN_LOAD
    band_inconclusive.
    """

    PROBE_UNUSABLE = "probe-unusable"
    BELOW_FLOOR = "below-floor"
    WITHIN_BOUND = "within-bound"
    FOREIGN_LOAD = "foreign-load"
    ABOVE_BOUND = "above-bound"
    AVG10_NON_NUMERIC = "avg10-non-numeric"
    AVG10_CONTENDED = "avg10-contended"
    BAND_FOREIGN_LOAD = "band-foreign-load"
    BELOW_THRESHOLD = "below-threshold"
    ABOVE_THRESHOLD = "above-threshold"
    PROGRESSED = "progressed"
    NOT_PROGRESSED = "not-progressed"
    UNREADABLE_SAMPLE = "unreadable-sample"
    ZERO_DELTA = "zero-delta"
    STALL_CONTENDED = "stall-contended"
    INACTIVE = "inactive"
    SATURATED = "saturated"
    BELOW_SATURATION = "below-saturation"
    READ_FAILED = "read-failed"
    SHARE_PROPORTIONAL = "share-proportional"
    DILUTION_CORRIDOR = "dilution-corridor"
    SHARE_BELOW_FLOOR = "share-below-floor"


@dataclass(frozen=True)
class Verdict:
    outcome: Outcome
    reason: Reason
    detail: str

    def line(self) -> str:
        """`<OUTCOME> <reason> <detail>` on one line (newlines in detail flattened)."""
        detail = " ".join(self.detail.split())
        return f"{self.outcome.value} {self.reason.value} {detail}"


def _fmt(value: float | None) -> str:
    return "unavailable" if value is None else f"{value:.6g}"


def row3_verdict(
    t_base_rc: str | int,
    t_base_raw: str,
    t_mix_rc: str | int,
    t_mix_raw: str,
    active: float,
    cores: int,
    k: float,
    avg10: str,
    avg10_rc: str | int,
    usage_before: str,
    usage_after: str,
    saturation_floor: float,
) -> Verdict:
    """ROW3-1: slowdown = T_mix / T_base of a governed probe, judged against
    the fair-share band.

    1. Either probe unusable (probe_sample): SKIP probe-unusable. A failed
       probe can only manufacture a ratio from noise.
    2. slowdown = T_mix / T_base; floor = fair_share_floor(active, cores).
    3. The slice's usage fraction over the measured window, and whether the
       avg10 reading is foreign load (is_foreign_load, starvation judged against
       saturation_floor).
    4. slowdown_band decides: BELOW_FLOOR is SKIP below-floor (cpu-admit's
       own admission staggering can run faster than the model); WITHIN is
       PASS, contended or not (a hedge never suppresses a green);
       ABOVE_BOUND is SKIP foreign-load when foreign load inflated it, else
       FAIL, so a runaway slowdown on a quiet slice always goes RED.
    """
    t_base = probe_sample(t_base_rc, t_base_raw)
    t_mix = probe_sample(t_mix_rc, t_mix_raw)
    if measurement_unusable(t_base, t_mix):
        return Verdict(
            Outcome.SKIP,
            Reason.PROBE_UNUSABLE,
            f"baseline or mix probe unusable (T_base={_fmt(t_base)} rc={t_base_rc}, "
            f"T_mix={_fmt(t_mix)} rc={t_mix_rc}) — inconclusive",
        )
    slowdown = t_mix / t_base
    floor = fair_share_floor(active, cores)
    window = measure_window(usage_before, usage_after, cores)
    usage_fraction = None if window is None else window.saturation
    foreign = is_foreign_load(
        avg10_contended(parse_decimal(avg10)),
        exited_zero(avg10_rc),
        usage_fraction,
        saturation_floor,
    )
    band = slowdown_band(slowdown, floor, k)
    measured = (
        f"slowdown={_fmt(slowdown)} (T_mix={_fmt(t_mix)}/T_base={_fmt(t_base)}), "
        f"floor={_fmt(floor)}, K={_fmt(k)}, ceiling={_fmt(SLOWDOWN_CEILING)}"
    )
    if band is SlowdownBand.BELOW_FLOOR:
        return Verdict(
            Outcome.SKIP,
            Reason.BELOW_FLOOR,
            f"{measured}: below the fair-share floor — inconclusive (cpu-admit's own "
            "admission staggering at confined scale, not all active sources contending "
            "at once; the anti-runaway bound is unaffected)",
        )
    if band is SlowdownBand.WITHIN:
        return Verdict(Outcome.PASS, Reason.WITHIN_BOUND, f"{measured}: within bound [confined+pinned]")
    if foreign:
        return Verdict(
            Outcome.SKIP,
            Reason.FOREIGN_LOAD,
            f"{measured}: exceeds the bound, but the task slice's own avg10 ({avg10}) >= "
            f"{_fmt(CONTENDED_AVG10)} from a genuine PSI read with usage_fraction="
            f"{_fmt(usage_fraction)} < {_fmt(saturation_floor)} (starved, not self-inflicted) "
            "— foreign load on the pinned CPUs inflated it, inconclusive",
        )
    return Verdict(
        Outcome.FAIL,
        Reason.ABOVE_BOUND,
        f"{measured}: exceeds the bound with no foreign-load reading (avg10={avg10} "
        f"rc={avg10_rc}, usage_fraction={_fmt(usage_fraction)}) [confined+pinned]",
    )


def saturation_meets_floor(saturation: float, floor: float) -> bool:
    """True iff a measured saturation reaches the floor (inclusive `>=`)."""
    return saturation >= floor


def measurement_inactive(usage_fraction: float, stall_fraction: float | None, floor: float) -> bool:
    """True iff the confined scope shows NEITHER meaningful usage NOR stall.

    Both fractions strictly below floor: the burn never joined its governed
    scope within the window (a task that does not exist yet there is neither
    running nor stalled), the opposite shape from contention, which shows
    HIGH stall. An unreadable stall fraction (None) is never inactive, so an
    unreadable sample cannot mask a genuine break.
    """
    if stall_fraction is None:
        return False
    return usage_fraction < floor and stall_fraction < floor


def row1_verdict(
    usage_before: str,
    usage_after: str,
    stall_before: str,
    stall_after: str,
    cores: str | int,
    saturation_floor: float,
    stall_threshold: float,
    inactive_floor: float,
) -> Verdict:
    """ROW1-1: a lone confined+pinned source saturates at least saturation_floor
    of cores x the MEASURED window.

    SKIP when a stamped sample is unreadable or its stamp did not advance,
    when the usage delta is zero, when the windowed stall over the same
    window is contended (stall_fraction, then stall_contended: foreign load
    on the pinned CPUs), or when the measurement is inactive
    (measurement_inactive). An unreadable stall sample, or a wrapped stall
    counter, gives no stall reading, which is neither contended nor
    inactive, so the saturation check still decides. Then PASS at or above the floor
    (saturation_meets_floor), FAIL below it.
    """
    window = measure_window(usage_before, usage_after, cores)
    if window is None:
        return Verdict(
            Outcome.SKIP,
            Reason.UNREADABLE_SAMPLE,
            "a stamped cpu.stat sample was unreadable, or its stamp did not advance — "
            "measurement inconclusive",
        )
    if window.delta_us <= 0:
        return Verdict(
            Outcome.SKIP, Reason.ZERO_DELTA, "cpu.stat usage_usec delta is zero — measurement inconclusive"
        )
    sb = parse_count(stall_before)
    sa = parse_count(stall_after)
    stall = None if sb is None or sa is None else stall_fraction(sb, sa, window.window_us)
    measured = (
        f"Δusage={window.delta_us}usec, window={window.window_us}usec, cores={cores}, "
        f"saturation={window.saturation:.6f}, stall_fraction="
        f"{'unavailable' if stall is None else f'{stall:.6f}'}"
    )
    if stall_contended(stall, stall_threshold):
        return Verdict(
            Outcome.SKIP,
            Reason.STALL_CONTENDED,
            f"{measured}: windowed stall >= {_fmt(stall_threshold)} — foreign contention on the "
            "pinned CPUs, inconclusive, not a governance failure",
        )
    if measurement_inactive(window.saturation, stall, inactive_floor):
        return Verdict(
            Outcome.SKIP,
            Reason.INACTIVE,
            f"{measured}: usage and stall both < {_fmt(inactive_floor)} — the burn likely never "
            "joined its governed scope within warmup+measure, not a governance failure",
        )
    if saturation_meets_floor(window.saturation, saturation_floor):
        return Verdict(
            Outcome.PASS,
            Reason.SATURATED,
            f"{measured}: lone confined+pinned source saturates >= {_fmt(saturation_floor)} "
            "of cores x measured window",
        )
    return Verdict(
        Outcome.FAIL,
        Reason.BELOW_SATURATION,
        f"{measured}: lone confined+pinned source saturates < {_fmt(saturation_floor)} "
        "of cores x measured window",
    )


def band_inconclusive(
    avg10: float,
    threshold: float,
    usage_fraction: float | None,
    stall_before: int | None,
    stall_after: int | None,
    window_us: int | None,
    saturation_floor: float,
    stall_threshold: float,
) -> bool:
    """True iff an in-band ROW2-1 avg10 reading is foreign load, not a verdict.

    All of: threshold <= avg10 < CONTENDED_AVG10 (in band); the slice is
    STARVED (usage_fraction strictly below saturation_floor); and the windowed
    stall over the measured window is contended (stall_fraction_contended).
    A slice saturating its own budget is a genuine regression, so it stays a
    FAIL; a missing usage fraction, stall sample or window is no evidence.
    Gating on stall alone would SKIP the whole band: in-band avg10 and the
    windowed stall are the same signal at the same cgroup scope.
    """
    if usage_fraction is None or stall_before is None or stall_after is None or window_us is None:
        return False
    if not threshold <= avg10 < CONTENDED_AVG10:
        return False
    if not usage_fraction < saturation_floor:
        return False
    return stall_fraction_contended(stall_before, stall_after, window_us, stall_threshold)


def row2_1_verdict(
    avg10: str,
    threshold: float,
    usage_before: str,
    usage_after: str,
    cores: str | int,
    stall_before: str,
    stall_after: str,
    saturation_floor: float,
    stall_threshold: float,
) -> Verdict:
    """ROW2-1: after warm-up the task slice's own avg10 is below the admission
    threshold (psi_below_band).

    SKIP when avg10 is not a number (PSI transiently unreadable), when it is
    contended (avg10_contended), or when an in-band reading is foreign load
    (band_inconclusive, over the measured window). Otherwise PASS below the
    threshold, FAIL at or above it. An unreadable usage or stall sample never
    licenses the band SKIP.
    """
    value = parse_decimal(avg10)
    if value is None:
        return Verdict(
            Outcome.SKIP,
            Reason.AVG10_NON_NUMERIC,
            f"avg10 sample non-numeric ({avg10!s}) — PSI transiently unreadable mid-run",
        )
    if avg10_contended(value):
        return Verdict(
            Outcome.SKIP,
            Reason.AVG10_CONTENDED,
            f"contention-inflated avg10 ({avg10} >= {_fmt(CONTENDED_AVG10)} on the task "
            "slice's own cpu.pressure) — likely foreign load on the pinned CPUs, inconclusive",
        )
    window = measure_window(usage_before, usage_after, cores)
    usage_fraction = None if window is None else window.saturation
    window_us = None if window is None else window.window_us
    measured = (
        f"avg10={avg10}, threshold={_fmt(threshold)}, usage_fraction={_fmt(usage_fraction)}, "
        f"window={'unavailable' if window_us is None else window_us}us, "
        f"stall {stall_before}->{stall_after}"
    )
    if band_inconclusive(
        value,
        threshold,
        usage_fraction,
        parse_count(stall_before),
        parse_count(stall_after),
        window_us,
        saturation_floor,
        stall_threshold,
    ):
        return Verdict(
            Outcome.SKIP,
            Reason.BAND_FOREIGN_LOAD,
            f"{measured}: in the [{_fmt(threshold)},{_fmt(CONTENDED_AVG10)}) band with the "
            f"slice starved (< {_fmt(saturation_floor)}) and the windowed stall contended — "
            "foreign load on the pinned CPUs, not a governance failure",
        )
    if psi_below_band(value, threshold):
        return Verdict(Outcome.PASS, Reason.BELOW_THRESHOLD, f"{measured}: below the threshold (subtree-relative)")
    return Verdict(Outcome.FAIL, Reason.ABOVE_THRESHOLD, f"{measured}: at or above the threshold (subtree-relative)")


def row2_2_verdict(done: str, active: int, avg10: str) -> Verdict:
    """ROW2-2: at least ceil(0.9 * active) confined sources completed.

    PASS when enough progressed; a shortfall SKIPs only under a contended
    avg10 (foreign load on the pinned CPUs), else FAILs. A done count that is
    not an integer counts as not progressed.
    """
    needed = (active * 9 + 9) // 10
    count = parse_count(done)
    measured = f"needs >= 90% ({needed}/{active}) of sources completed, done={done!r}"
    if count is not None and count >= needed:
        return Verdict(Outcome.PASS, Reason.PROGRESSED, f"{measured} — none starved")
    if avg10_contended(parse_decimal(avg10)):
        return Verdict(
            Outcome.SKIP,
            Reason.AVG10_CONTENDED,
            f"{measured}: short under detected foreign load (avg10={avg10}) — inconclusive, "
            "not a governance failure",
        )
    return Verdict(Outcome.FAIL, Reason.NOT_PROGRESSED, f"{measured}: short with no foreign-load reading (avg10={avg10})")


def usage_delta(before: int | None, after: int | None) -> int | None:
    """after - before, clamped at 0 on a counter wrap; None if either read failed."""
    if before is None or after is None:
        return None
    return max(0, after - before)


def in_dilution_corridor(
    merge_delta: float,
    task_delta: float,
    w_merge: float,
    w_task: float,
    tol: float,
) -> bool:
    """True iff merge_share lies strictly inside the open dilution corridor
    (fair share + tol, proportional floor - tol).

    Both ends call share_ge_proportional, never a restated ratio, so neither
    bound can drift from ROW4-1's own floor:
    - upper end: at or above the floor the row PASSES, whatever the box;
    - lower end: share_ge_proportional on the SWAPPED pair with both weights
      w_task (the weights-ignored split) — a share at or below fair share +
      tol is a governance break (weights ignored, or a starved merge slice),
      never dilution. Swapping rather than negating makes the bound strict.
    An empty measurement (no usage at all) is outside the corridor.
    """
    if merge_delta + task_delta <= 0:
        return False
    if share_ge_proportional(merge_delta, task_delta, w_merge, w_task, tol):
        return False
    return not share_ge_proportional(task_delta, merge_delta, w_task, w_task, tol)


def row4_verdict(
    task_before: str,
    task_after: str,
    merge_before: str,
    merge_after: str,
    w_merge: float,
    w_task: float,
    tol: float,
    hot: bool,
) -> Verdict:
    """ROW4-1: merge_share >= w_merge/(w_merge+w_task) - tol (share_ge_proportional).

    SKIP read-failed when either cpu.stat side is unreadable — distinct from a
    starved merge slice, which reads fine, does not advance, and FAILs. SKIP
    zero-delta when nothing ran. Then PASS at or above the floor; a sub-floor
    share SKIPs only when the box was HOT (hot, decided by the caller's
    quiet_box_met) AND the share is inside in_dilution_corridor; otherwise FAIL.
    The hatch is a post-measurement guard: a pre-gate would discard every
    measurement on a host that is essentially never quiet.
    """
    task = usage_delta(parse_count(task_before), parse_count(task_after))
    merge = usage_delta(parse_count(merge_before), parse_count(merge_after))
    shown = (
        f"Δmerge={'unavailable' if merge is None else merge},"
        f"Δtask={'unavailable' if task is None else task},"
        f"W={_fmt(w_merge)}/{_fmt(w_task)},tol={_fmt(tol)}"
    )
    if task is None or merge is None:
        return Verdict(Outcome.SKIP, Reason.READ_FAILED, f"cpu.stat read failed ({shown}) — no measurement to judge")
    if task <= 0 and merge <= 0:
        return Verdict(Outcome.SKIP, Reason.ZERO_DELTA, f"both cpu.stat deltas are zero ({shown}) — measurement inconclusive")
    share = merge / (merge + task)
    measured = f"merge_share={share:.4f} ({shown}, hot={'yes' if hot else 'no'})"
    if share_ge_proportional(merge, task, w_merge, w_task, tol):
        return Verdict(
            Outcome.PASS, Reason.SHARE_PROPORTIONAL, f"{measured}: >= W_merge/(W_merge+W_task)-tol"
        )
    if hot and in_dilution_corridor(merge, task, w_merge, w_task, tol):
        return Verdict(
            Outcome.SKIP,
            Reason.DILUTION_CORRIDOR,
            f"{measured}: sub-floor share inside the dilution corridor on a NON-QUIET box — "
            "foreign load on the pinned CPUs dilutes cpu.weight proportionality, not a "
            "governance failure",
        )
    return Verdict(Outcome.FAIL, Reason.SHARE_BELOW_FLOOR, f"{measured}: < W_merge/(W_merge+W_task)-tol")


# ──────────────────────────────────────────────────────────────────────────────
# CLI dispatch
# ──────────────────────────────────────────────────────────────────────────────


def _flag(text: str) -> bool:
    """A 0/1 option value as a bool; anything else is a usage error."""
    if text not in ("0", "1"):
        raise argparse.ArgumentTypeError(f"expected 0 or 1, got {text!r}")
    return text == "1"


def _by_keyword(verdict):
    """A verb's `decide` hook: call verdict with every parsed option BY NAME.

    Each option's dest is the parameter it feeds, so there is no positional
    order to get wrong; an option with no parameter, or a parameter with no
    option, is a TypeError on the verb's first call.
    """

    def decide(args: argparse.Namespace) -> Verdict:
        return verdict(**{k: v for k, v in vars(args).items() if k not in ("verb", "decide")})

    return decide


def _verdict_parser() -> argparse.ArgumentParser:
    """argparse subcommands for the row-verdict verbs; options take raw strings.

    Bash passes every option as `--name=value`, so an empty or dash-led raw
    sample is never mistaken for an option.
    """
    parser = argparse.ArgumentParser(prog="cpu_gov_instrument.py", allow_abbrev=False)
    verbs = parser.add_subparsers(dest="verb", required=True)

    row3 = verbs.add_parser("row3-verdict", help="ROW3-1's verdict line", allow_abbrev=False)
    row3.add_argument("--t-base-rc", required=True)
    row3.add_argument("--t-base-raw", required=True)
    row3.add_argument("--t-mix-rc", required=True)
    row3.add_argument("--t-mix-raw", required=True)
    row3.add_argument("--active", required=True, type=float)
    row3.add_argument("--cores", required=True, type=int)
    row3.add_argument("--k", required=True, type=float)
    row3.add_argument("--avg10", required=True)
    row3.add_argument("--avg10-rc", required=True)
    row3.add_argument("--usage-before", required=True)
    row3.add_argument("--usage-after", required=True)
    row3.add_argument("--saturation-floor", required=True, type=float)
    row3.set_defaults(decide=_by_keyword(row3_verdict))

    row1 = verbs.add_parser("row1-verdict", help="ROW1-1's verdict line", allow_abbrev=False)
    row1.add_argument("--usage-before", required=True)
    row1.add_argument("--usage-after", required=True)
    row1.add_argument("--stall-before", required=True)
    row1.add_argument("--stall-after", required=True)
    row1.add_argument("--cores", required=True, type=int)
    row1.add_argument("--saturation-floor", required=True, type=float)
    row1.add_argument("--stall-threshold", required=True, type=float)
    row1.add_argument("--inactive-floor", required=True, type=float)
    row1.set_defaults(decide=_by_keyword(row1_verdict))

    row2_1 = verbs.add_parser("row2-1-verdict", help="ROW2-1's verdict line", allow_abbrev=False)
    row2_1.add_argument("--avg10", required=True)
    row2_1.add_argument("--threshold", required=True, type=float)
    row2_1.add_argument("--usage-before", required=True)
    row2_1.add_argument("--usage-after", required=True)
    row2_1.add_argument("--cores", required=True, type=int)
    row2_1.add_argument("--stall-before", required=True)
    row2_1.add_argument("--stall-after", required=True)
    row2_1.add_argument("--saturation-floor", required=True, type=float)
    row2_1.add_argument("--stall-threshold", required=True, type=float)
    row2_1.set_defaults(decide=_by_keyword(row2_1_verdict))

    row2_2 = verbs.add_parser("row2-2-verdict", help="ROW2-2's verdict line", allow_abbrev=False)
    row2_2.add_argument("--done", required=True)
    row2_2.add_argument("--active", required=True, type=int)
    row2_2.add_argument("--avg10", required=True)
    row2_2.set_defaults(decide=_by_keyword(row2_2_verdict))

    row4 = verbs.add_parser("row4-verdict", help="ROW4-1's verdict line", allow_abbrev=False)
    row4.add_argument("--task-before", required=True)
    row4.add_argument("--task-after", required=True)
    row4.add_argument("--merge-before", required=True)
    row4.add_argument("--merge-after", required=True)
    row4.add_argument("--w-merge", required=True, type=float)
    row4.add_argument("--w-task", required=True, type=float)
    row4.add_argument("--tol", required=True, type=float)
    row4.add_argument("--hot", required=True, type=_flag, metavar="{0,1}")
    row4.set_defaults(decide=_by_keyword(row4_verdict))
    return parser


_VERDICT_VERBS = ("row1-verdict", "row2-1-verdict", "row2-2-verdict", "row3-verdict", "row4-verdict")


def _verdict_main(argv: list[str]) -> int:
    """Print the verb's verdict line and exit 0; a usage error exits 2 with no stdout."""
    args = _verdict_parser().parse_args(argv)
    print(args.decide(args).line())
    return 0


def _usage() -> None:
    print(
        "Usage: cpu_gov_instrument.py <subcommand> [args...]\n"
        "\n"
        "Subcommands:\n"
        "  busy-fraction <bf> <af>    print 'fraction busy_cores' from /proc/stat files\n"
        "  psi-avg10 [proc_path]      print avg10 float or 'unavailable'\n"
        "  psi-some-total [proc_path] print some-line total int or 'unavailable'\n"
        "  cgroup-usage <path>        print usage_usec from cpu.stat (cgroup rel or abs)\n"
        "  cgroup-usage-stamped <path> print 'usage_usec monotonic_usec' (stamp taken at the read)\n"
        "  row1-verdict / row2-1-verdict / row2-2-verdict / row3-verdict / row4-verdict\n"
        "      --opt=value ...\n"
        "                             print that row's verdict line\n",
        file=sys.stderr,
    )
    sys.exit(64)


def main(argv: list[str]) -> int:
    if not argv:
        _usage()

    cmd = argv[0]
    args = argv[1:]

    if cmd in _VERDICT_VERBS:
        return _verdict_main(argv)

    if cmd == "busy-fraction":
        if len(args) != 2:
            print("busy-fraction: need <before_file> <after_file>", file=sys.stderr)
            return 64
        before_file, after_file = args
        try:
            before_line = ""
            with open(before_file) as f:
                for line in f:
                    if line.startswith("cpu "):
                        before_line = line.strip()
                        break
            after_line = ""
            with open(after_file) as f:
                for line in f:
                    if line.startswith("cpu "):
                        after_line = line.strip()
                        break
        except OSError as e:
            print(f"busy-fraction: {e}", file=sys.stderr)
            return 1
        frac, cores = busy_fraction(before_line, after_line, NPROC)
        print(f"{frac} {cores}")
        return 0

    elif cmd == "psi-avg10":
        proc_path = args[0] if args else "/proc/pressure/cpu"
        val = read_psi_avg10(proc_path)
        if val is None:
            print("unavailable")
        else:
            print(val)
        return 0

    elif cmd == "psi-some-total":
        proc_path = args[0] if args else "/proc/pressure/cpu"
        val = read_psi_total(proc_path)
        if val is None:
            print("unavailable")
        else:
            print(val)
        return 0

    elif cmd == "cgroup-usage":
        if len(args) != 1:
            print("cgroup-usage: need <path>", file=sys.stderr)
            return 64
        val = read_cgroup_cpu_usage(args[0])
        if val is None:
            print("unavailable")
        else:
            print(val)
        return 0

    elif cmd == "cgroup-usage-stamped":
        if len(args) != 1:
            print("cgroup-usage-stamped: need <path>", file=sys.stderr)
            return 64
        val = read_cgroup_cpu_usage(args[0])
        stamp_us = time.monotonic_ns() // 1000
        if val is None:
            print("unavailable")
        else:
            print(f"{val} {stamp_us}")
        return 0

    else:
        print(f"unknown subcommand: {cmd!r}", file=sys.stderr)
        _usage()
        return 64


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
