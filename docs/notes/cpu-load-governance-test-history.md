# cpu-load-governance test: why the rules are what they are

`tests/infra/test_cpu_load_governance.sh` proves the cpu-admit / agent cargo
shim / cpu-governed-exec primitives compose (PRD §8 rows 1-4). Its live
verdicts are decided by one function per row in
`tests/infra/cpu_gov_instrument.py` (`row1_verdict`, `row2_1_verdict`,
`row2_2_verdict`, `row3_verdict`, `row4_verdict`). Its run lifecycle and
confined-quota derivation live in `tests/infra/cpu_gov_cycle_lib.sh`. This
note keeps the incident history that used to sit in the script's header and
in the bash predicates those functions replaced (task 8707). Each section
states the rule as it stands, then the incident that produced it.

## ROW2-1: three bands, not one threshold

**Rule.** The task slice's own avg10, sampled after warm-up:

- below `AGENT_THRESHOLD` (50) PASSes;
- in `[AGENT_THRESHOLD, 90)` SKIPs only when the slice is STARVED (its
  usage fraction over the measured window is below the ROW1 saturation
  floor, 0.85) AND the windowed `some.total` stall is contended
  (`band_inconclusive`). A slice saturating its own budget FAILs;
- at or above 90 SKIPs as contention-inflated;
- a non-numeric sample SKIPs.

**Incident (task 4970, esc-4959-53).** In-band samples caused by foreign load
on the pinned CPUs used to fall through to a hard FAIL. Gating the SKIP on
stall alone would have made the whole band SKIP: avg10 (`some` pressure)
and the windowed stall fraction are the same signal at the same cgroup
scope, so avg10 >= 50 implies a contended stall fraction across the band.
The slice's own usage fraction is what separates foreign load (starved) from
a genuine over-admission regression (saturating). No new constant was
introduced: the band edges and the 0.85 floor were existing knobs, read
together.

## ROW3-1: probe usability and the high-direction hedge

**Rule.** Either probe unusable (a non-zero exit status, or stdout that is
not a positive decimal) SKIPs. A slowdown below the fair-share floor SKIPs.
A slowdown above `K * floor`, or at or above the 10x ceiling, SKIPs only
under a GENUINE foreign-load reading: avg10 >= 90 from a successful PSI read
AND a starved slice. Otherwise it FAILs, so a runaway slowdown on a quiet
slice always goes RED (#4415 cannot recur).

**Incident (task 5999).** The live T_base capture collapsed a timed-out or
errored baseline probe to a literal `1` (`|| echo "1"` plus an empty/zero
rescue). That read as a legitimate 1-second baseline and, divided into a
real T_mix, manufactured an inflated slowdown that hard-FAILed a passing
measurement. It was the same flake class as #4656, #4967, #4970 and #5998:
a real, transient host condition misread as a governance break. The
T_mix capture had the same stdout-only collapse. The probe's exit status
is the only honest discriminator, because an errored probe can still print
a plausible number. A review amendment then refined the hedge:

- raw avg10 >= 90 is not evidence when the PSI read failed, because the
  capture defaults avg10 to 99 then;
- it is not independent of the failure the row catches, because
  over-admission self-inflicts pressure on a slice that keeps saturating
  its own budget.

Hence the read-status and starvation conjuncts.

## ROW4-1: the quiet-box escape hatch and the dilution corridor

**Rule.** At or above the proportional floor
`w_merge / (w_merge + w_task) - tol` (0.65 at the defaults) PASSes, whatever
the box. A sub-floor share SKIPs only when the host was HOT, meaning host
`/proc/pressure/cpu` avg10 at or above `REIFY_CPU_GOV_TEST_QUIET_CEILING` as
decided by `quiet_box_met`, AND the share lies strictly inside the open
corridor (fair share + tol, floor), which is (0.60, 0.65) at the defaults.
A share at or below fair share + tol is a weights-ignored or starved split,
which is a governance break and FAILs at any ceiling. The guard runs after
the measurement, never as a pre-gate: an orchestrator host is essentially
never quiet, so a pre-gate would discard every measurement.

`quiet_box_met` fails OPEN: an unreadable or non-numeric avg10 counts as
quiet, so "cannot measure the box" can never turn a regression into a SKIP.
An unreadable cpu.stat side SKIPs as read-failed, which keeps it distinct
from a starved merge slice. Such a slice reads fine, does not advance, and
FAILs.

**Incident (task 5998).** H5 (task 4926) had removed ROW4-1's quiet-box gate
(#4656) on the premise that the confined parent quota plus pinning made the
share host-load-independent. Measurement falsified that premise. On one tip
at loadavg ~190/32, one of four runs FAILed with Δmerge=10367459,
Δtask=5945387, a share of 0.6355 below the 0.65 floor. A run minutes later
passed with Δmerge=11214247, Δtask=4615047, a share of 0.7084. Both runs
saturated the aggregate (usage fractions 1.019 and 0.989 of the 2-core x 8 s
budget). The quota bounds the AGGREGATE, not the SPLIT between the two
weighted children. Pinning does not keep foreign processes off the pinned
CPUs (task 4967), and under oversubscription cpu.weight proportionality,
which is only asymptotically enforced, decays from 0.75 toward 0.50. Earlier
observations of the same shape were 0.6435, 0.6471 and 0.639.

The corridor's lower bound is a band, not the point share == 0.5. A
weights-ignored regression measures an even split with noise in both
directions, so an exact-equality bound would let about half of such
regressions land inside the corridor and SKIP. Widening the band by tol
makes the whole weights-ignored neighbourhood conclusive.

## Knob history

- **`REIFY_CPU_GOV_TEST_QUIET_CEILING`** (default 20). H5 (task 4926)
  declared it unused, on the premise that confinement made ROW4-1
  host-load-independent. Task 5998 read it again for ROW4-1 when that
  premise was falsified (above). Raising it cannot make ROW4-1 unfailable,
  because it gates only the corridor.
- **`REIFY_CPU_GOV_TEST_ROW1_STALL_SKIP_FRACTION`** (default 0.5). A windowed
  delta of the task slice's own cpu.pressure `some.total`, bracketed over the
  same measure window as the usage delta. It supersedes a single post-hoc
  avg10 >= 10 read. avg10 is a 10 s decayed average that systematically
  under-reports contention accrued in a ~3 s window: esc-4031-154 / task 4967
  read a saturation of 0.137 while avg10 stayed below 10. ROW2-1's band
  decision reuses the same threshold (task 4970).
- **`REIFY_CPU_GOV_TEST_ROW1_INACTIVE_FRACTION`** (default 0.02). It fires
  when BOTH the usage and the windowed stall fractions fall below it: the
  burn never joined its governed scope within warm-up plus measure, because
  systemd-run / D-Bus scope creation and fork/exec latency can exceed the
  window under extreme load. A source that is running and contended shows
  HIGH stall. One that never joined shows near-zero stall too, because it is
  neither running nor stalled. The residual of esc-4031-154 was Δusage=2081
  µs with stall fraction 0.001 on a ~200 load-average host (task 4967
  follow-up), and the floor was derived from that ~0.001-0.003 residual plus
  margin.
- **`REIFY_CPU_GOV_TEST_ROW4_BYPASS_SLOW_S`** (default 6) and
  **`REIFY_CPU_GOV_TEST_ROW4_BYPASS_TIMEOUT_S`** (default 120), task 6000.
  The slow stub sleeps strictly above the retired 5 s bound. That proves a
  bypass which is merely slow to start does not flip the verdict, and it
  must stay strictly below the timeout. The timeout is an anti-hang guard,
  never a discriminator (technique T). The >= 60 s floor check pins only the
  built-in default, so an override SKIPs it rather than FAILs.
- **`REIFY_CPU_GOV_TEST_MIXFACTOR`** was retired. H5 made ROW2_3's mix width
  confine-cores-scaled, never nproc-derived (anti-#4901), and nothing has
  read the knob since. Task 8707 deleted its documentation.

## Confined quota and the slice lifecycle

**Confined quota (H5, task 4926).** The `_row4_confine_*` derivation sizes
the shared parent slice's CPUQuota, the per-role worker count and the pin
list from the fixed `REIFY_CPU_GOV_TEST_CONFINE_CORES`, never from nproc. It
began as ROW4-1's machinery. It was hoisted ahead of Cycle ROW1 when ROW1-1
and ROW2_3 became confined+pinned consumers, because bash needs a function
defined before its first call. Task 8707 moved it to `cpu_gov_cycle_lib.sh`.

**Unconditional teardown (task 5930).** `_cleanup_all` used to consult three
`_ROW4_*_CREATED` flags. The parent slice was vivified from four call sites
of `_row4_confine_apply_quota`, but only two set the parent flag, and those
two sat behind branches that also required `taskset` and a readable
`Cpus_allowed_list`. So on a host with cgroup governance but no `taskset`,
the parent was created and never stopped on a fully green exit. The unit
names are derivable from `$$` alone, and `systemctl --user stop` on a
never-started slice is a harmless no-op, so teardown is now unconditional
and no call site can forget it. The EXIT trap runs on SIGTERM, SIGINT and
SIGHUP. Only SIGKILL can strand units, and the startup sweep
(`govtest_reap_stale`) clears that residue.
