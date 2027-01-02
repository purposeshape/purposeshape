# PRD: skip unchanged tests, and the builds they need

**Status:** decomposed, 2026-12-25 (#12926 to #12943), after review (A8.13). Milestone #7700. **Type:** reify's
side of a cross-project design. **Contract:** dark-factory `plans/verify-result-cache-prd-a8-recorded-runs.md`
("A8"). It owns the seam, the tracer, the records, the decision and the rollout loop, and holds Leo's rulings.
None of that is restated here. **Code anchors** are by symbol, read at reify main `a9d1b355c0a` (2026-12-25).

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
the variable is set. Unset, no call is made and every test runs, so an agent or developer running cargo by hand
is unaffected. When the executable cannot be started, the prefix starts the test itself (A8 R1).

| Class | Where the prefix goes |
|---|---|
| `rust` | `.cargo/run-with-occt.sh`, before its final `exec`, only when nextest is running a test. nextest sets `NEXTEST_ATTEMPT_ID` then, and not when it lists; `cargo run` never sets it |
| `infra` | `tests/infra/run_all.sh`, at the one line that starts a member (`_ra_spawn_member`), which its retry uses too; the task tier's selected leaves (`render.py::_infra_leaf_loop`); and the static checks (`build.py::TEST_INFRA_CHECKS`, `LINT_INFRA_CHECKS`) |
| `gui` | `scripts/gui-vitest-run.sh`, around `vitest run` itself and not `npm test`, and the typecheck commands of `build.py::NodeLane` |

Unit id and attempt come from structured values, never from parsing a command line: for Rust, nextest's
`NEXTEST_BINARY_ID`, `NEXTEST_TEST_NAME` and `NEXTEST_ATTEMPT`, and one variable of reify's that each Rust step
sets to its pass (`debug`, `release`, `debug+gui`), because two passes can share a binary id. `run_all.sh` and
the GUI runner know their own attempt number, and pass the time they give the unit as `--limit`. nextest does not
tell a test its limit, so for Rust `--limit` is one number per pass, the smallest limit the generated
configuration gives any test (1,200 s today).

**Decided in β2 (2026-12-30), who makes the calls and who sees the session.**

- `begin`, `open` and `close` are made by verify's own process, not by a rendered step. Dark-factory's collector
  ends once no process of the first call's session is left, and each step has a session of its own. So `begin` and
  `open` are steps the executor carries out itself, as it does the semaphore's (`plan.py::TestUnitsBegin`,
  `TestUnitsOpen`).
- No step inherits the three `DF_VERIFY_UNITS*` variables (`environment.py::STEP_DROPPED_ENV`): a verify nested in an
  infra script would close the outer session. Of a pass's steps its run alone is given them back, with three of
  reify's own for the runner: the pass, the limit and the policy's path (`testunits.py::TestUnits.step_env`). The
  runner drops all of them before it starts a test. γ gives them to infra steps too (below); δ adds its steps there.
- The policy's path is the checkout's real one in every call. `run` executes at `/opt/reify-canon/ws` inside a mount
  namespace, and the collector outside it could not read a file by that name.

**Decided in γ (2027-01-02), the infra scripts.**

- verify opens the session itself before the first infra step, unless a pass's `begin` or `open` has succeeded: with a
  `begin` whose document names no program (`TestUnits._opened`). In a merge plan the infra steps come before the first
  Rust `begin`, and a lint has no Rust pass. Measured with the real client: when a step's `run` was the first call, no
  collector was left running and the session ended `abandoned`; after an opening `begin` from verify's own process it
  ended `closed` and complete. The call took 2.7 and 3.7 s. When it fails, the infra steps are not handed the session.
  A8.4 does not provide for this call: it has `begin` called once per pass, and a command without a Rust pass call only
  `run` and `close`. The client accepts it as measured, but nothing in dark-factory holds that; dark-factory task 15858
  is to state it in A8.4 and test it, or to give a call meant for it. A client that refused it would cost every infra
  step before the first Rust pass the cache, and a lint all of them, after one warning line.
- The prefix of all three places is one script, `scripts/run-test-unit.sh`. The plan always shows it in front of a leaf
  and a static check, and without a session it only starts the script; `run_all.sh` adds it only while a session is
  open. The script, not its callers, keeps a host-exclusive script away from the client (decision 5), because a
  selected leaf can be one, and neither does one whose bucket pragma is unknown or repeated go through it.
- Each infra step is handed the session and the policy's path. Its ledger block counts the session's units whose ids
  match the scripts it starts: a leaf's glob, a check's path, or `run_all.sh`'s members.
- **For π to measure:** the share of infra units that run because the other tier recorded them last. A leaf and
  `run_all.sh` record one script under one unit id, but never with equal commands: a leaf runs
  `bash tests/infra/<name>.sh`, `run_all.sh` runs `bash` with the script's absolute path, and its members also see its
  own exports and those its step sets (`build.py::RUN_ALL_POOL_ENV`). For a class decided at `run`, dark-factory holds
  the most recent recording whose observations hold, without a look at the command
  (`units/decide.py::_first_that_holds`), and the client, which compares the command afterwards, runs the unit when it
  differs (`command_differs` in the report). So a leaf's recording can hide an older one of `run_all.sh`'s that would
  have replayed, and the reverse. That costs savings, never a wrong replay. With the share known, π decides whether to
  give both places one command or to ask dark-factory to pass over recordings whose command differs.

**Build, list, run.** #12901 split the debug pass into a build step with its own time limit and a
run step. α1 extends that split; it does not invent a second one. In each pass the order becomes: `begin`; a
build of the chosen programs; the harness check over what was built; a listing; `open`; the run, against the
binaries already built (`--binaries-metadata` and `--cargo-metadata`). The passes stay in today's order, each
with its own `begin` and `open`. `verify.sh test` and `verify.sh lint` are separate commands, so each has its own
session and calls `close` once, at its end. Checked with nextest 0.9.136 on a small workspace:

- `cargo nextest list --workspace --test <name>... --lib --list-type binaries-only --message-format json` builds the
  chosen programs and writes the binaries metadata. `run --no-run`, which #12901 uses, builds and writes none.
- With the two reuse flags nextest refuses every selector (`-p`, `--workspace`, `--test`, `--lib`, `--release`,
  `--features`) and accepts filters, profiles, config files and retries. Several `-E` are joined by *or*, so the task
  leg's packages go as `package()` terms into the same expression as the heavy and retry filters
  (`render.py::_filter_fragments`). That is true of every pass, the release pass's own package list included.
- A program outside the filter need not exist on disk. A program inside it must.
- The target runner applies to listing and to running, from a directory inside the workspace only.
- A run that selects no test exits 4. That guards against a filter that matches nothing, so the run step gets
  `--no-tests=pass`, or is not started because nothing was built, only when the programs left out of its pass
  hold at least one selected test.

**The plan stays static.** Every step is rendered before the first one runs, and `--print-plan` is a contract
others parse. So the build is one script step that reads its targets from a file: all of the pass's programs, or
`begin`'s answer. The run step reads another, from `open`: what to run, and whether an empty selection is
allowed. The plan shows the files' names, not hundreds of `--test` words.

**Decided in β2 (2026-12-30), leaving programs out.** `begin`'s answer rewrites the pass's own programs and left-out
files, and only on success, so every failure leaves the full pass in place. What is really built is the closure of the
answer under cargo's target words (`programs.py::built_together`), and only the rest counts as left out. A program
begin left out that `open` does not name in `left_out` is built after all, before the run, by the pass's own build
step. That one rule covers a failed, late or missing `open`, and a dark-factory whose `open` names none yet (A8 G). A
pass whose every program is left out still builds, lists and runs, over nothing: its target word is `--examples`.

The *selection* A8 asks for is the hash of the heavy expression, the ignored-test choice and the filter keys of
the generated nextest configuration. The `package()` terms and retry ids stay out of it (A8.4).

The split is unconditional: with the variables unset the same steps run, without A8's calls, over every program.
So there is one path to keep working, and α1 can be measured before anything is cached.

**The programs of a verify.** A new module, `scripts/reify_verify/programs.py`, names each test program with
its selection and facts for `begin`, and after the build its content's inputs for `open`:

- every repository file named by the dep-info of the program's own unit and of every workspace unit it is
  built from, read after the build. Package directories are not enough: 56 test programs embed files from
  outside them;
- as directories whose file names count: each workspace package it is built from, and whatever a build script
  declares with `rerun-if-changed`. So a new `.rs` file under a harness directory, or a second candidate for a
  module, is a changed input, and `check-dep-info`'s promise (INV-TEST-1) holds for a program left out too;
- the environment variables that dep-info lists, and the files and variables build scripts declare;
- manifests, `Cargo.lock`, `.cargo/`, the toolchain file, `crates/reify-build-utils/native-deps.toml`;
- for a harness unit, `scripts/harness_layout.py` and its tables, because a program left out is not checked again;
- as facts: profile, rustc version, flags, the `--features` given, `workspace` or the exact `-p` list, the C++
  compiler and linker versions, the native-deps lock and the static libraries `.cargo/config.toml` names, and the
  checkout's absolute path. The resolved features follow from these and the manifests; stable cargo does not
  print them.

For the *launch* it names what runs or is read between `begin` and the prefix: `.cargo/run-with-occt.sh` and
`scripts/lib_native_ld_path.sh`, the loader path they work out (they probe the host), `.cargo/config.toml`, and the
generated nextest configuration by content, since its path is new every time. If one of them cannot be stated, the
pass sends no launch and every program is built.

A program whose dep-info is missing or cannot be decoded (`scripts/cargo_depinfo.py`) is sent to `open` without
inputs, so nothing is recorded about its build and it is built every time.

`scripts/describe-test-programs.py` writes both documents. A pass that cannot state its facts, its selection or
its launch sends no document at all, because dark-factory's loader requires a launch object, so every program of
that pass is built and run.

**Building fewer programs.** The Rust steps select targets instead of the whole workspace: `--workspace
--test <name>...`, with `--lib` when a library test program is needed and `--bins` when a binary's is. Checked
on 2026-12-25 with cargo's own planner at `84868dd1a16`:

- With `--workspace` kept and targets narrowed, every program planned was identical to the full build's: 51 of
  51 (three integration programs and the 48 library programs). The 11 binary programs were not checked. On the
  small workspace all kinds were identical, and α1 checks all of reify's.
- With `-p` narrowing, which task verifies use today, workspace members lose features that other members turn
  on: 1 of 2 programs was identical in one sample and 0 of 1 in another. So a task verify's programs often
  differ from the merge verify's, and passes cannot be shared.

`--lib` and `--bins` are all or nothing, and two programs of one name in different packages are built
together. That costs time, never correctness: `open` is told every program that was built, and its answer, not
`begin`'s, says what was left out. The gui-feature pass selects one package with its own features
(`testregion.py::_gui_feature_pass`) and is never narrowed below that. Selecting a package's test target builds
that package's binaries, not another's; α1 keeps the binaries that tests of other packages start built, by a step
of their own if need be.

**Task verifies.** Their crate selection still decides which tests belong to the verify. Moving their build from
`-p` to targets under `--workspace` makes programs match the merge verify's, but may compile more. Leaf α2
measures that first and switches only if task verifies do not get slower; otherwise task and merge passes are
shared only for programs that happen to match. After a switch, `--lib`, `--bins` or a shared name can build a
program of a package the verify does not cover. Such a program is sent to neither `begin` nor `open`: listed
without its tests it would look like a changed one.

**Retries.** A failed-only retry (`retry.py`) and the confirm run (`confirm.py`) run their tests for real; the
dispatcher's session says so (A8 R5). Their ids are bare test names, without a program. Every failed test was in
a program the first attempt built, so a retry selects among exactly those.

**The harness check that reads the build.** `scripts/harness_layout.py check-dep-info` expects the debug pass
to have built every harness unit, and `policy.py::refuse_partial_dep_info_check` enforces that. A narrowed
build runs the check over the programs built, with the ones left out named to it. The check runs before `open`, and in
task verifies too, which skip it today. Otherwise a program it refuses could be recorded, and left out next time.

**The GUI unit.** As it stands it could never be recorded. `npm test` first regenerates the parser, a tracked
file; vitest can write a cache under `node_modules`; and two reporters append to files whose paths change with
every run. So δ makes generating the grammar a step of its own before the unit, sends vitest's cache to the
unit's temporary directory, and passes as `--output` every file the reporters write for a caller: the counts and
the confirm events. The runner has no retry of its own since #9248, so the unit holds one vitest run. A replay
then writes the recorded test counts again, and the attestation reads them as it does today.

## Decisions

1. Reify makes no skip decision and keeps no record of its own.
2. The content skip in `run_all.sh` keeps working until the `infra` class is on. In log mode the prefix only
   observes, so there is still one mechanism that skips. When `DF_VERIFY_UNITS` is set and `DF_VERIFY_UNITS_ON`
   names `infra`, `run_all.sh` neither reads nor writes the content skip's ledger. An older entry stays correct,
   because it means "unchanged since that commit", so nothing needs repair if the class goes back to log. When
   dark-factory runs a verify once more without the cache, that is today's verify, the content skip included.
   Both variables are gone inside a member, so a test that runs `run_all.sh` itself sees today's behaviour. Leaf
   ζ later removes the mechanism. If infra never pays for itself (A8.5), the content skip stays and ζ is
   cancelled.
3. Test counts attested to dark-factory count a replayed test as selected and reported, and add the tests of
   programs left out, whose names the session report gives. The attestation's format does not change (its reader
   refuses unknown fields); the session report is what says how many replayed.
   **Decided in β3 (2027-01-01):** verify reads the session's `report.json` once, after `close`, and takes every count
   from it. For each class the report names it prints
   `verify.sh: test-unit cache: <class>: <n> tests replayed, <n> would have replayed but ran, <n> others ran, <n> programs not built`,
   and each step that was handed the session gets the same numbers in the ledger (`steps[].test_units`). The first three
   add up to all the tests. The tests of a program left out count as replayed, by unit id, whether or not the report
   lists them as units too; the ledger's `tests_left_out` says how many they are, and that is what the attestation
   adds. An attestation is withheld for want of a report only when a pass left a program out. One premise was wrong: a
   pass whose every program is left out does leave a JUnit report. nextest 0.9.136 writes one with no testcase for a run
   of nothing, so a missing report stays a fault and needs no exception.
4. A failed-only retry runs its tests for real.
5. Scripts classed `host-exclusive` never carry the prefix.
6. `verify-units.toml`, reify's policy file, holds the variables to fix, the paths to ignore and the units never
   to trace. A row needs a reason and goes through review like any change; a row of the last two kinds needs an
   owner (A8.4). The first list: fix `DF_VERIFY_ROLE` to `task`; remove nextest's per-run values
   (`NEXTEST_RUN_ID`, `NEXTEST_ATTEMPT_ID`, `NEXTEST_TEST_GLOBAL_SLOT`, `NEXTEST_TEST_GROUP_SLOT`), the run and
   attempt ids the ledger sets, the `REIFY_RUN_ALL_*` channel paths, and the values dark-factory and the
   canonical build path make anew for every command (`PYTEST_DEBUG_TEMPROOT`, `REIFY_VERIFY_EVENT_LOG`, the
   server, socket and log paths of `scripts/canon_cache.py`, `REIFY_CANON_ACTIVE`). A value a test needs is fixed
   to an equivalent one, not removed. The list also names `/opt/reify-canon/ws` as the checkout's second root,
   ignores no path beyond A8's three kinds, and takes the rows π finds. No code under `crates/`, `gui/`,
   `scripts/` or `tests/` reads the four nextest values today.
   **Decided in β2 (2026-12-30):** `REIFY_VERIFY_RUN_ID` is fixed, not removed, because a verify a test starts
   without one would write the run ledger as a top-level run. `RUSTC_WRAPPER` is fixed to empty, because the sccache
   server's address is removed and a test that runs cargo must not reach for a default server. The values a login or
   a unit start makes anew (`INVOCATION_ID`, `JOURNAL_STREAM`, `SYSTEMD_EXEC_PID`, `SSH_*`, `XDG_SESSION_ID`) are
   removed too.
7. Dark-factory's code has to be running before reify's configuration names its keys, because the config model
   refuses a key it does not know, and then every reload fails until a restart. Merged is not running. So θ waits
   for A8 I and first reads, from the newest `merge_verify` event, which dark-factory commit the dispatcher runs;
   ρ confirms that the running orchestrator took the keys.

## Pre-conditions

- A8 leaves C1 and C2 before β2; A8 P and G before π. α1, α2 and β1 need nothing from dark-factory.
- #12901 before α1: it rewrote the same functions. It landed on 2026-12-25.
- Substrate, checked present: the target runner, and nextest's use of it for each test and for listing;
  a runner that exits 0 without running the test makes nextest and its JUnit file report a pass; nextest's
  reuse-build flags; `strace` 6.8 and a C compiler on the workstation, verify-trial and the laptop, each with
  `ptrace_scope` 1, which allows tracing a child; no test in `crates/` uses ptrace. Three infra members use `strace`
  themselves and cannot be traced. No new `.ri` syntax.

## Cross-PRD relationship

| Other | Direction | Seam | Owner | Status |
|---|---|---|---|---|
| dark-factory A8 | consumes | the session, the four calls, the documents | A8 | this pair |
| #12901 | builds on | the debug pass's build step and its time limit | #12901 | α1 waits for it |
| `docs/prds/merge-gate-riders.md` §4 (content skip) | retires | the skip engine and its manifests | this PRD, ζ | once `infra` is on |
| `docs/prds/merge-gate-compile-cost.md` | questions | merging small test programs into harnesses | that PRD; ι measures it again | ι |
| `docs/prds/verify-retry-failed-only.md` | parallel | retried tests are never replayed | this PRD, α1 and β2 | — |
| `docs/prds/warm-lane-pool-cow-seeding.md` | constrained by | a verify that may advance the warm base builds everything (A8 R9) | A8, C1 | — |
| #7424's ledger | extends | replay counts per step | this PRD, β3 | — |
| #11435, #12900 | none | infra order, the semaphore test; useful without a cache | themselves | filed |

## Boundary tests

A8.8 holds the cross-project table. Reify adds, as `tests/infra` members in Python that drive reify's side against a
stand-in executable with canned answers, so that the gate needs no dark-factory code:

| Scenario | Expected |
|---|---|
| variables unset | no call is made; every test of the pass runs; no process sees a new variable |
| the executable is absent at any call; `begin` or `open` exits non-zero | every test builds and runs; the verdict is theirs; one line says why |
| `run` exits non-zero without having run the test | the test counts as failed like any other: reify's usual retries apply, it adds none for this, and it does not start the test itself. Only dark-factory can tell a fault from a failure (A8 R1) |
| nothing left out | the tests listed by the split build equal the unsplit listing, by id, in every pass, the release and gui passes and a `-p` task verify included |
| one program left out | the ids listed plus the ids `begin` gave for it equal the full list; the attested counts are the full list's |
| every program of a pass left out; and all but one, which has no selected test | the pass runs nothing, succeeds, and its tests are attested |
| a filter that matches nothing, with nothing left out, and with a program left out that has no selected test | the pass fails, as today |
| the harness check fails after a build, in a merge and in a task verify | nothing about that build is recorded, and the next verify builds and fails again |
| a library left out by `begin` and built with another one | it runs, and is counted once |
| a source file embedded from another package | is among the program's build inputs |
| a new file under a harness directory; a second candidate for a module | changes the program's build inputs |
| nextest's listing calls, and `cargo run` | pass through without the prefix |
| a replayed test | appears in nextest's report and in the attested counts |
| a replayed GUI run | its test counts are attested |
| a member retried by `run_all.sh`, a failed-only retry (narrowed GUI specs included) | the second attempt runs, and carries its attempt number or its session's retry flag |
| `infra` on, a member that runs `run_all.sh` itself | the inner run's content skip behaves as today |

## Decomposition

Dark-factory's tasks named under *After*: C1 dark_factory:15448, C2 :15447, P :15446, G :15454, I :15458.
Files are the main ones; an architect may add others. Every leaf that changes a plan's commands also updates the
`tests/infra` members that pin them, and a new module or member is registered in
`scripts/verify-pipeline-infra-tests.txt`, and each new member's `.sh` wrapper declares its bucket in the
`# run-all-bucket:` pragma on its line 2 (task 9303 retired `tests/infra/run-all-classification.manifest`).

| # | Task | Files | Signal | After |
|---|---|---|---|---|
| α1 #12926 | Split build, list and run in every Rust pass, selecting by target under `--workspace`, extending #12901's build step; retries and the confirm run follow; `check-dep-info` accepts programs left out | `scripts/reify_verify/render.py`, `scripts/reify_verify/nextest.py`, `scripts/reify_verify/plan.py`, `scripts/reify_verify/testregion.py`, `scripts/reify_verify/retry.py`, `scripts/reify_verify/confirm.py`, `scripts/reify_verify/policy.py`, `scripts/reify_verify/programs.py` (names only), `scripts/harness_layout.py` | unlocks α2, β1; a verify lists the same test ids as before, pass by pass, and a committed comparison on one host and one built tree, old and split commands run alternately five times each, shows the split's median within the spread of the old one's, and equal program contents for every program | #12901 |
| α2 #12927 | Measure, then switch, task verifies to target selection under `--workspace` | `scripts/reify_verify/narrowing.py`, `scripts/reify_verify/testregion.py` | leaf: a report of compile time both ways and, if switched, a task and a merge verify of one tree with the same program names | β1 |
| β1 #12928 | `programs.py`: selections, facts and launch, and after a build the inputs and directories | `scripts/reify_verify/programs.py`, `scripts/cargo_depinfo.py` | unlocks β2; a verify command prints both documents for its plan | α1 |
| β2 #12929 | The Rust prefix, the four calls, the pass variable, the policy file with its row in the census of declarable surfaces | `.cargo/run-with-occt.sh`, `scripts/reify_verify/execute.py`, `scripts/reify_verify/render.py`, `scripts/reify_verify/environment.py`, `verify-units.toml`, `docs/legibility/design-invariants.md` | unlocks β3; with a private session store, a second run of one tree reports at least one Rust test that would replay, and for every other test the reason, by variable or path | β1, A8 C1, A8 C2 |
| β3 #12930 | Counts in the ledger and the attestation, and the closing line | `scripts/verify-ledger.py`, `scripts/reify_verify/testcounts.py`, `docs/notes/verify-instrumentation-ledger.md` | unlocks γ; with a private session store, `verify-runs.jsonl` carries non-zero counts of Rust tests that would replay, and the closing line shows them | β2 |
| γ #12931 | The infra prefix at both tiers and on the static checks; the content skip stands down as decision 2 says | `tests/infra/run_all.sh`, `tests/infra/run_all_content_skip_lib.sh`, `scripts/reify_verify/render.py`, `tests/infra/run-all-ambient-vars.manifest`, `tests/infra/adoption-ratchet.manifest` | unlocks δ; the closing line shows infra scripts that would replay | β3 |
| δ #12932 | The GUI prefix; generating the grammar before the unit; vitest's cache and the reporters' files | `scripts/gui-vitest-run.sh`, `gui/package.json`, `scripts/reify_verify/build.py`, `scripts/reify_verify/render.py`, `scripts/reify_verify/testcounts.py` | unlocks β4; on a second run of one tree the vitest unit and the typecheck would replay. If something still prevents it, the report names it and θ leaves `gui` off | γ |
| β4 #12933 | A command that runs one class as a merge verify plans it, in whatever role it is started, for recording outside the verify (A8.5) | `scripts/reify_verify/cli.py`, `scripts/reify_verify/policy.py`, `scripts/reify_verify/build.py` | unlocks ε; for each class it runs the same units with the same commands as a merge verify, started from the offline lane's environment | δ |
| ε #12934 | Integration gate: the reify boundary tests | new members, each wrapper's `# run-all-bucket:` pragma | leaf: the members pass in the gate | β4 |
| π #12935 | Run A8 P's harness on reify's own programs and scripts: outcomes, CPU and wall time traced and untraced, per class; every program of two builds of one tree compared. Then two verifies of one tree with the environment a dispatcher and the canonical build path give, first in log, then on | `docs/notes/verify-units-trace-cost.md`, `verify-units.toml` | leaf: the committed report; it names the host, the classes over 15%, the share of recorded units that held in the second verify, the share of infra units the other tier's recording hid (the γ note in "One prefix") and every value that differed, and adds the policy rows for tests that cannot be traced and programs whose content is unstable | ε, A8 P, A8 G |
| θ #12936 | Allow the classes in `dark-factory-orchestrator.yaml`: `units_rust`, `units_infra` and, if δ made it recordable, `units_gui` to `auto`; classes over 15% into `units_offline_recording`, with their offline-lane command (β4). A class of which less than half held in π's second verify stays `off` until that is fixed | `dark-factory-orchestrator.yaml` | unlocks ρ; the keys are on main and dark-factory's loader accepts the file | α2, π, A8 I |
| ρ #12937 | Deterministic: reload the configuration and confirm the running orchestrator took the keys | none | unlocks κ; done, with the reload's verdict | θ |
| κ #12938 | Deterministic predicate, asked daily: log mode is live (`units check live`) | none | leaf, and the pair's first production signal: `merge_verify` events from every host that verifies, with non-zero counts of units that would have replayed, for each class allowed | ρ |
| λ #12939 | Deterministic predicate, asked daily: Rust is on (`units check on rust`) | none | leaf, and the goal's signal: a real verify whose event shows Rust tests replayed and programs not built. The unmet conditions are in every answer | κ |
| μ #12940 | Deterministic predicate, asked daily: infra is on (`units check on infra`) | none | unlocks ζ; as λ, for infra. If infra does not pay for itself, whoever answers cancels μ and ζ together and the content skip stays | κ |
| ζ #12941 | Two weeks after μ: remove the content-skip engine, its manifests, guard and tracer | `tests/infra/run_all.sh`, `tests/infra/run_all_content_skip_lib.sh`, `tests/infra/skip_closures_guard.py`, `tests/infra/skip_closure_trace.py`, `tests/infra/run-all-skip-closures.manifest`, `tests/infra/run-all-skip-literals.manifest` | leaf: `run_all.sh` prints no `SKIP (content-clean)` while infra scripts still replay | μ |
| ι #12942 | Two weeks after κ: assess whether splitting the Rust tests into more, smaller programs would improve throughput, given what builds cost. Measures and recommends; changes no test layout | `docs/notes/test-program-size-assessment.md` | leaf: the committed report described below | κ |
| η #12943 | Close this PRD: terminal status, leaf ids, what stays live. Does not wait for λ, μ, ζ or ι | `docs/prds/v0_6/skip-unchanged-tests.md`, `docs/prds/v0_6/skip-unchanged-tests.capability-manifest.md` | leaf: the header | α2, κ |

κ, λ and μ go to Leo after thirty "not yet" answers. The two weeks of ζ and ι are delayed milestones on the tasks.

**What ι's report holds** (asked for by Leo on 2026-12-25: "assess whether to break up the tests into more smaller
executables: given build costs would it improve throughput?"). Net CPU time and wall time per merge verify and per
task verify, for today's layout against at least two splits, on verify-trial and on the workstation, and a
recommendation. If it recommends a split it files a decision for Leo with the figures, not the split. If Rust is not
on by then, it uses the log-mode data and says so. It weighs:

1. *The gain*: test time that would no longer run and programs that would no longer be built, because a change
   reaches fewer programs. From the recordings and build recordings of real merges, not a model. Changes to a
   program's own test files are counted apart from changes to the crates it links: a split helps with the second kind
   only if the smaller programs link fewer crates.
2. *The cost*: more compiling, linking and listing, disk in every warm lane, and sccache, which does not cache test
   programs.
3. *The decision it would reverse*: `docs/prds/merge-gate-compile-cost.md` merged small test programs into one
   harness per subsystem to cut build time, and `scripts/harness_layout.py` enforces that. What has changed
   since, if anything.
4. *The opposite move*: whether merging some programs further would now be better.

Known on 2026-12-25 (A8's evidence): 822 test programs, of them 763 integration, 48 library and 11 binary. On
verify-trial the debug step averages 86 s of build and listing against 649 s of running; on the workstation 570 s
against 2,323 s. `eval_core` alone was 30% of debug test time on 2026-12-24. When a program's code had changed, nearly
every sampled test in it had run a changed function. That suggests splitting helps less than it looks, but it was
three programs and small samples: something to test, not a finding.

## Out of scope

Clippy and typecheck of Rust. Doctests, which the full gate does not run (the narrow gate's comments lane does).
The `host-exclusive` scripts. Leaving out the binaries tests start, and the release pre-builds. Fixing the unstable
tests the loop finds: it files those.

## Open questions (tactical)

1. Whether all library programs can be left out together as one group. Decide in β1.
   **Decided in β1 (2026-12-26):** yes, and the documents need no group for it.
   - Each library program is its own entry.
   - The build passes `--lib` exactly when a library program remains in its target file
     (`programs.target_args`), so all are left out together exactly when `begin` leaves every one out.
   - Leaving out only some builds them all, `open` is told each one built, and they run (time, never a test).
   - `tests/infra/test_test_programs_build.py` shows that a build without any library program builds every
     other program at the same path.
2. How the split steps appear in the ledger's phases, and what `pre_exec_secs` then measures. #12901 changes it
   first; α1 keeps figures before and after comparable, or says in the ledger's note from when they are not.
   **Decided in α1 (2026-12-26):** each pass has build and list phases of its own; compare across the landing by
   summing them, as `docs/notes/verify-instrumentation-ledger.md` ("Across task 12926's landing") says.
3. Whether the build, `begin` and `open` can run before the test slot is taken, so a held slot covers only
   running. Decide in α1.
   **Decided in α1 (2026-12-26):** no; naming, build, check and listing stay inside the held slot (task 4862's
   rule; dated note under D6 of `docs/prds/test-run-concurrency-semaphore.md`).
4. Which binaries are started by tests of another package, and whether a step of their own builds them. Decide in α1.
   **Decided in α1 (2026-12-26):** `reify-mesh-worker`, built by its own prebuild step, plus `reify`, which one
   reify-spec-conformance test runs only when vouched fresh; see `docs/notes/nextest-split-pass-comparison.md`.
