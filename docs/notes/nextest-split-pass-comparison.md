# Old and split Rust test pass commands, compared (task 12926)

Task 12926 (skip-unchanged-tests α1, `docs/prds/v0_6/skip-unchanged-tests.md`)
splits every Rust test pass into naming, build, listing and run. This note
records the comparison that task's signal asks for: on one host and one built
lane tree, the old and split commands were run alternately, and their listed
test ids, their programs' contents and their times were compared. It also
records nextest's own `cargo metadata` call and the answer to the PRD's open
question 4. It reports measurements, not a saving.

## Where and how it was measured

- **Host**: the reify workstation, 32 cores, 125 GiB, shared with the other
  lanes. The 1-minute load average at the end of each timed run was between
  77 and 250 (each run's value is in its record), so the times below are under
  heavy, varying contention. Alternating the two modes is the guard against
  drift in that load.
- **Tree**: the warm lane `_lane-11`, at the tip of `task/12926` whose subject
  is "build-test-programs: write the cargo metadata nextest computes for
  itself, platform-filtered (task 12926 step-13, part 2)", on main
  `2b19a9aaaee` ("Merge task/12406 into main"). The lane is canon-stamped:
  cargo built at `/opt/reify-canon/ws`, and the paths below are written
  relative to the worktree. `cargo-nextest 0.9.136`, `rustc 1.96.0`.
  The orchestrator rebased the branch onto that main while the measurement
  was running. The debug selection's five pairs had already run at the
  previous tip, the same task commits on main `7276c04fa75e`, and are
  reported from there as "debug (previous tip)". The release, gui and task
  selections ran entirely at the new tip: the release pairs that straddled
  the rebase were discarded, and the two that followed it (the first rebuilt
  the crates main had changed) became that selection's warm-ups.
- **Environment**: the session's, plus what the gate's plan sets for its cargo
  steps (`RUSTC_WRAPPER=sccache`, `CARGO_INCREMENTAL=0`,
  `LD_LIBRARY_PATH=/opt/reify-deps/lib`, scrubbed to empty for the naming
  step). No `nice` or `ionice` wrapper, in either mode. Every command took the
  same `--config-file`: a `scripts/gen-nextest-config.sh` config generated
  once, with a JUnit table.
- **Commands** (`<sel>` is the selection, `<filter>` its package terms):
  - OLD: `cargo nextest run --no-run <sel> --config-file <cfg>`, then
    `cargo nextest list <sel> --message-format json --config-file <cfg>`.
  - SPLIT, the plan's three commands over `target/reify-verify/<pass>/`:
    `python3 -I -B scripts/name-test-programs.py --programs P --left-out L -- <sel>`;
    `python3 -I -B scripts/build-test-programs.py --programs P --binaries-metadata B --cargo-metadata C -- <sel> --config-file <cfg>`;
    `cargo nextest list --binaries-metadata B --cargo-metadata C [-E '<filter>'] --message-format json --config-file <cfg>`.
- **Selections**, as the merge and task roles plan them (both include the
  heavy partition at scope all, so no heavy expression joins the filter):
  - debug: `--workspace`, no filter;
  - release: `-p reify-compute-contract -p reify-constraints -p reify-eval -p reify-eval-fea-tests -p reify-gui -p reify-ir -p reify-kernel-fidget -p reify-kernel-occt -p reify-solver-elastic --release`,
    filter `package(reify-compute-contract) | … | package(reify-solver-elastic)`;
  - gui: `-p reify-gui --features gui`, filter `package(reify-gui)`, with
    `scripts/ensure-gui-sidecar-placeholder.sh` run untimed before each run;
  - task: `-p reify-eval`, filter `package(reify-eval)`.
- **Timing**: one driver timed every phase with one monotonic clock around
  each subprocess. A run's total is OLD build + listing, or SPLIT naming +
  build + listing. Hashing and comparison ran after the timed window.
- **Order**, per selection: a SPLIT then an OLD warm-up run, discarded from the
  times, then OLD and SPLIT alternately, five times each.
- **What was compared**, every run against the selection's first:
  - the listed tests: per binary id, every testcase name, and the names whose
    `filter-match` status is `matches`;
  - every program: its `binary-path` and the sha256 of that file. OLD's come
    from its listing's `rust-suites`, SPLIT's from its binaries metadata.

The script was kept outside the repository; each run's output went to its
own log.

## Results

### Ids and contents

| Selection | Programs | Tests listed (matching) | Runs compared | Id or content differences |
|---|---|---|---|---|
| debug (previous tip) | 826 | 36529 (36323) | 12 | 0 |
| release | 386 | 13332 (13287) | 14 | 0 |
| gui | 7 | 1488 (1487) | 12 | 0 |
| task | 237 | 7024 (6991) | 12 | 0 |

Every program had the same path and the same sha256 in every run of its
selection. For debug, gui and task, the OLD warm-up that followed the SPLIT
warm-up compiled nothing. For release, the first run after the rebase was an
OLD one, which rebuilt the crates main had changed, and the SPLIT run after
it compiled nothing. So the split's build planned and produced the same units
as the old command, and neither mode rebuilt anything the other had built.

### Times (seconds)

| Selection | OLD min | OLD median | OLD max | SPLIT median | SPLIT median within OLD's range |
|---|---|---|---|---|---|
| debug (previous tip) | 67.4 | 80.6 | 157.8 | 49.4 | no (below) |
| release | 41.4 | 92.1 | 261.3 | 56.0 | yes |
| gui | 3.8 | 5.9 | 8.9 | 5.8 | yes |
| task | 23.7 | 46.9 | 57.9 | 29.9 | yes |

Per phase, medians, with the SPLIT listing's own spread:

| Selection | OLD build | OLD listing | SPLIT naming | SPLIT build | SPLIT listing (min / median / max) |
|---|---|---|---|---|---|
| debug (previous tip) | 47.1 | 33.9 | 0.7 | 24.5 | 17.2 / 23.9 / 33.6 |
| release | 50.7 | 45.4 | 1.6 | 30.5 | 10.9 / 21.1 / 38.2 |
| gui | 2.8 | 3.1 | 0.4 | 3.7 | 0.6 / 1.3 / 1.7 |
| task | 24.6 | 23.8 | 0.8 | 15.8 | 5.6 / 13.5 / 22.4 |

Every run's total:

- debug (previous tip): OLD 67.4, 77.4, 80.6, 116.5, 157.8; SPLIT 27.7, 34.8, 49.4, 53.2, 62.1.
- release: OLD 41.4, 73.3, 92.1, 124.4, 261.3; SPLIT 22.9, 52.2, 56.0, 60.0, 90.9.
- gui: OLD 3.8, 4.6, 5.9, 6.3, 8.9; SPLIT 4.0, 4.5, 5.8, 8.3, 10.4.
- task: OLD 23.7, 45.0, 46.9, 51.2, 57.9; SPLIT 12.8, 21.7, 29.9, 40.9, 44.6.

The SPLIT listing step stayed far inside its 10-minute wall
(`REIFY_VERIFY_TEST_LIST_TIMEOUT`): its longest timed run took 38.2 s (release).

For release, gui and task, SPLIT's median lay within OLD's range. For debug
it lay below OLD's minimum, 49.4 s against 67.4 s. That is recorded here as
measured, not as a saving, and was escalated as a design concern, as the plan
required, rather than tuned. In this comparison OLD runs cargo twice: its
listing, `cargo nextest list <sel>`, checks every unit's freshness again
before it lists. SPLIT's listing runs no cargo. Hypothesis: that second
freshness pass over the debug selection's 826 programs, the largest unit set
of the four, accounts for most of the gap. OLD's build phase was also slower
than SPLIT's for the same, already fresh, units (medians 47.1 and 24.5 s),
and nothing measured here explains that part.

### Full runs

One full `--no-fail-fast` run of each mode, at `--test-threads 16` in both,
compared by JUnit testcase id (`<testsuite name> <testcase name>`):

- gui: OLD and SPLIT each reported 1,487 testcases, the same set, none
  failed. That equals the listing's 1,487 matching tests: the one ignored
  test is not run.
- task, debug and release: not run in this measurement. The host-wide test
  semaphore that bounds concurrent test runs was held throughout by the
  offline deep-test lane, and a full debug pass (36,529 tests) takes about 40
  minutes per mode on this host. These passes' ids are shown equal by their
  listings above, run by run, and the run applies the same filter to the
  same binaries metadata as the listing.
  `tests/infra/test_test_programs_build.py` runs the split's listing and run
  in the gate against the old listing.

## nextest's own `cargo metadata` call

`strace -f -e trace=execve` of one `cargo nextest list -p reify-build-utils
--message-format json --config-file <cfg>` on this tree, 2026-12-26, recorded
nextest's call as:

    cargo --color=auto metadata --format-version=1 --all-features --filter-platform x86_64-unknown-linux-gnu

The same strace on a scratch workspace with `--offline` given added
`--offline`: nextest forwards the cargo options it was given, and filters the
package graph to the build's target triple. The plan's
`cargo metadata --format-version 1 --all-features --offline --locked` lacked
the filter, so a dependency that only another platform takes stayed in the
resolve that the listing and run read. `scripts/build-test-programs.py` now
appends `--filter-platform <T>`, where T is the one triple its binaries
metadata records (`rust-build-meta.target-platforms`). It keeps `--offline`
and `--locked`, which only refuse and never change what is written.
`tests/infra/test_test_programs_build.py` (TestCargoMetadata) holds this.

## Open question 4: binaries that tests of another package start

The search, re-run on this tree (`git grep` over `crates/` and `gui/`):

- `CARGO_BIN_EXE_`, at compile time or at run time through
  `reify_test_support::test_package::bin_exe` and `bin_run::run_bin`: every
  name is a bin of the calling test's own package: `reify` (reify-cli),
  `reify-audit` and its four `*-baseline-gen` bins (reify-audit),
  `divergence-baseline-gen`, `spec-conformance-fixture-gen` and
  `spec-conformance-manifest-gen` (reify-spec-conformance),
  `rung-ratchet-baseline-gen` (reify-test-support), and `reify-gui`
  (`gui/src-tauri`). cargo builds those with the package's integration tests,
  and nextest re-exports them from the binaries metadata.
- `cargo_bin`: no hit.
- `REIFY_MESH_WORKER`: reify-meshing's tests (`tests/life_pipe.rs`,
  `tests/worker_client.rs`, through `tests/common`) start `reify-mesh-worker`,
  a bin of package reify-mesh-worker. `build._mesh_worker_prebuild` builds it
  before the test slot with `--features fault-injection`, as its own step.
- `target/(debug|release)/` in crate sources: string fixtures (reify-audit
  `p5_pre_done.rs`, reify-build-utils, reify-kernel-occt
  `runtime_version_tests.rs`, reify-test-support `rust_fixture_scan.rs`, the
  gui's path tests), a stub that reify-spec-conformance's `parity_gate.rs`
  writes into a tempdir, and one error message (reify-meshing). None starts a
  real binary.
- One more, found in this search:
  `reify-spec-conformance/tests/parity_gate.rs::the_real_fast_tier_has_no_unbaselined_parity_divergence`
  resolves the real tree's `reify` through `scripts/reify-bin-freshness.sh`
  (`TrustedReifyCheck::from_env`). It runs `target/release/reify` or
  `target/debug/reify` only when `target/.reify-bin-sha` vouches that the
  binary was built at HEAD, and otherwise records the case as UNPROVABLE
  without failing. In a verify, the `cargo build --release -p reify-cli`
  pre-build and its `.reify-bin-sha` stamp, both before the test slot,
  provide it.

So two binaries of another package are started: `reify-mesh-worker`, which
its own step builds, and `reify`, which a pre-build step outside the pass
provides and which the parity test uses only when it is vouched fresh.
Neither is a test program of any pass, and α1 leaves both where they are. A
later leaf that records a test's inputs (β1/β2) must count
`target/{release,debug}/reify` and `target/.reify-bin-sha` among that parity
test's inputs, since no unit of its own package covers them.
