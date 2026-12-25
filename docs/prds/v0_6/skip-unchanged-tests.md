# PRD: skip unchanged tests, and the builds they need

**Status:** author-complete, 2026-12-25; not decomposed. Milestone #7700. **Type:** reify's side of a cross-project design.
**Contract:** dark-factory `plans/verify-result-cache-prd-a8-recorded-runs.md` ("A8"). It owns the seam, the
tracer, the records, the decision and the rollout loop, and holds Leo's rulings. None of that is restated here.
**Code anchors** are by symbol, read at reify main `e347203c122` (2026-12-25).

## Goal

A merge or task verify does not run a test whose program and inputs are the same as when it last passed, and
does not build a test program none of whose tests need to run. Covers Rust tests, infra scripts and the GUI
tests, in both roles.

What an operator sees: the verify output ends with one line per class, giving units replayed, units run and
programs not built; the same counts are in the verify ledger and on dark-factory's verify event.

## Background

- Reify almost never verifies the same tree twice: dark-factory's whole-tree cache would have replayed 3 of
  253 merge verifies between 2026-12-15 and 12-24.
- A step-level cache saves little, because each expensive step has one list of inputs and nearly every merge
  changes something on it.
- nextest already runs every test in its own process, through the target runner `.cargo/run-with-occt.sh`,
  and `run_all.sh` runs every script in its own process. That is what makes A8's recordings possible.
- Measurements and their limits: A8's evidence folder.

## Approach

**One prefix.** Every place reify starts a test process puts `$DF_VERIFY_UNITS run ... --` in front of it when
the variable is set. Unset, nothing changes, so an agent or developer running cargo by hand is unaffected.

| Class | Where the prefix goes |
|---|---|
| `rust` | `.cargo/run-with-occt.sh`, before its final `exec` |
| `infra` | `tests/infra/run_all.sh`, in the command `_ra_run_member` runs under its budget; the task tier's selected leaves (`plan.py::InfraLeafLoop`); and the static checks (`build.py::TEST_INFRA_CHECKS`, `LINT_INFRA_CHECKS`) |
| `gui` | `scripts/gui-vitest-run.sh`, and the typecheck commands of `build.py::NodeLane` |

**Build, list, run.** Today one `cargo nextest run` builds, lists and runs (`render.py::_nextest_run`). The
Rust steps split it, so that A8's calls fit between: `begin`; a build of the chosen programs; a listing; `open`; then
the run, against the binaries already built (`--binaries-metadata` and `--cargo-metadata`). With those flags
nextest refuses every selector (`-p`, `--workspace`, `--test`, `--lib`, `--release`, `--features`) and accepts
only a filter (checked on 0.9.136). So the build step alone chooses profile, features and targets; the listing
and the run take the filter, into which the task leg's packages go as `package()` terms beside the heavy and
retry filters (`render.py::_filter_fragments`). A retry after a verify that left programs out builds only the
programs its tests are in.

**The programs of a verify.** A new module, `scripts/reify_verify/programs.py`, names each test program with
its selection and its build inputs:

- every repository file named by the dep-info of the program's own unit and of every workspace unit it is
  built from. Package directories are not enough: 56 test programs embed files from outside them;
- the environment variables that dep-info lists, and the files and variables build scripts declare;
- manifests, `Cargo.lock`, `.cargo/`, the toolchain file, `crates/reify-build-utils/native-deps.toml`;
- as facts: profile, rustc version, flags, resolved features, the C++ compiler and linker versions, the
  native-deps lock and the static libraries `.cargo/config.toml` names, and the checkout's absolute path.

A program whose dep-info is missing or cannot be decoded (`scripts/cargo_depinfo.py`) is built.

**Building fewer programs.** The Rust steps select targets instead of the whole workspace: `--workspace
--test <name>...`, with `--lib` when a library test program is needed and `--bins` when a binary's is. Checked
on 2026-12-25 with cargo's own planner at `84868dd1a16`:

- With `--workspace` kept and targets narrowed, every program planned was identical to the full build's: 51 of
  51 (three integration programs and the 48 library programs). The 11 binary programs were not checked.
- With `-p` narrowing, which task verifies use today, workspace members lose features that other members turn
  on: 1 of 2 programs was identical in one sample and 0 of 1 in another. So a task verify's programs often
  differ from the merge verify's, and passes cannot be shared.

`--lib` and `--bins` are all or nothing, and two programs of one name in different packages are built
together. That costs time, never correctness. The gui-feature pass selects one package with its own features
(`testregion.py::_gui_feature_pass`) and is never narrowed below that.

**Task verifies.** Their crate selection still decides which tests belong to the verify. Moving their build
from `-p` to targets under `--workspace` makes programs match the merge verify's, but may compile more. Leaf
α2 measures that first and switches only if task verifies do not get slower; otherwise task and merge passes
are shared only for programs that happen to match.

**The harness check that reads the build.** `scripts/harness_layout.py check-dep-info` expects the debug pass
to have built every test target, and `policy.py::refuse_partial_dep_info_check` enforces that. A narrowed
build runs the check over the programs built, with the ones left out named to it.

## Decisions

1. Reify makes no skip decision and keeps no record of its own.
2. The content skip in `run_all.sh` keeps working until the `infra` class is on. In log mode the prefix only
   observes, so there is still one mechanism that skips. When `DF_VERIFY_UNITS_ON` names `infra`, it stands down;
   leaf ζ then removes it. If infra never pays for itself (A8.5), the content skip stays and ζ is cancelled.
3. Test counts attested to dark-factory count a replayed test as selected and reported, and add the tests of
   programs left out. The attestation's format does not change (its reader refuses unknown fields); the session
   report is what says how many replayed.
4. A failed-only retry runs its tests for real.
5. Scripts classed `host-exclusive` never carry the prefix.
6. `verify-units.toml`, reify's policy file, holds the variables to fix and the paths to ignore. A row needs a
   reason and goes through review like any change. The first list: fix `DF_VERIFY_ROLE`, the run and attempt ids
   nextest and the ledger set, and `REIFY_RUN_ALL_*` channel paths; ignore no path beyond A8's three kinds.

## Pre-conditions

- A8 leaves C1 and C2 before β2. α1, α2 and β1 need nothing from dark-factory.
- Substrate, checked present: the target runner, and nextest's use of it for each test and for listing;
  nextest's reuse-build flags; `strace` 6.8 on the workstation and verify-trial, with `ptrace_scope` 1, which
  allows tracing a child; no test in `crates/` uses ptrace. No new `.ri` syntax.

## Cross-PRD relationship

| Other | Direction | Seam | Owner | Status |
|---|---|---|---|---|
| dark-factory A8 | consumes | the four calls | A8 | this pair |
| `docs/prds/merge-gate-riders.md` §4 (content skip) | retires | the skip engine and its manifests | this PRD, ζ | once `infra` is on |
| `docs/prds/verify-retry-failed-only.md` | parallel | retried tests are never replayed | this PRD, β2 | — |
| `docs/prds/warm-lane-pool-cow-seeding.md` | constrained by | a verify that may advance the warm base builds everything (A8 R9) | A8, C1 | — |
| #7424's ledger | extends | replay counts per step | this PRD, β3 | — |
| #11435, #12900, #12901 | none | infra order, the semaphore test, workstation timeouts; useful without a cache | themselves | filed |

## Boundary tests

A8.8 holds the cross-project table. Reify adds, as `tests/infra` members in Python:

| Scenario | Expected |
|---|---|
| variable unset | plan, commands and environment are byte-identical to today's |
| the executable is absent, or exits non-zero, at each call | every test builds and runs; the verdict is theirs; one line says why |
| nothing left out | the tests listed by the split build equal today's, by id, in every pass |
| one program left out | the ids listed plus the ids of that program equal the full list |
| a source file embedded from another package | is among the program's build inputs |
| nextest's listing call | passes through unobserved |
| a replayed test | appears in nextest's report and in the attested counts |

## Decomposition

Files are the main ones; an architect may add others.

| # | Task | Files | Signal | After |
|---|---|---|---|---|
| α1 | Split build, list and run in the Rust steps, selecting by target under `--workspace`; `check-dep-info` accepts programs left out | `scripts/reify_verify/render.py`, `scripts/reify_verify/nextest.py`, `scripts/reify_verify/testregion.py`, `scripts/reify_verify/policy.py`, `scripts/harness_layout.py` | leaf: a merge verify runs the same test ids as before, pass by pass, and its Rust steps' median time over ten verifies is within 5% of the ten before | — |
| α2 | Measure, then switch, task verifies to target selection under `--workspace` | `scripts/reify_verify/narrowing.py`, `scripts/reify_verify/testregion.py` | leaf: a report of compile time both ways and, if switched, a task and a merge verify of one tree with the same program contents | α1 |
| β1 | `programs.py`: programs, selections, build inputs and facts | `scripts/reify_verify/programs.py` | unlocks β2; a verify command prints the document for its plan | α1 |
| β2 | The Rust prefix, the four calls, the policy file | `.cargo/run-with-occt.sh`, `scripts/reify_verify/execute.py`, `verify-units.toml` | unlocks β3, β4, γ, δ; with the variable set by hand, a second run's session report lists Rust tests that would replay | β1, A8 C1, A8 C2 |
| β3 | Counts in the ledger and the attestation, and the closing line | `scripts/verify-ledger.py`, `scripts/reify_verify/testcounts.py` | leaf: with the variable set by hand, `verify-runs.jsonl` carries non-zero replay counts | β2 |
| β4 | The command that runs one named unit in the checkout it is called in | `scripts/reify_verify/cli.py` | leaf: it re-runs one Rust test, one infra script and one GUI command by unit id | β2, γ, δ |
| γ | The infra prefix at both tiers and on the static checks | `tests/infra/run_all.sh`, `scripts/reify_verify/build.py` | leaf: the closing line shows infra scripts that would replay | β3 |
| δ | The GUI prefix | `scripts/gui-vitest-run.sh`, `scripts/reify_verify/build.py` | leaf: the same for the GUI tests | β3 |
| ε | Integration gate: the reify boundary tests | `tests/infra/run-all-classification.manifest` and new members | leaf: the members pass in the gate | β4 |
| θ | Switch on: allow the three classes in `dark-factory-orchestrator.yaml`, set `rerun_unit_command`, and start log mode | `dark-factory-orchestrator.yaml` | leaf, and the pair's production signal: `merge_verify` events from both hosts with non-zero counts of Rust, infra and GUI units that would have replayed | ε, A8 I, A8 P |
| ζ | Two weeks after θ, if `infra` is on: remove the content-skip engine, its manifests, guard and tracer, and settle the open tasks that extend them. If it is not on, say so and stop | `tests/infra/run_all.sh`, `tests/infra/run_all_content_skip_lib.sh` | leaf: `run_all.sh` prints no `SKIP (content-clean)` while infra scripts still replay | θ |
| η | Close this PRD: terminal status, leaf ids, what stays live. Does not wait for ζ | `docs/prds/v0_6/skip-unchanged-tests.md` | leaf: the header | α2, θ |

## Out of scope

Clippy and typecheck of Rust. Doctests, which no gate runs. The `host-exclusive` scripts. Leaving out the
binaries tests start, and the release pre-builds. Fixing the unstable tests the loop finds: it files those.

## Open questions (tactical)

1. Whether all library programs can be left out together as one group. Decide in β1.
2. How the split steps appear in the ledger's phases. Decide in α1, keeping `pre_exec_secs` comparable.
3. Whether the build, `begin` and `open` can run before the test slot is taken, so a held slot covers only
   running. Decide in α1.
