# Verify instrumentation ledger

Task 7424 implements Leo's ruling **R13** (2026-09-11; verify-speed study
`plans/verify-speed-study-reify-2026-09-10.md`, item 1, §1.2, AL-5). Before
this task, no **passing** reify gate left any phase record. The study's phase
profile was therefore reconstructed from 39 *failed* logs, and that sample is
biased. Each verify run now appends one JSON record to an append-only ledger,
and lane seeding leaves a stamp that the record reads.

Consumers:

| Consumer | Reads |
|---|---|
| **E1**: phase walls and per-verify sccache for passing gates | `steps[].wall_secs`, `steps[].nextest`, `steps[].sccache`, `steps[].run_all` |
| **E2**: the seed→first-build tax in production (feeds **D6**) | `lane_seed` |
| **E11**: cold rebuild after the debuginfo profile change (8c/8d) | `debug_nextest` `nextest.pre_exec_secs`, split at a cutover date |
| **E12**: wrapper-off + incremental A/B (8b shape ii) | compile residue per arm; the arm shows in `sccache.before.reason` |
| **E13**: release-skip firing rate | `release_pass.decision` |
| **D6**: fund the `env!()` relocation sweep only if the tax is ≥ 1 time-averaged core | E2's numbers |
| **8827**: local merge-weight A/B: phase walls per concurrency stratum and window | `phase-report` (`started_at`, `wall_secs`, `steps[].wall_secs`, `steps[].concurrency`, `steps[].nextest`) |
| **12931** (skip-unchanged-tests γ), and an operator asking what the test-unit cache saves or would save | `steps[].test_units` |

## Where the ledger lives, and why reify owns it

`<main checkout>/data/verify-logs/verify-runs.jsonl`. `REIFY_VERIFY_LEDGER_DIR`
overrides the directory. Writers are serialised by `flock` on the sibling
`verify-runs.jsonl.lock`, and each record is a single `O_APPEND` write of one
line. `data/verify-logs/` is git-ignored. It also holds the flaky ledger and
`run-all-skip-state.json`.

Reify owns the ledger because dark-factory archives nothing from a passing
verify that reify could extend. It lives in the **main** checkout, not the
running worktree, because every verify worktree is cleaned or deleted
afterwards (the `_merge-verify` reseed, the `_mainsweep-*` teardown). The main
checkout is resolved by `scripts/lib_main_checkout.sh`, the same resolution
`REIFY_BACKGROUND_SWEEP_LEDGER` uses.

## Activation

A run records only when **all** of the following hold:

- it is an executed plan; `--print-plan` never records;
- it is **top-level**: `REIFY_VERIFY_RUN_ID` is unset on entry;
- `python3` and `scripts/verify-ledger.py` are present;
- a ledger directory resolves: `REIFY_VERIFY_LEDGER_DIR`, or the default,
  which refuses a run beneath reify's infra harness (below).

A recording run exports `REIFY_VERIFY_RUN_ID` to its whole process tree. Any
verify.sh started beneath it inherits the id, counts as **nested**, and
records nothing. That covers the infra suites the gate runs.

A suite run by hand (`bash tests/infra/test_x.sh`, or
`bash tests/infra/run_all.sh`) has no recording run above it. Many suites
execute verify.sh for real with stub cargo, and their runs carry whatever role
the suite stamped, so the **default** ledger also refuses any run that has
reify's infra harness among its ancestors. The harness is a process whose
argv names `tests/infra/run_all.sh` or a `tests/infra/test_*.sh` / `.py`,
resolved against that process's cwd (`verify-ledger.py harness-ancestor`). A
suite that wants a record passes its own `REIFY_VERIFY_LEDGER_DIR`, as the
ledger's own suites do.

Every instrument is fail-open: it never changes the plan, stdout or the exit
code. A failure lands in the record's `instrument_errors`. A failure no record
can carry goes to verify.sh's stderr as a `verify-ledger.py:` line instead.
That covers a failed finalize: an unwritable ledger, a crash composing the
record, or a missing `meta.json` after a failed run-begin. A failed run-begin
includes a plan step whose phase tag is unknown: such a run writes no record,
and its stderr names the tag. verify.sh deletes
the journal right after finalize, so a failed finalize reports there along
with the journal errors its unwritten record would have carried.

The read-only readers, `sccache-report` and `phase-report`, are not
instruments and fail loudly: an error exits non-zero with a traceback, never 0
with an empty readout.

Any verify started in a sandboxed agent's process tree runs inside the agent's
landlock write-set. That covers two routes: a verify the agent starts by hand
in its lane and, where the agent's write-set lets it make one, the
`hooks/pre-commit` gate of a hook-gated direct-main docs commit (a route found
while planning dark-factory task 4627). The hook runs `hooks/project-checks`,
which execs
`scripts/verify.sh all --profile debug --scope staged --include-infra`. Where
the write-set excludes `<main checkout>/data/verify-logs`, the append raises
`PermissionError`: on creating the directory when it is absent, or on opening
`verify-runs.jsonl.lock` when the directory exists. The run leaves a
`verify-ledger.py: finalize: ... (no ledger record written)` line on stderr
instead of a record. The verify outcome and the commit are unaffected.

**If a sandboxed agent makes a docs commit on main, its gate run is left
unrecorded, by decision (task 9994).** No consumer listed at the top of this
note reads such a record. A docs-commit gate records role `task`,
`scope: "staged"` and only `infra_selective` steps. The record has no cargo
step, so it carries no `sccache` or `concurrency` sample, and its lane is the
main checkout, which has no seed stamp, so `lane_seed` is `null`. The
merge-gate recipes filter on role `merge`, E2 and D6 read `lane_seed`, and
`sccache-report` reads cargo steps. For this gate the stderr line is then the
whole trace, and it is expected.

Task 9994's ruling does not cover a verify the agent starts by hand in its
lane. Its cost to E2 / D6 and `sccache-report` is under Known blind spots.

| Knob | Meaning |
|---|---|
| `REIFY_VERIFY_LEDGER_DIR` | Ledger directory (default `<main checkout>/data/verify-logs`, which refuses a run beneath the infra harness). |
| `REIFY_VERIFY_LEDGER_LANE_DIR` | Lane whose seed stamp the record reads (default: the running checkout). |
| `REIFY_VERIFY_RUN_ID` | Internal. Inheriting it marks a run as nested. |
| `REIFY_RUN_ALL_TIMING_OUT` | Internal. Exported around each plan step; `run_all.sh` consumes it, unsets it, and copies its event records there (`scripts/lib_event_log.sh`'s `EVENT_LOG_COPY_TO` sink). |
| `REIFY_VERIFY_LEDGER_PROC_ROOT` | Test hook: the `/proc` the concurrency scan and the harness check read. |

While a run is in flight, its journal lives in
`${TMPDIR:-/tmp}/reify-verify-journal.XXXXXX`. Finalize runs once, from
verify.sh's EXIT/INT/TERM/HUP cleanup, composes the record and removes the
journal.

## Record schema `reify.verify-run/1`

One JSON object per line.

| Field | Meaning |
|---|---|
| `schema` | `"reify.verify-run/1"` |
| `run_id` | `<epoch>-<pid>-<random>`, the value exported as `REIFY_VERIFY_RUN_ID`. |
| `role`, `role_raw` | Effective `DF_VERIFY_ROLE` (defaults to `task`), and the raw inherited value (`null` if unset). |
| `action`, `profile`, `scope` | verify.sh's resolved arguments. |
| `lane` | The lane dir the seed stamp is read from. |
| `branch`, `head`, `tree_oid` | Git identity of the checkout that ran. |
| `started_at`, `ended_at`, `wall_secs` | Epoch seconds. `started_at` is taken at verify.sh's startup, `ended_at` in its exit cleanup. |
| `exit_code`, `verdict`, `signal` | The executor's exit (the failing step's rc; 130/143/129 on INT/TERM/HUP). `verdict` is `pass` or `fail`. `signal` is `INT`, `TERM`, `HUP` or `null`. |
| `release_pass` | `{decision, release_delta_skip_raw}`, described below. |
| `steps` | One object per plan entry, in plan order, executed or not. |
| `lane_seed` | Seed forensics, or `null` when the lane has no seed stamp. |
| `instrument_errors` | Lines describing instrument failures. Empty on a clean run. |

### `release_pass`

- `decision` is `skipped-delta-clean` when the plan carries the
  `RELEASE-PASS: skipped (delta-clean)` marker. It is `planned` when a
  `release_nextest` step is in the plan, and `absent` otherwise (for example a
  debug-only profile).
- `release_delta_skip_raw` is verify.sh's own `_RELEASE_DELTA_SKIP` decision
  (`"0"` or `"1"`), not the input knob.

### `steps[]`

| Field | Meaning |
|---|---|
| `index`, `cmd` | Position in the plan, and the plan line verbatim. |
| `phase` | The step's typed phase, as the planner tagged it (below). |
| `began_at`, `ended_at`, `wall_secs`, `rc` | Per-step timing. All are `null` for a step that never ran, because the executor stops at the first failure. |
| `sccache` | `{before, after}`, raw `sccache --show-stats --stats-format=json` objects. Present on cargo-bearing steps only. When the wrapper is not sccache, or the call fails, the value is `{available: false, reason}` instead. |
| `concurrency` | `{before, after}`, one per sccache snapshot. Contents are described below. |
| `nextest` | The JUnit split, on nextest steps only. |
| `test_units` | What dark-factory's test-unit cache did with the step's tests, on a step that was handed its session (described below). |
| `run_all` | `run_all.sh`'s run, phase and member timing, folded from the event records it copied to the step file. Present on any step whose process tree ran it (normally `infra_pool`). |

**Phases.** The normative definition is `Phase` in
`scripts/reify_verify/phase.py`, with its `cargo_bearing` and `nextest`
properties. Each plan step carries its phase (`Step.phase`). The executor
writes it with the step's render to `<journal>/plan.json`, whose format
`scripts/reify_verify/journalplan.py` owns, and run-begin rejects any tag that
is not a `Phase` value. A step of kind `cargo`, and only
such a step, carries a cargo-bearing phase.

- **Cargo-bearing** (these carry sccache and concurrency snapshots):
  `debug_nextest`, `release_nextest`, `gui_feature_nextest`,
  `debug_nextest_build`, `debug_nextest_list`, `release_nextest_build`,
  `release_nextest_list`, `gui_feature_nextest_build`,
  `gui_feature_nextest_list`, `clippy`, `gui_feature_check`, `cargo_check`,
  `release_prebuild`, `mesh_worker_prebuild`. Of these, only the three
  `*_nextest` phases are nextest phases, whose JUnit report is split (below).
  `debug_nextest_build` (task 12901) is the debug pass's build, as a step of
  its own before `debug_nextest`, under `REIFY_VERIFY_TEST_BUILD_TIMEOUT`.
  Since task 12926 every pass is split the same way: each pass runs a build
  step (`*_nextest_build`, `scripts/build-test-programs.py`, under that
  pass's build wall), then a listing step (`*_nextest_list`, `cargo nextest
  list --binaries-metadata … --cargo-metadata …`, under
  `REIFY_VERIFY_TEST_LIST_TIMEOUT`), then its run (`*_nextest`), which reuses
  the build's binaries. The five phases that task added are
  `debug_nextest_list`, `release_nextest_build`, `release_nextest_list`,
  `gui_feature_nextest_build` and `gui_feature_nextest_list`. Each build and
  listing step has its own wall, rc and sccache/concurrency pair, and no
  `nextest` split. The naming step before each build
  (`scripts/name-test-programs.py`) is a tool step under `bookkeeping`, and
  so, since task 12928, are the two describe steps
  (`scripts/describe-test-programs.py begin` before the build, `open` after
  the listing) and, since task 12929, the test-unit cache's begin and open
  calls, each right after its describe step. A call's step takes no time when
  no session is set, and an open's includes any rebuild it had to run; the debug pass's `check-dep-info` stays under `postflight`.
- **Other phases:** `test_slot_acquire` and `test_slot_release` (the semaphore
  markers), `release_skip_marker`, `infra_pool`, `infra_selective`,
  `infra_static`, `psi_gate`, `compile_gate`, `gui_node_launch`,
  `gui_node_join`, `gui_node`, `postflight`, `bookkeeping`, `preflight`.

Records written before task 9035 may still carry `debug_cargo_test`,
`release_cargo_test`, `gui_feature_cargo_test`, `cargo_other` or `other`.

**Concurrency** fields:

- `other_verify_runs`: distinct outermost `verify.sh <action>` process trees
  other than this run.
- `cargo_in_other_verifies`: cargo processes inside those trees.
- `cargo_outside_verifies`: cargo processes outside any verify (agents and
  others).
- `rustc_total`: every rustc on the host, this run's included.
- `host`: `{loadavg_1, psi_cpu_some_avg10}`.

The scan reads `/proc`, so lanes still running an older verify.sh are
counted too.

**Nextest split.** A debug nextest step is a single build-plus-execute
command. It is split at the root `<testsuites timestamp time>` of the JUnit
report that `gen-nextest-config.sh` writes on every verify-driven nextest
pass. That report is `_CONFIRM_JUNIT_PATH`, read right after each step,
because the debug and release passes share the file. Fields:

- `exec_started_at`, `exec_secs`;
- `pre_exec_secs`: step begin → test execution start. This is **build plus
  nextest's test listing**, not compile time alone. Exception: from task
  12901's landing on main, a debug pass's build is its own
  `debug_nextest_build` step, so `debug_nextest`'s `pre_exec_secs` is then
  listing plus a freshness check. Across that cutover, compare the earlier
  `pre_exec_secs` with the later `debug_nextest_build.wall_secs +
  pre_exec_secs`, never with the raw later value
  (`docs/notes/debug-nextest-build-budget.md`). From task 12926's landing on
  main the release and gui-feature passes are split the same way, so every
  `*_nextest` step's `pre_exec_secs` is then nextest's start-up and its own
  listing of the build's binaries, with no cargo build in it;
- `post_exec_secs`: execution end → step end;
- `tests`, `failures`, `errors`.

If no fresh report exists, the split is `{available: false, reason:
no-junit | stale-junit | unparseable-junit}`.

### `test_units` block

Dark-factory may start a verify inside a session of its test-unit cache
(`docs/prds/v0_6/skip-unchanged-tests.md`, task 12930). Each step that verify
hands the session to then has this block: each Rust pass's run, the three
`*_nextest` phases, and since task 12931 each step that starts infra scripts,
the `infra_static`, `infra_selective` and `infra_pool` phases. Leaf δ of that PRD
adds the gui's. **A step without the key had no session**, so an absent key
never means zero.

An infra step's block counts the scripts the step starts: the one check, the
scripts its leaf's glob matches, or `run_all.sh`'s members. A script that two
leaves select is in both blocks. A host-exclusive script never goes through the
cache, so it is in none, and a member that run_all.sh left out is in none either.

| Field | Meaning |
|---|---|
| `class` | `rust`, `infra` or `gui`. |
| `replayed` | Tests that did not run because a recording of theirs still held. Those of every program the pass left out are among them. |
| `would_replay` | Tests whose recording held but that ran all the same. In the cache's log mode that is every one of them. |
| `ran` | The other tests: they had no recording, or it no longer held. |
| `programs_left_out` | Test programs the pass did not build. |
| `tests_left_out` | The part of `replayed` that belongs to those programs, so no runner reported it. |

`replayed`, `would_replay` and `ran` add up to all of the step's tests. The
step's `nextest.tests` is that sum less `tests_left_out`, as long as every
test was started through the cache: when its client cannot be started the
runner starts the test itself, and the session does not hear of it. Each test
counts once, by its first attempt.

The counts come from the session's own report, `report.json` in the session's
directory, which verify reads once, right after it closes the session, and
which its closing lines and the test-count attestation use too. When there is
none to count, the block is `{available: false, reason}`: the close failed or
took too long, its report is incomplete or unreadable or disagrees with what
verify built, or a signal ended the run before the session was closed.

### `run_all` block

`{summary, members}`. `tests/infra/run_all.sh` copies its C2 event records to
the step's `step-<i>.run-all.jsonl`, and `scripts/verify-ledger.py` folds
them, parsed by `scripts/verify_events_lib.py`. The record schema is
`tests/infra/README.md` "Verify event channel". A step that wrote no step file
has no `run_all` key.

The block describes one run: the step file's first `run_start` and the
records sharing its `pid`, through that run's `run_finish`. A step file with
no `run_start` folds every record. One file can hold several runs, because a
step member that runs nested `run_all.sh` fixtures passes the step file on
to them.

`summary` is `{run_id, branch, discovered, phases}`, from the run's
`run_start` and `phase_finish` records, or `null` when there is no
`run_start`. `run_id` is run_all.sh's own `<epoch>-<pid>`, and `branch` is
`pool`, `serial`, `subset` or `host-infra`. `phases` is
`{<phase>: {began_at, ended_at}}`: `pool`, `serial` and `retry` on the pool
branch, and `serial` on every serial branch.

`members` lists one row per `member_finish`, in record order:
`{name, attempt, verdict, rc, queued_at, started_at, ended_at}`, times in
epoch seconds, `null` when unknown.

- `queued_at` is set only on a pool member's attempt 1, at the moment before
  its slot wait.
- A retried member's row times its retry (attempt 2).
- A member the subset branch skipped has attempt 0, verdict `SKIP` and every
  time `null`.

The serial-phase wall is `phases.serial.ended_at − phases.serial.began_at`.

### `lane_seed` block and the `reify.lane-seed/1` stamp

**The stamp.** `scripts/seed-warm-lane.sh` writes
`<realpath(lane_dir)>.seed-stamp.json` atomically, as a **sibling** of the
lane next to `<lane>.lock`. It is written only at the end of a successful
seed, and a reseed replaces it with a new `seed_id`. A seed refused before its
clone leaves any older stamp untouched. Just before the clone, the seed drops
`base_gen` from the older stamp (`verify-ledger.py seed-stamp-revoke`) and
keeps every other field, so a seed that fails after that leaves the older
timing with no `base_gen`. Fields:

- `schema`: `"reify.lane-seed/1"`;
- `seed_id`: 16 hex characters;
- `lane_dir`: the realpath;
- `mode`: `fresh-checkout` or `reset-in-place`;
- `started_at`: taken at the seed script's startup;
- `exited_at` (S): just before the stamp write;
- `base_gen`: the realpath of the concrete base dir the seed cloned from. It
  is absent when the seed was handed a symlink, and on stamps written before
  task 9611. `scripts/warm-lane-gc.sh`'s skip gate resets any lane whose stamp
  lacks it.

Being a sibling, the stamp survives dark-factory's rmtree of `<lane>/target`,
stays outside `git status`, and is invisible to lane enumerators that glob
directories.

**The agent start log.** `scripts/agent-bin/cargo` appends
`{started_at, subcommand}` to `<lane>/target/.reify-cargo-starts.jsonl` for
heavy subcommands (`build test nextest check clippy bench doc build-std`)
when the cwd is inside a stamped lane. It appends after PSI admission and
before the `exec`. The log lives in `target/`, so a reseed discards it. The
shim is not on agents' PATH while agent CPU governance is off, so the log stays
empty today (see Consumer rules → Seed → first build).

**The block.** Finalize reads the lane but never writes, renames or deletes
anything in it.

- `seed`: the stamp verbatim.
- `cargo_starts`: every known cargo start after S, sorted. These are agent
  starts `{source: "agent", started_at, subcommand}` and this run's
  cargo-bearing step begins `{source: "verify", started_at, index, phase}`.
  Malformed agent lines become `instrument_errors`.
- `fingerprint`:
  `{units_total, units_written_since_seed, first_write_at, last_write_at}`.
  A unit is a `target/{debug,release}/.fingerprint/<unit>/` directory, and its
  write time is its newest **file** mtime: cargo rewrites fingerprint files in
  place, so the directory mtime does not move. Cloned units keep the base's
  older mtimes.
- `unattributed_writes`: `{units, first_write_at, last_write_at}` for units
  written after S but before the first known cargo start. Somebody built, and
  nothing observed who.
- `first_build`: `null` when no cargo start is known. Otherwise it has one of
  two shapes:
  - **Agent first** (`basis: "fingerprint-mtime"`). Fields: `source`,
    `started_at`, `window_end_at`, `ended_by`, `units_written`,
    `last_unit_write_at`, `seed_to_first_build_secs`, `basis`.
    `window_end_at` is the next known cargo start, or `null` with `ended_by:
    "no-later-cargo-start"`. `units_written` counts units whose newest mtime
    falls in `[started_at, window_end_at)`. `seed_to_first_build_secs =
    last_unit_write_at − S`.
  - **Verify first** (`basis: "verify-step-end"`). Fields: `source`,
    `started_at`, `index`, `phase`, `exited_at`, `rc`,
    `seed_to_first_build_secs`, `basis`. `seed_to_first_build_secs =
    exited_at − S`.

## Consumer rules

### sccache: ruling D10 (Leo, 2026-09-14, esc-7424-3)

- sccache numbers are **windows over a host-global counter**, never
  per-verify attribution. One daemon serves every lane, and its counters are
  cumulative since daemon start.
- **Bucket by concurrency.** A sample is one cargo step's before/after pair.
  Its bucket is the larger `other_verify_runs` of its two snapshots.
- **Report the zero-concurrency bucket first**, before drawing any conclusion
  from a hit rate.
- **A bucket with fewer than N samples is inconclusive.**
- Use the shipped report rather than hand-rolling a rate:

  `python3 scripts/verify-ledger.py sccache-report --ledger-dir data/verify-logs --min-samples 10`

  It also counts the samples it discards (`sccache-unavailable`,
  `no-concurrency`, `unparseable-stats`, `counter-reset`).
- A per-verify `SCCACHE_DIR` or a second daemon stays **rejected**: it would
  fragment the shared cache.

*2026-12-31:* since #13263 verify removes `RUSTC_WRAPPER`, so in new records
the `sccache` snapshots read `rustc-wrapper-not-sccache` and `sccache-report`
covers only older records; a CANON invocation's cache facts are in its
`build_cache` record (`tests/infra/README.md`).

#### Phase walls: `phase-report`

`phase-report` applies the same rule to whole runs. Its default population is
**passing merge test legs**: a merge gate's lint and test legs are separate
records (`action` `lint` or `test`, both `profile both`, `scope all`), and the
test leg carries the wall. `--role`, `--action` and `--verdict` pick another
population.

- **The bucket is taken at RECORD level**: the max of the D10 bucket over
  every snapshot pair on the record's cargo steps. A record with no pair is
  discarded as `no-concurrency`.
- **Strata are listed zero bucket first**, and each one is marked
  `conclusive` only at `--min-samples` records (default 10).
- **`--stratify agent-cargo`** buckets by `cargo_outside_verifies` instead
  (agent and other cargo outside any verify), the same max-over-pairs rule.
- **Groups** are ISO weeks of `started_at` (UTC). With `--window
  LABEL=START/END`, they are the named half-open windows instead, in CLI
  order. A record belongs to the window holding its `started_at`, because a
  verify scope's `cpu.weight` is read when the scope spawns. Records in no
  window are discarded as `outside-windows`.
- **Per (group, stratum)** it reports the run wall (median, nearest-rank p90),
  each phase's per-record total (the steps of one phase summed within the
  record, never-run steps ignored), and the `debug_nextest` pre-exec / exec
  medians.
- **`--compare A B`** adds the B-minus-A difference of medians per stratum,
  for the wall and each phase, with a seeded percentile bootstrap 95% interval
  (`--bootstrap-reps`, default 2000; `--seed`, default 0). A stratum or phase
  below `--min-samples` in either arm reports `null`.
- **Across task 12901's landing on main**, the debug pass's build left the
  `debug_nextest` step for a `debug_nextest_build` step of its own. A window
  or `--compare` pair that spans the landing then shows a drop in the
  `debug_nextest` phase total and in its pre-exec median, and a new
  `debug_nextest_build` phase, both from that change alone. Compare the
  earlier `debug_nextest` total with the later `debug_nextest` plus
  `debug_nextest_build` totals, and do not read the `debug_nextest` pre-exec
  median across the landing: `phase-report` adds no build wall to it
  (`pre_exec_secs` above; `docs/notes/debug-nextest-build-budget.md`).
- **Across task 12926's landing on main** (2026-12-26), every Rust test pass
  became naming, build, listing and run, as steps of their own. A pass's time
  is then the sum of its build, list and run phases: `debug_nextest_build` +
  `debug_nextest_list` + `debug_nextest`, `release_nextest_build` +
  `release_nextest_list` + `release_nextest`, and
  `gui_feature_nextest_build` + `gui_feature_nextest_list` +
  `gui_feature_nextest`. Compare an earlier pass phase with that later sum.
  `release_nextest` and `gui_feature_nextest` `pre_exec_secs` no longer
  include their builds (until then each was build plus listing), so do not
  read their pre-exec medians across the landing either. The debug pass's
  `check-dep-info` (a `postflight` step) now runs right after the debug build
  and before the listing, where it used to follow the debug run, and the task
  role now runs it too, so a window spanning the landing sees it move within
  the record and appear in task records. The naming steps run
  under `bookkeeping`, which grows by their few seconds per pass. Measured
  equivalence of the old and split commands:
  `docs/notes/nextest-split-pass-comparison.md`.
- **Discards** are counted under `discarded`: `malformed-record` (a line that
  is not a JSON object), `untimed` (a population record whose `started_at` or
  `wall_secs` is not a number), `outside-windows` and `no-concurrency`.
  Records outside the population are not counted.

### Seed → first build

- **Take the FIRST record per `seed_id`.** Every later verify in that lane
  repeats the same `seed` object, because the block is non-destructive.
- **The agent's first cargo is not observable, by ruling.** Leo's 2026-10-13
  ruling on esc-7424-14: reify's agent CPU governance stays **OFF**, so
  `cpu_governance.exec_path` and `shim_dir` will not be set, and
  `scripts/agent-bin/cargo` is not on agents' PATH. Its start log stays inert,
  though exec-transparent, until activation. Activation is owned by #5908,
  which is blocked on dark_factory:3394.
- **So an agent's first build appears ONLY as a bounded-but-unattributed
  window**: `unattributed_writes`, spanning `[seed.exited_at, first known
  cargo start)`. `first_build` is verify-observed (`basis:
  "verify-step-end"`), and `unattributed_writes.last_write_at −
  seed.exited_at` is the closest proxy for the agent's tax.
- **An unattributed window is NEVER zero agent cost.** A `basis:
  "verify-step-end"` `first_build` in a lane whose
  `unattributed_writes.units > 0` is not the lane's first build. Report such
  seeds separately, bounded by the unattributed span, instead of folding them
  into the verify-first figure.
- **`units_written: 0`** means the first observed cargo wrote no fingerprint.
  Read `fingerprint.units_written_since_seed` and `last_write_at` for the
  lane-wide picture.
- **`fingerprint.units_total` steps down** at the first base generation
  refreshed with `--prune-dead-unit-records` (introduced by #9614): dead
  compile units' `.fingerprint` records are no longer copied into seeds. They
  were about half the base's entries at gen.602 (2026-10-30). Compare
  `units_total` across that boundary as a step, not a trend.
- **For D6:** the ledger records wall seconds, not CPU. The study's
  core-equivalent multiplies by the build's job count (`-j 8`), which is an
  upper bound.
- **D6's "≥ 1 time-averaged core" figure carries the unattributed-window
  limitation above.** Every E2/D6 write-up must say so.

## Known blind spots

- **Node lane:** it runs in the background between `gui_node_launch` and
  `gui_node_join`, so `join.ended_at − launch.began_at` is an upper bound on
  the vitest block, not its wall.
- **A retried member's first attempt** has only its `member_start` event
  record. Its `members` row times the retry.
- **An interrupted `run_all.sh`** (TERM, or the worktree-gone exit) writes no
  `phase_finish` for the phase in flight and no `member_finish` for a member
  whose verdict was not yet recorded (on the pool branch, every member until
  Phase 3), so neither appears in the block.
- **A run killed with SIGKILL** (or any kill that skips the traps) leaves no
  record.
- **A verify run inside a sandboxed agent** leaves no record (see Activation).
  Once sandboxed agents make docs commits on main, the ledger's
  `scope: "staged"` docs-commit records come only from unsandboxed committers
  (human, steward), so their count is not a docs-commit count.
- **A sandboxed agent's by-hand lane verify** reads its own lane's seed stamp,
  so in a seeded warm lane its lost record would have carried a non-null
  `lane_seed`. When its scope builds Rust, the record would also have carried
  cargo-bearing steps, with `sccache` and `concurrency` snapshots. The E2 / D6
  recipe takes the first record per `seed_id`, and `sccache-report` reads every
  record's steps. Neither filters on role. When the lost record would have been
  the first for its seed, E2 and D6 see that agent's build only inside a later
  record's `unattributed_writes` window, when one exists. An unattributed window
  is never zero agent cost (see Consumer rules → Seed → first build).
  `sccache-report` never sees the lost samples.
- **The `infra_selective` step's `run_all` block** can describe a fixture
  run. That leaf removes only `REIFY_VERIFY_EVENT_LOG` from the
  `tests/infra/test_*.sh` members it spawns. A member that runs `run_all.sh`
  fixtures without scrubbing the step's `REIFY_RUN_ALL_TIMING_OUT`
  (`test_run_all.sh` and its satellites do not scrub it) copies their
  records to the step file, and the block folds the first of them.
- **Fingerprint scan scope:** only `target/debug` and `target/release`;
  cross-target triples are not scanned.
- **Concurrency counts are point samples** at the two edges of a step, not
  integrals over it.

## Growth

These sizes are estimates.

- **Merge-gate record: about 50–60 KB.** The merge plan has 22 entries, 7 of
  them cargo-bearing, giving 14 sccache objects of about 1.2 KB each. The
  `run_all` block holds one row per member, about 200 of them at about
  170 B each.
- **Task-scope record: about 5–20 KB.**
- **At the study's volumes** (24–51 acquires/day, a few verifies each, plus
  merge gates), that is a few MB/day, or roughly 100–150 MB per 30 days.
- **Rotation:** nothing rotates automatically. Rotate by renaming the file:
  each append opens it by path under the lock.

## Query recipes

Run these from the main checkout. `L` is the ledger file.

```bash
L=data/verify-logs/verify-runs.jsonl
```

**E1: median wall per phase, passing merge gates:**

```bash
python3 -c 'import json,sys,statistics as st,collections as c; W=c.defaultdict(list); [W[s["phase"]].append(s["wall_secs"]) for r in map(json.loads, open(sys.argv[1])) if r["role"]=="merge" and r["verdict"]=="pass" for s in r["steps"] if s["wall_secs"] is not None]; [print(p, len(v), round(st.median(v), 1)) for p, v in sorted(W.items())]' "$L"
```

**E1: debug nextest build+listing vs execution, passing merge gates:**

```bash
python3 -c 'import json,sys,statistics as st; N=[s["nextest"] for r in map(json.loads, open(sys.argv[1])) if r["role"]=="merge" and r["verdict"]=="pass" for s in r["steps"] if s["phase"]=="debug_nextest" and "exec_secs" in s.get("nextest", {})]; print(len(N), N and st.median(n["pre_exec_secs"] for n in N), N and st.median(n["exec_secs"] for n in N))' "$L"
```

**E1: infra pool serial-phase wall and the three slowest members per gate:**

```bash
python3 -c 'import json,sys; [print(r["run_id"], round(q["ended_at"]-q["began_at"], 1), sorted((round(m["ended_at"]-m["started_at"], 1), m["name"]) for m in a.get("members") or [] if m.get("started_at") and m.get("ended_at"))[-3:]) for r in map(json.loads, open(sys.argv[1])) if r["role"]=="merge" for s in r["steps"] for a in [s.get("run_all") or {}] for q in [((a.get("summary") or {}).get("phases") or {}).get("serial") or {}] if q.get("began_at") and q.get("ended_at")]' "$L"
```

**E1 / E12: sccache hit rate by concurrency bucket (ruling D10):**

```bash
python3 scripts/verify-ledger.py sccache-report --ledger-dir "$(dirname "$L")" --min-samples 10
```

**8827: weekly run and phase walls of passing merge test legs, per D10
stratum** (add `--stratify agent-cargo`, or `--action lint` for the lint leg):

```bash
python3 scripts/verify-ledger.py phase-report --ledger-dir "$(dirname "$L")"
```

**8827: windowed A/B readout** (the pre-registered windows and decision rule
are in `plans/local-merge-weight-experiment-2026-12.md`):

```bash
python3 scripts/verify-ledger.py phase-report --ledger-dir "$(dirname "$L")" \
  --window A1=<start>/<end> --window B=<start>/<end> --compare A1 B --seed 0
```

**E2 / D6: seed → first build, first record per seed:**

```bash
python3 -c 'import json,sys; F={}; [F.setdefault(r["lane_seed"]["seed"]["seed_id"], r["lane_seed"]) for r in map(json.loads, open(sys.argv[1])) if r.get("lane_seed")]; [print(k, b.get("source"), b.get("basis"), b.get("seed_to_first_build_secs"), v["unattributed_writes"]["last_write_at"] and round(v["unattributed_writes"]["last_write_at"]-v["seed"]["exited_at"], 1), v["fingerprint"]["units_written_since_seed"]) for k, v in F.items() for b in [v["first_build"] or {}]]' "$L"
```

**E11 / E12: debug nextest `pre_exec_secs` before vs after a cutover epoch**
(E12: group by `steps[].sccache.before.reason == "rustc-wrapper-not-sccache"`
instead). For a window that reaches past task 12901's landing, add each later
record's `debug_nextest_build` `wall_secs` first; the recipe below does not:

```bash
python3 -c 'import json,sys,statistics as st; T=float(sys.argv[2]); R=[(r["started_at"], s["nextest"]["pre_exec_secs"]) for r in map(json.loads, open(sys.argv[1])) if r["role"]=="merge" and r["verdict"]=="pass" for s in r["steps"] if s["phase"]=="debug_nextest" and "pre_exec_secs" in s.get("nextest", {})]; [print(k, len(v), v and st.median(v)) for k, v in (("before", [x for t, x in R if t < T]), ("after", [x for t, x in R if t >= T]))]' "$L" <cutover-epoch>
```

**E13: release-skip firing rate, merge gates:**

```bash
python3 -c 'import json,sys,collections as c; print(c.Counter(r["release_pass"]["decision"] for r in map(json.loads, open(sys.argv[1])) if r["role"]=="merge"))' "$L"
```
