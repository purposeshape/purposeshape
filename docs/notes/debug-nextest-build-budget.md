# The debug nextest pass's build budget (task 12901)

Why the workstation's debug nextest step (`debug_nextest`) was killed at its
60-minute wall, and why its build now runs as its own step under its own wall.

Since task 12926 every Rust test pass (debug, release and gui-feature) builds,
and lists, as steps of its own before its run (sections (d) and (e) below; the
measured equivalence of old and split commands is in
`docs/notes/nextest-split-pass-comparison.md`).

Sources, tagged inline:

- **[ledger]** `data/verify-logs/verify-runs.jsonl` in the main checkout,
  read 2026-12-25T09:01Z (6,260 records, 1 malformed line skipped) with the
  probe in appendix (f).
- **[ledger-12907]** the same file, read 2026-12-25T13:34Z (6,267 records,
  1 malformed line skipped) with the probe in appendix (g), over legs started
  from 2026-12-01T00:00Z and ended by 2026-12-25T12:50Z. Task 12907's outer-wall
  figures in (d); (g) defines each one.
- **[ledger-13155]** the same file, read 2026-12-27 (6,386 records, 1 malformed
  line skipped) with the probe in appendix (g) and window end
  2026-12-27T14:50:00. Task 13155's task-leg figures in (d).
- **[seed]** `lane_seed` blocks of those records, and `/home/leo/src/warm-lanes/base/`.
- **[obs]** `data/verify-logs/build-cache-observations.jsonl`.
- **[git]** this repository's history.

Lines that start with **Hypothesis** are readings, not measurements.

## (a) Population

These are `debug_nextest` steps that carry an rc, in the 7 days 2026-12-17T20:45Z
to 2026-12-24T20:45Z, by step start [ledger]:

| role | lanes | steps | killed (rc 124) | rc 100 | rc 0 |
|---|---|---|---|---|---|
| merge | `_merge-verify` | 12 | 5 | 1 | 6 |
| merge | `_spec-*` | 4 | 3 | 0 | 1 |
| merge | `_mainprobe-*` | 16 | 8 | 0 | 8 |
| task | `_lane-*` | 52 | 18 | 1 | 33 |
| offline | `_offline-deep` | 55 | 0 | 2 | 53 |

The `_mainprobe-*` lanes also run as role merge. The offline role's
`test_wall_default` is 13h, so it is never killed at 60m.

Since 2026-12-01 [ledger], 68 of 691 `debug_nextest` steps were killed: 32 merge,
35 task and 1 background. No `release_nextest` step (449) and no
`gui_feature_nextest` step (371) was killed. This is a workstation-wide shape
of the debug pass, in every role whose wall is 60m. It is neither a merge-lane
problem nor a few task instances.

## (b) Q1: why the build is slow in a warm lane

**Volume.** The debug pass rebuilds the workspace's test binaries.
sccache cannot cache a test binary: its `not_cached` reason is `crate-type`
(PRD `docs/prds/warmer-builds-merge-verify.md` §2 counts about 745 of them). The
five `_mainprobe` debug steps of 2026-12-21 each recorded 751 to 754
`crate-type` requests [ledger], so each step rebuilt every test binary. Their
pre-exec seconds (the build plus nextest's listing) were 451, 628, 1,142, 1,001
and 2,797, and the last three were killed.

Warm base generations advanced about one a day [seed]. A generation's first seed
record is dated: 665 12-16, 666 12-18, 667 12-19, 668 and 669 12-20, 670 12-22,
671 12-23, 672 12-24 and 673 12-25 02:30. Generation 673's directory was written
at 01:28 to 01:30Z, with basecommit `84868dd1a1`.

The two 2026-12-25 `_mainprobe` kills ran on heads that generation 673 did not
cover [git]. Head `5f694d1fac` was 5 first-parent commits past `84868dd1a1` and
`638ae55769` was 22. Their crate diffs against the base touch reify-audit,
reify-eval-core, reify-lsp and reify-test-support, and the second also touches
reify-eval-instances and reify-eval-solve. reify-test-support is named in the
manifests of 26 of the 48 crates under `crates/` [git], so a change to it
rebuilds the test binaries of all of them.

`_merge-verify` has no `lane_seed` record. It is never reseeded and carries
whatever its previous verify built.

The `lane_seed.fingerprint.units_written_since_seed` field does **not**
separate fast builds from slow ones. A step whose pre-exec took 24 s had 1,638
units, and one that took 2,947 s had 1,138. The field counts everything the
lane wrote since its seed, not the step's own work.

**Contention.** The same work, about 751 test units, took from 451 to 2,797 s
across the 12-21 series. The one-minute load at step start (160, 181, 89, 156
and 139) does not order them, because it is a single sample at the start of a
build that ran for minutes.
Hypothesis: CPU and memory share over the build's whole span sets the spread.
The ledger's concurrency snapshot is taken only at the step's two edges, so it
cannot show this.

**Only a previous debug pass warms these units.** The same merge's clippy leg
builds check-mode metadata, and its release pre-builds build the release
profile. Neither builds a debug test binary. The retry on the same head after a
kill built in seconds [ledger]:

| head | lane | killed pre-exec (s) | retry pre-exec (s) |
|---|---|---|---|
| fd8f9d00cf | `_merge-verify` | 685 | 63 |
| 53f4eeaa97 | `_merge-verify` | 978 | 70 (the retry then red, rc 100) |
| 344d51b38e | `_merge-verify` | 2,900 | 27 |
| 7e8f404d82 | task lane | 1,518 | 50 |
| 53b51e6f21 | `_merge-verify` | never reached execution | 1,783, killed again; next retry 189 |

**Listing is small.** A warm retry's pre-exec is the freshness check plus
listing of about 780 binaries, and took 27 to 189 s.

**Builds over the wall.** Five killed steps in the window never reached test
execution, because their build alone used the 3,600 s. They ran at 12-19 17:25,
12-23 13:03, 16:55 and 18:47 (task lanes) and 12-23 17:20 (`_merge-verify`).
The killed steps that did reach execution had pre-exec of 685 to 3,442 s.

**The sccache view went dark on 2026-12-22.** `~/.config/reify-canon/host.toml`
was set to `policy = "incremental"` (file mtime 2026-12-22 12:47:11Z). From then
on [obs], the workstation's (`leo-MS-7C35`) rows read `backend: none, policy:
incremental` (task rows from 12-22, merge rows from 12-23), against
`backend: shared` on 12-21. The killed steps' `crate-type` deltas read 0 to 130
from 12-23 13:03 on [ledger]. Hypothesis: canon builds no longer go through
sccache, so the ledger's sccache snapshot no longer sees the build. That is an
instrument gap, not evidence that the rebuild stopped.

## (c) Q2: did the 2026-12-23 dev-profile change end it?

The 2026-12-23 Cargo.toml change landed on main in merge `9970ef37b18` ("Merge
task/11516 into main", 2026-12-23T09:26:33Z) [git]. It carries two commits:

- `d377b6f869a`, authored 2026-12-20: `[profile.dev.package.reify-eval-core]
  opt-level = 1`. This is the one setting change.
- `16eebf247d0`: comment lines only.

It did not end the kills. After that landing there were 12 debug kills
[ledger]: 4 merge (`_merge-verify` 12-23 17:20 and 18:43, `_mainprobe` 12-25
03:41 and 05:33) and 8 task.

From 2026-12-24 08:37Z on, 9 merge-role debug steps ran. Seven passed, with walls
of 2,556 to 3,549 s. Two were killed: the 12-25 `_mainprobe` steps above, in
lanes seeded from generation 673, with pre-exec of 1,127 and 1,923 s, killed
2,474 and 1,677 s into execution.

## (d) Q3: the fix, and what it leaves

**What changed.** The debug profile pass now runs as two steps inside the held
test slot (task 12901):

1. `timeout --kill-after=60 <REIFY_VERIFY_TEST_BUILD_TIMEOUT> <prio>cargo nextest run
   --no-run <selector>[ --release][ --features f] --config-file <cfg>`. This is
   ledger phase `debug_nextest_build`.
2. The run, unchanged and still under `REIFY_VERIFY_TEST_TIMEOUT`. For it, the
   build is now a freshness check.

Both walls default to 60m, and a role's `test_wall_default` replaces both
defaults (offline: 13h). The build carries the run's cargo-side arguments and
config, and none of its run-only flags. nextest applies a filterset after
listing, so a filtered or retry-narrowed run builds the same thing.

The release (90m) and gui-feature (45m) passes kept one wall over build and
run, since neither was killed in the period above. Task 12926 then split every
pass into build, listing and run: the release build has
`REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE` (60m), the gui-feature build
`REIFY_VERIFY_GUI_FEATURE_TEST_BUILD_TIMEOUT` (45m), every listing
`REIFY_VERIFY_TEST_LIST_TIMEOUT` (10m), and each run knob now walls the run
alone.

**Why splitting is safe.** For the debug and gui-feature passes, each half gets
the wall the whole pass had, so no step that the old wall passed can be killed
by the new one. Before the split, a slow build turned into a kill. That kill
cost the whole leg plus a retry, and the retry passed only because the killed
attempt had left the build warm.

The release pass is the exception. Its build has 60m, where the old 90m wall
covered build and run together, so a release build of 60 to 90m, which the old
wall let through, is now killed, by name. The measured basis: release build
plus listing on merge legs since 2026-12-01 (n=98) peaked at 3,362 s, leaving
238 s, about 6.6%, under the 3,600 s build wall. The 1-minute load average
around that step was 123 at its start and 168 at its end, and the next-longest
(2,684 s) started at 250 [ledger, read 2026-12-26]. Under the split the build
alone takes at most that figure, since the listing now has its own wall.

60m was preferred over a wider release build wall for two reasons. It mirrors
task 12901's debug choice. And every release build second is a second in the
merge outer-wall chain (see the **Merge** item below): a 90m release build
would put that chain at 19,200 s, equal to the merge outer wall. That leaves
none of the 1,800 s margin tasks 5383 and 12907 kept, and keeping the margin
would mean raising `merge_verify_cold_command_timeout_secs` again, to 21,000 s.

In the window, passing runs' execution took 947 to 2,946 s (merge) and up to
2,894 s (task) [ledger], so each would fit a run wall of its own. The two 12-25
kills had built for 1,127 and 1,923 s, and had run 2,474 and 1,677 s of
execution when the wall fired.
Hypothesis: under the split, both runs would have finished inside their own
60m. The kill cut their execution short, so its full length is not in the
record.

**What it does not fix.**

- **Build length.** A build over 60m is still killed: those five steps would
  be killed now too, by the build step. The kill now reads as rc 124 on
  `debug_nextest_build`, which names the build.
- **The leg's outer wall.** Task 12907 decided it for each role. The figures
  below are [ledger-12907]. "Net of admission waits" means minus the walls of
  the leg's `test_slot_acquire` and `psi_gate` steps, the two clock-stop
  admission waits; appendix (g) gives each figure's computation.
  - **Merge.** Task 12907 raised `merge_verify_cold_command_timeout_secs` so
    that it covers the debug build wall too. Task 12926 raised it again, to
    19200: the outer wall now covers each default pass's build, listing and
    run walls, debug 3,600 + 600 + 3,600 and release 3,600 + 600 + 5,400,
    17,400 s under 19,200 s. The arithmetic is in that key's comment block in
    `dark-factory-orchestrator.yaml`, its single source.
    `TestMergeOuterWall` in `tests/infra/test_verify_role_policy.py` counts
    each pass's build and listing walls. The measured basis: merge legs (n=231) peaked at
    8,268 s, and none reached the old wall. Net of admission waits, the segment
    before the debug pass had p90 3,535 s, and the segment after a passing debug
    pass had p90 1,685 s. A debug pass can now take up to 120m inside its two
    walls. Between two such p90 segments, a debug pass over 5,580 s (about 93m)
    takes the leg past 10,800 s, and a full 7,200 s pass makes it 12,420 s.
  - **Task.** `verify_command_timeout_secs` stays 7200. Its value is a
    temporary bump that Leo holds, and its recorded direction is down: task
    4665's runbook, step 8, says not to re-add the 7200 s override. Raising it
    is a human ruling and is not made here. It equals the task role's build wall
    plus its run wall, 3,600 + 3,600 s. Task legs (n=353), net of the test-slot
    and PSI-gate admission waits, peaked at 6,396 s. Since task 12926 the task
    chain is build 3,600 + list 600 + run 3,600 = 7,800 s, against the 7,200 s
    that Leo holds. The run's own pre-exec after a separate debug build, which
    bounds the listing, measured p50 17 s and max 92 s (n=26 debug runs after
    task 12901's split, [ledger] read 2026-12-26). No wall is raised here.
  - **Cold task legs (task 13155).** On the workstation, the 7200 s above applied
    to warm legs only. A leg is cold while its checkout's `.task/` has no
    `verify_warmed` marker yet. Until task 13155 a cold leg run on the
    workstation ran under dark-factory's own 5400 s default. There,
    `verify_cold_command_timeout_secs` is now 7200, equal to the warm wall, so
    this does not raise the wall Leo holds. Basis [ledger-13155]: task test legs
    (n=378), net of admission waits, peaked at 6,409 s (task/12032: a 7,264 s
    wall less an 855 s slot wait), with p99 5,329 s. Three legs were over
    5,400 s, all passing, and none was over 7,200 s, so nothing recorded
    supports a higher value. Probe (g) does not print those two counts: each is
    the number of legs whose net wall, as (g) defines it, exceeds the bound.
    The basis covers workstation legs only: the `lane` of all 378 is under
    /home/leo/src/warm-lanes/worktrees. It has a second limit: a leg killed at
    the outer wall leaves no ledger record. The killed test legs of task/12928
    are absent from it; the orchestrator journal's failure line for one of them
    reads "wall-clock budget (5400s), wall time 6736.2s".
    It has a third: the ledger does not record whether a leg was cold, so the
    378 mix warm and cold legs. The three over 5,400 s ran warm: a cold leg was
    killed at 5,400 s, and the orchestrator journal has no "Cold-cache verify"
    line at the start of any of the three. How long a cold leg runs past 5,400 s
    is therefore unmeasured.
    A leg dispatched to a remote host is always cold, but
    `verify_cold_command_timeout_secs` in reify's yaml does not reach it. It
    takes its wall from that host's own config, rendered from `host_config` in
    the verify-host roster (dark-factory SETUP.md, "The per-host YAML"). Since
    2026-12-29 (esc-13158-1) that `host_config` gives the remote verify hosts
    reify's walls: warm 7200 s, cold task 7200 s and cold merge 19200 s, the
    last sized to cover the debug and release passes' build, listing and run
    walls (17,400 s; see **Merge** above).
  - **Why no build wall was lowered instead.** Passing debug pre-exec (the
    build plus listing) reached 2,751 s on task legs (17 of 297 over 30m) and
    2,549 s on merge legs (3 of 131 over 30m). A shorter build wall would kill
    builds that the old single wall passed.
  - **The residual.** A task leg whose build and run both approach their walls
    reaches the 7200 s outer wall first, and that kill names no step. Before
    task 12901, the single 60m wall killed every debug pass over 60m. Task
    12926's listing widens this residual by at most its 600 s wall.

**Levers left to dark-factory.** Reify ships the primitive; dark-factory wires
the invocation.

- **A warmer seed**: a faster base refresh cadence, or reseeding the
  `_merge-verify` / `_spec-*` / `_mainprobe-*` lanes near the head. Measurement
  it needs: per seeded debug build, the first-parent distance from the seed's
  basecommit to the head, and which crates that diff touches, joined to the
  build step's wall (`debug_nextest_build.wall_secs`, available from this
  change on). A single landing that touches reify-test-support still rebuilds
  every test binary, so no seed policy replaces the budget split.
- **Admission during a local merge** (DF 9984). Measurement it needs: the build
  step's wall against the number of concurrent verifies over its whole span,
  not only at its edges.

## (e) Ledger semantics change

From this task's landing on main, a debug pass's build has its own
`debug_nextest_build` step: cargo-bearing, so it gets its own sccache and
concurrency pair, its own wall and its own rc, and no JUnit split. The
`debug_nextest` step's `nextest.pre_exec_secs` is then only listing plus a
freshness check.

To compare debug pre-exec across the cutover, add the build step's
`wall_secs` to the later records' `pre_exec_secs`. Never compare the two raw
values. The E11/E12 recipe in `docs/notes/verify-instrumentation-ledger.md`
assumes the old meaning.

## (f) Appendix: the probe

Read-only, stdlib only: `python3 -I probe.py <verify-runs.jsonl> [window-end-iso]`.
It prints the tables above (window end defaults to 2026-12-24T20:45:00).

```python
"""Read-only probe of verify-runs.jsonl: the debug nextest pass's kills and their build/run split.

Usage: python3 -I 12901-probe.py <verify-runs.jsonl> [window-end-iso]
Prints the tables of docs/notes/debug-nextest-build-budget.md. Reads one file, writes nothing.
"""

import json
import sys
from collections import Counter, defaultdict
from datetime import datetime, timezone


def epoch(iso):
    return datetime.fromisoformat(iso).replace(tzinfo=timezone.utc).timestamp()


def iso(ts):
    return datetime.fromtimestamp(ts, timezone.utc).strftime("%m-%d %H:%M")


def lane_class(lane):
    name = (lane or "").rstrip("/").rsplit("/", 1)[-1]
    for prefix in ("_merge-verify", "_spec-", "_mainprobe-"):
        if name.startswith(prefix):
            return prefix.rstrip("-")
    return "task-lane" if name.startswith("_lane-") else name or "?"


def stat_delta(step, *keys):
    pair = step.get("sccache") or {}
    try:
        values = []
        for edge in ("before", "after"):
            node = pair[edge]["stats"]
            for key in keys:
                node = node.get(key, 0) if isinstance(node, dict) else 0
            values.append(node or 0)
        return values[1] - values[0]
    except (KeyError, TypeError):
        return None


def load_before(step):
    try:
        return step["concurrency"]["before"]["host"]["loadavg_1"]
    except (KeyError, TypeError):
        return None


def records(path):
    bad = 0
    out = []
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            try:
                out.append(json.loads(line))
            except ValueError:
                bad += 1
    return out, bad


def split(step):
    n = step.get("nextest") or {}
    return n.get("pre_exec_secs"), n.get("exec_secs")


def fmt(value):
    return "-" if value is None else f"{value:,.0f}"


def main():
    path = sys.argv[1]
    end = epoch(sys.argv[2]) if len(sys.argv) > 2 else epoch("2026-12-24T20:45:00")
    start = end - 7 * 86400
    since = epoch("2026-12-01T00:00:00")
    runs, bad = records(path)
    print(f"records {len(runs)}, malformed lines skipped {bad}; window {iso(start)} .. {iso(end)} UTC")

    steps = []  # (record, step)
    for run in runs:
        for step in run.get("steps") or []:
            if step.get("rc") is not None:
                steps.append((run, step))

    print("\n(a) debug_nextest steps with an rc in the 7-day window, by role and lane class")
    table = defaultdict(Counter)
    for run, step in steps:
        if step.get("phase") != "debug_nextest" or not (start <= (step.get("began_at") or 0) < end):
            continue
        key = (run.get("role"), lane_class(run.get("lane")))
        table[key]["steps"] += 1
        table[key][f"rc {step['rc']}" if step["rc"] in (124, 100) else ("rc 0" if step["rc"] == 0 else "rc other")] += 1
    for key in sorted(table, key=str):
        print(f"  {key[0]:<10} {key[1]:<14} {dict(table[key])}")

    print("\n(a) since 12-01: rc 124 per phase and role, of steps with an rc")
    kills, totals = defaultdict(Counter), Counter()
    for run, step in steps:
        phase = step.get("phase")
        if phase not in ("debug_nextest", "release_nextest", "gui_feature_nextest", "debug_nextest_build"):
            continue
        if (step.get("began_at") or 0) < since:
            continue
        totals[phase] += 1
        if step["rc"] == 124:
            kills[phase][run.get("role")] += 1
    for phase in sorted(totals):
        print(f"  {phase:<20} steps {totals[phase]:>4}  killed {dict(kills[phase])}")

    print("\n(b) killed debug_nextest steps in the window (pre-exec = build + listing; '-' = never reached execution)")
    print("  began        role/lane              head        wall   pre-exec  units_since_seed  base_gen  crate-type  load")
    killed = []
    for run, step in steps:
        if step.get("phase") != "debug_nextest" or step["rc"] != 124:
            continue
        if not (start <= (step.get("began_at") or 0) < end + 86400):
            continue
        killed.append((run, step))
        pre, _ = split(step)
        seed = run.get("lane_seed") or {}
        fp = seed.get("fingerprint") or {}
        gen = ((seed.get("seed") or {}).get("base_gen") or "").rsplit(".", 1)[-1] or "-"
        print(
            f"  {iso(step['began_at'])}  {run.get('role')}/{lane_class(run.get('lane')):<14} {run.get('head', '')[:10]}  "
            f"{fmt(step.get('wall_secs')):>6}  {fmt(pre):>8}  {fmt(fp.get('units_written_since_seed')):>16}  {gen:>8}  "
            f"{fmt(stat_delta(step, 'not_cached', 'crate-type')):>10}  {fmt(load_before(step))}"
        )

    print("\n(b) the next debug_nextest step on the same head after a kill (the retry)")
    by_head = defaultdict(list)
    for run, step in steps:
        if step.get("phase") == "debug_nextest":
            by_head[run.get("head")].append((step["began_at"], run, step))
    for run, step in killed:
        later = sorted(item for item in by_head[run.get("head")] if item[0] > step["began_at"])
        if later:
            _, retry_run, retry = later[0]
            pre, _ = split(step)
            retry_pre, _ = split(retry)
            print(
                f"  {run.get('head', '')[:10]} {lane_class(run.get('lane'))} -> {lane_class(retry_run.get('lane'))}: "
                f"pre-exec {fmt(pre)} -> {fmt(retry_pre)} s (retry rc {retry['rc']})"
            )

    print("\n(b) passing debug_nextest steps in the window: execution and pre-exec seconds, by role")
    passing = defaultdict(list)
    for run, step in steps:
        if step.get("phase") == "debug_nextest" and step["rc"] == 0 and start <= step["began_at"] < end:
            pre, exe = split(step)
            if exe is not None:
                passing[run.get("role")].append((exe, pre, step.get("wall_secs")))
    for role, rows in sorted(passing.items(), key=str):
        exes = sorted(r[0] for r in rows)
        pres = sorted(r[1] for r in rows if r[1] is not None)
        print(f"  {role:<10} n={len(rows):>3} exec {fmt(exes[0])}..{fmt(exes[-1])}  pre-exec {fmt(pres[0])}..{fmt(pres[-1])}")

    print("\n(b) seeded lanes: units written since seed vs debug pre-exec (rc 0 or 124, window)")
    seeded = []
    for run, step in steps:
        fp = ((run.get("lane_seed") or {}).get("fingerprint") or {})
        pre, _ = split(step)
        if step.get("phase") == "debug_nextest" and start <= step["began_at"] < end and fp.get("units_written_since_seed") is not None:
            seeded.append((pre if pre is not None else float("inf"), fp["units_written_since_seed"], step["rc"], lane_class(run.get("lane"))))
    for pre, units, rc, lane in sorted(seeded)[:6] + [("...", "", "", "")] + sorted(seeded)[-6:]:
        print(f"  pre-exec {pre if isinstance(pre, str) else fmt(pre):>8}  units {units}  rc {rc}  {lane}")

    print("\n(c) debug_nextest steps from 12-24 08:37Z on (merge role)")
    for run, step in steps:
        if step.get("phase") == "debug_nextest" and run.get("role") == "merge" and step["began_at"] >= epoch("2026-12-24T08:37:00"):
            pre, exe = split(step)
            gen = (((run.get("lane_seed") or {}).get("seed") or {}).get("base_gen") or "").rsplit(".", 1)[-1] or "-"
            print(
                f"  {iso(step['began_at'])} {lane_class(run.get('lane')):<14} rc {step['rc']:>3}  wall {fmt(step.get('wall_secs')):>6}  "
                f"pre-exec {fmt(pre):>6}  exec {fmt(exe):>6}  base_gen {gen}  head {run.get('head', '')[:10]}"
            )


main()
```

## (g) Appendix: the outer-wall probe (task 12907)

Read-only, stdlib only: `python3 -I probe.py <verify-runs.jsonl> [window-end-iso]`.
It prints the [ledger-12907] figures in (d). The window end defaults to
2026-12-25T12:50:00, the read behind task 12907's plan, so a later read of the
same ledger gives the same figures. Each figure is defined as follows:

- **Legs**: records with action `test` and that role, started from
  2026-12-01T00:00Z and ended by the window end. A leg's wall is the record's
  `wall_secs`.
- **Net of admission waits**: minus the `wall_secs` of the leg's
  `test_slot_acquire` and `psi_gate` steps, the two clock-stop admission waits.
- **Pre-debug segment**: from the leg's start to the start of the debug pass's
  first step, net of the admission waits in that span. Once a pass's build is
  its own step (`debug_nextest_build`, see (e)), that step is its first.
- **Post-debug segment**: for a passing debug pass (`debug_nextest` rc 0),
  from that step's end to the leg's end, net of the admission waits in that span.
- **p50 / p90 / p99**: the value at sorted index floor(q/100 * n).
- **Pre-exec**: `nextest.pre_exec_secs` of each passing debug pass in records of
  that role of any action, `test` and `all` (hence n=131 and n=297 against 130
  and 296 test legs with a passing debug pass). After the cutover in (e) it
  adds the build step's `wall_secs`.

Task 12907's plan first took these figures from an untracked probe. That probe
gives the same figures as this one except for the post-debug segment, which it
summed as the walls of the steps after the pass (p90 1,683 s merge, 473 s task).
Here the segment is the clock span, the same measure the leg wall uses, so it
also counts the gaps between steps (p90 1,685 s and 475 s).

```python
"""Read-only probe of verify-runs.jsonl: test-leg walls and the segments around the debug pass.

Usage: python3 -I 12907-probe.py <verify-runs.jsonl> [window-end-iso]
Prints the outer-wall figures of docs/notes/debug-nextest-build-budget.md (d). Reads one file,
writes nothing.
"""

import json
import sys
from datetime import datetime, timezone

SINCE = "2026-12-01T00:00:00"
ADMISSION = ("test_slot_acquire", "psi_gate")  # clock-stop admission waits, netted out


def epoch(iso):
    return datetime.fromisoformat(iso).replace(tzinfo=timezone.utc).timestamp()


def pct(values, q):
    """The value at sorted index floor(q/100 * n), clamped to the last."""
    ordered = sorted(values)
    return ordered[min(int(q / 100 * len(ordered)), len(ordered) - 1)]


def admission(steps):
    return sum(s.get("wall_secs") or 0 for s in steps if s.get("phase") in ADMISSION)


def debug_pass(steps):
    """(first index, run step) of the debug pass; the first index is its build step once that exists."""
    first = None
    for i, step in enumerate(steps):
        if step.get("began_at") is None:
            continue
        if step.get("phase") in ("debug_nextest_build", "debug_nextest") and first is None:
            first = i
        if step.get("phase") == "debug_nextest":
            return first, step
    return None, None


def pre_exec(steps, run):
    """Build plus listing: pre_exec_secs, plus the build step's wall once it is its own step."""
    value = (run.get("nextest") or {}).get("pre_exec_secs")
    if value is None:
        return None
    build = [s for s in steps if s.get("phase") == "debug_nextest_build" and s.get("rc") == 0]
    return value + sum(s.get("wall_secs") or 0 for s in build[:1])


def fmt(value):
    return f"{value:,.0f}"


def main():
    path = sys.argv[1]
    end = epoch(sys.argv[2]) if len(sys.argv) > 2 else epoch("2026-12-25T12:50:00")
    since = epoch(SINCE)
    records, bad = [], 0
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            try:
                records.append(json.loads(line))
            except ValueError:
                bad += 1
    window = [r for r in records if since <= r["started_at"] and r["ended_at"] <= end]
    print(f"records {len(records)}, malformed lines skipped {bad}; legs started from {SINCE}Z, ended by "
          f"{datetime.fromtimestamp(end, timezone.utc):%Y-%m-%dT%H:%MZ}")
    for role in ("merge", "task"):
        legs = [r for r in window if r.get("role") == role and r.get("action") == "test"]
        walls = [r["wall_secs"] for r in legs]
        nets = [r["wall_secs"] - admission(r.get("steps") or []) for r in legs]
        pres, posts = [], []
        for r in legs:
            steps = r.get("steps") or []
            first, run = debug_pass(steps)
            if run is None:
                continue
            pres.append(steps[first]["began_at"] - r["started_at"] - admission(steps[:first]))
            if run.get("rc") == 0:
                after = steps[steps.index(run) + 1:]
                posts.append(r["ended_at"] - run["ended_at"] - admission(after))
        print(f"\n{role}: test legs n={len(legs)}")
        print(f"  leg wall          max {fmt(max(walls))}  p99 {fmt(pct(walls, 99))}  "
              f"at or over the old merge wall (10,800): {sum(w >= 10800 for w in walls)}")
        print(f"  net of admission  max {fmt(max(nets))}  p99 {fmt(pct(nets, 99))}")
        print(f"  pre-debug         n={len(pres)}  p50 {fmt(pct(pres, 50))}  p90 {fmt(pct(pres, 90))}  "
              f"max {fmt(max(pres))}")
        print(f"  post-debug (pass) n={len(posts)}  p50 {fmt(pct(posts, 50))}  p90 {fmt(pct(posts, 90))}  "
              f"max {fmt(max(posts))}")
        values = []
        for r in window:
            if r.get("role") != role:
                continue
            steps = r.get("steps") or []
            _, run = debug_pass(steps)
            if run is not None and run.get("rc") == 0 and pre_exec(steps, run) is not None:
                values.append(pre_exec(steps, run))
        print(f"  passing debug pre-exec, any action  n={len(values)}  max {fmt(max(values))}  "
              f"over 1,800: {sum(v > 1800 for v in values)}  over 2,400: {sum(v > 2400 for v in values)}")


main()
```
