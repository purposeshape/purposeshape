# Verify pipeline — design rationale

This note explains **why** the verify planner behaves as it does. The planner is the `scripts/reify_verify` package, which the two-line `scripts/verify.sh` shim execs through `scripts/verify.py`. Each section states one rule, says why it holds, and points at the Python symbol that implements it. A `Guard:` line names the test that enforces the rule, where one exists.

**Provenance.** These sections home the comment blocks that ζ classified as persistent rationale when it replaced the bash body with the Python planner, in commit 1102de0467 (`task/9112`, "feat: scripts/verify.sh becomes the two-line exec shim (#9112 step-8, S18 ζ)"). The pre-cutover text is readable with `git show 1102de0467^:scripts/verify.sh`. Each rule here was re-derived against the current Python code. Where a bash comment had gone stale, the section describes what the code does now.

**Pointers** take the form `scripts/reify_verify/<module>.py::<symbol>`, with `Class.member` for a property or method. Cite by symbol, never by line.

**Where the rest lives.** Knob names, parsers, defaults and the admission-gate tables are in `docs/notes/verify-pipeline-knobs.md`; this note names a knob and points there. The scope contracts C1–C5 are defined in `docs/prds/verify-scope-contract.md`; this note cites them by name.

## Entry point & contracts

### One entry point, its contracts and its outer walls

**One entry point.** dark-factory's verify commands (`test_command`, `lint_command` in `dark-factory-orchestrator.yaml`) and the main-branch git gate (`hooks/project-checks`, `hooks/pre-merge-commit`) all run `scripts/verify.sh`. The orchestrator gate and the hook gate are therefore one program and cannot drift apart.

**Scope contracts, by name.** `--scope all` is the full workspace with no narrowing (C1). A role whose policy sets `force_scope_all` (merge, background) turns any `staged` or `branch` request into `all` (C2); a merge in progress (`MERGE_HEAD` present) forces `all` the same way. A `branch` request whose `git merge-base main HEAD` cannot be resolved fails wide to `all` rather than guessing a narrower set (C5). Each forced widening prints a notice naming its cause, so a log shows why a narrow request ran wide.

**`--print-plan` is a faithful oracle.** `--print-plan` and a real run build the plan through the same call, and only the last step differs: render the steps, or run them. A printed plan is therefore what a run would execute, and a test can assert a plan's shape without running cargo. Planning-time probes still run under `--print-plan` (the nextest availability probe, for one), because the plan they shape must match what a run would get.

**`--confirm-failed` owns its whole output.** Its merged stdout and stderr are a wire contract, one confirmed-failing test id per line, so it bypasses the plan executor. See the `--confirm-failed` part below.

**The background role.** `DF_VERIFY_ROLE=background` is dark-factory's main-tip integrity sweep (task 5210). It has merge-level completeness: `--profile both` by default, `--scope` forced to `all`, and the wholesale infra pool. It runs at idle priority. Unlike merge it is not admission-exempt, and it draws on the task jobserver pool, so it competes with task lanes and never takes the merge fast lane.

**Outer-wall derivations.** The values are in the knobs registry. The reasoning behind them is here, because the registry has no column for it:

- debug test pass, 60m: η/4521's worst observed completion (798.9 s) × 4.5, the house production-weighted margin;
- release test pass, 90m: a cold sccache relink of the native kernels (OCCT, OpenVDB, gmsh, manifold) runs under a separate sccache profile from debug, and pushed the combined release build and execution past the 60m debug budget (task 5382, esc-5370-2);
- merge-path release pre-builds, 45m: the cold duration has never been measured. The only datum is a lower bound: a fixed 10m wall SIGTERM'd `reify-cli` mid-compile on a cold merge lane with no failing assertion (esc-5382-1). 45m is that 10m × 4.5. A margin on a truncation point carries less assurance than one on an observed completion, so if a pre-build is ever cut at 45m, **measure the real duration and re-derive; never multiply again**. The pre-builds take this budget from the release test pass, which then inherits a warm native cone, so the two budgets are not additive;
- gui-feature test pass, 45m: a cold `--features gui` build (tauri, webkit2gtk, OCCT link) measured 20m42s; a warm re-run took 137 s, of which nextest execution over 906 tests was 59 s. It is a separate knob from the clippy wall because it budgets build plus execution, where clippy budgets a compile only.

The merge role's outer wall, which must not preempt these inner walls, is `merge_verify_cold_command_timeout_secs` in `dark-factory-orchestrator.yaml`; that key's comment block is the single source for the relationship.

Symbol: `scripts/reify_verify/cli.py::USAGE`, `scripts/reify_verify/cli.py::parse_invocation`, `scripts/reify_verify/scope.py::resolve_scope`, `scripts/reify_verify/policy.py::ROLE_TABLE`
Guard: `tests/infra/test_verify_policy.py` (`TestUsage`, `TestForcedScopeInTreeUnderTestClone`), `tests/infra/test_verify_role_policy.py` (`TestMergeOuterWall`)

## Admission

### compile_gate is a thin cpu_admit call with a higher threshold and no window

`compile_gate` resolves the `REIFY_COMPILE_GATE_*` knobs and makes one `cpu_admit admit` call. Unlike `psi_gate` it has no spacing window and no dispatch file: compiles already run concurrently under the jobserver, which owns their throttling, and serialising compile starts would duplicate it. Its CPU threshold sits well above `psi_gate`'s, so that one admission-exempt merge holding its reserved core share does not by itself trip it; only sustained multi-lane oversubscription does. The threshold reasoning is in the knobs doc § "The three verify-pipeline admission controls". A role the role table marks `admission_exempt` (merge) passes straight through: the merge gate never waits.

Symbol: `scripts/reify_verify/admission.py::_compile_gate`
Guard: `tests/infra/test_verify_plan_structure.py` (`TestAdmissionGatesPerRole`)

### compile_gate holds until pressure drops, inside clock-stop scope, and never exits 75

`compile_gate` sets cpu_admit's clock reason, so admit mode holds until PSI falls below both the CPU and the memory ceiling, rather than admitting on a timeout. It never exits 75, so it can delay a compile but never requeue a task (task 4920). A contended wait emits the `@@REIFY_CLOCK_STOP@@` / `@@REIFY_CLOCK_HEARTBEAT@@` / `@@REIFY_CLOCK_START@@` markers with `reason=psi_pressure`. That reason token is `psi_gate`'s: dark-factory's clock-stop parser has recognised it since the 2026-06-27 deploy (task 4838), and it is marker-based and gate-agnostic, so bringing compile_gate into clock-stop scope needed no dark-factory change. `REIFY_COMPILE_GATE_MAX_WAIT` no longer bounds the hold. Under permanent host saturation the hold is indefinite by design and heartbeats rather than hangs. The memory ceiling is far easier to trip than the CPU one, so on a busy host a long hold usually means ambient memory pressure: read `/proc/pressure/{cpu,memory}` before suspecting a wedge. Forward progress under sustained saturation is a dispatch-admission problem, not a verify-layer one (`docs/prds/verify-admission-wait-clock-stop.md`).

Symbol: `scripts/reify_verify/admission.py::_compile_gate`, `scripts/reify_verify/admission.py::CLOCK_REASON`
Guard: `tests/infra/test_verify_compile_gate.sh` (X1, X2)

### The lint-side compile gate fires only before check or clippy, and action=all carries two

The lint-side compile-gate step is emitted only when `cargo check` or `cargo clippy` will run: a lint or typecheck family over the Rust crates. It is a backstop for load the jobserver cannot see: the one implicit token each concurrent cargo holds beyond the FIFO pool, and non-cargo work. On action=all the plan deliberately carries two compile-gate steps: this one, before the clippy/check wave, and the test region's, before the test-binary build. They gate different compile waves separated by the long clippy phase, across which PSI can change materially, so the second is a fresh check rather than an accidental double gate. Both are emitted for every role, which keeps the plan's shape role-invariant; the merge bypass happens at run time inside the gate.

Symbol: `scripts/reify_verify/build.py::_compile_gate`
Guard: `tests/infra/test_verify_compile_gate.sh` (W1–W3, W5)

### The test region's compile gate sits after psi-gate and before the slot acquire

In the test region the compile-gate step comes after `psi-gate` and before the semaphore acquire. It is the load gate for the whole build-and-test block: test binaries link the native kernels (OCCT, OpenVDB, gmsh, manifold) at roughly 1–3 GiB RSS per link, and since task 4862 compile and execution run in one slot, so the block is entered only under acceptable CPU and memory pressure. Its memory dimension is the binding constraint here. It holds until pressure drops, as the gate always does now (the "admit-on-timeout" behaviour the old comment described was removed by task 4920). The step is emitted for every role; the merge role bypasses it at run time.

Symbol: `scripts/reify_verify/testregion.py::steps`
Guard: `tests/infra/test_verify_compile_gate.sh` (W4, W4b)

## Run environment

### The jobserver owner stamp decides LIVE, STALE or unknown

`scripts/jobserver-balancer.py` writes `<fifo>.owner` as `<pid> <boot_id>` right after it opens each FIFO. A clean exit unlinks both; a crash leaves the stamp naming a dead pid. The probe reads that stamp. STALE needs proof: the pid is not alive, or the stamp's boot id differs from a readable host boot id, which catches pid reuse after a reboot. A missing, malformed or unterminated stamp is unknown, which counts as LIVE, because ambiguity is not proof of death and a balancer that predates the stamp writes none (task 5146). Known gap: a pid reused by an unrelated process within the same boot still reads as LIVE. Closing it would need the balancer to stamp the process start time as well.

Symbol: `scripts/reify_verify/environment.py::owner_liveness`
Guard: `tests/infra/test_verify_plan_structure.py` (`TestJobserverOwnerProbe`)

### Inherit a jobserver FIFO only when it is a FIFO and not provably stale

The step environment exports `CARGO_MAKEFLAGS=--jobserver-auth=fifo:<fifo>` only when the role's FIFO exists and its owner is not provably stale. Otherwise it leaves the variable unset, cargo runs its own job pool, and a stale FIFO prints a warning. A FIFO left behind by a crashed balancer holds no tokens, so adopting it blocks every rustc forever, until the outer wall fires (task 5146). The role picks the pool: merge takes the merge FIFO; task and background take the task FIFO; offline takes none, so it never contends with either. FIFO names and the break-glass `REIFY_JOBSERVER_SKIP_LIVENESS_PROBE` are in the knobs registry.

Symbol: `scripts/reify_verify/environment.py::_jobserver`, `scripts/reify_verify/policy.py::jobserver_fifo`
Guard: `tests/infra/test_jobserver_role_fifo.sh`

### Capture the ambient loader path before the OCCT prepend

`REIFY_AMBIENT_LD_LIBRARY_PATH` is captured from the loader path as it stood on entry, before the OCCT directories are prepended. It is the one source for restoring a clean path, so it must be taken before any prepend, or every restore built from it becomes a no-op. The step environment carries the OCCT path for cargo; non-cargo TOOL steps restore the captured ambient; planning subprocesses never see the OCCT path at all. The full scope contract, the conda-prefix hazard behind it, its exception classes and its guards are in the knobs doc § "Loader path — `REIFY_AMBIENT_LD_LIBRARY_PATH` and the TOOL scrub (task 5730)".

Symbol: `scripts/reify_verify/environment.py::build`
Guard: `tests/infra/test_verify_ld_library_path_scope.sh`

### Prefer nextest; retry a failing probe only when the binary is present

The plan prefers cargo-nextest: one global pool over hundreds of test binaries, with OCCT concurrency bounded by its test group. A non-zero `cargo nextest --version` is ambiguous: nextest may be absent, or a fork may have failed under host pressure (task 4971, esc-4959-57). A cargo-nextest binary on PATH settles it. Absent, the plan falls back to `cargo test` as before. Present, the probe is retried a fixed number of times (bounded, not a poll), and if every retry fails verify refuses loudly rather than silently planning the cargo-test fallback, which has no `-E` filterset support. The probe runs under `--print-plan` too, because the plan's `nextest=` header must reflect real availability. Automation that prints plans repeatedly should set `REIFY_NEXTEST_PROBE_RETRY_SLEEP=0`.

Symbol: `scripts/reify_verify/environment.py::nextest_probe`
Guard: `tests/infra/test_verify_nextest_probe.sh`

## Scope decision

### Gather rename sources as well as destinations

A staged or branch diff is read twice: once for the changed paths, and once more, with explicit `-M`, for the source side of each rename under the two carve-outs that key on a path (`tests/prd-gate/fixtures/*.ri` and `docs/gui-event-channels.md`). `git diff --name-only` prints only a rename's destination, so `git mv <coupled>.ri <new>.ri` would otherwise present a fresh basename, classify as needing no heavy checks, and break the compiled test that opens the old path, on a hook-gated docs commit on `main` that has no later gate (task 5536). Explicit `-M` makes the result independent of the ambient `diff.renames` config. A failure of either diff fails wide to scope all (C5); an empty rename list is the normal case.

Symbol: `scripts/reify_verify/scope.py::RENAME_SOURCE`, `scripts/reify_verify/scope.py::gather_changed`
Guard: `tests/infra/test_verify_scope.sh` (PG-RENAME, PG-RENAME-b, GEC-RENAME, GV-FAILWIDE-1, GV-FAILWIDE-2)

### A prd-gate fixture runs heavy checks only when something reads it

A changed `tests/prd-gate/fixtures/*.ri` runs every check family when a compiled Rust test names it, the gui family when the vitest ledger pins it, and nothing otherwise. This keeps the `/prd` one-commit landing on `main` (PRD, capability manifest and its fixtures, through the pre-commit hook's `--scope staged`) a seconds-long hook instead of a full workspace run. Adding a fixture is safe because nothing globs the directory: Rust tests name fixtures one leaf at a time. Both coupled sets are now **derived** from the tree, not hand-listed: the Rust set from tracked `*.rs` lines naming a fixture (minus lines carrying the reviewed `pg-drift:allow` marker), and the gui set from `gui/src/__tests__/reifyGrammarCorpus.expected-clean.json`. Under `--scope staged` both are read from the index, which is what the commit holds. A failed derivation counts every fixture as coupled (C5). The merge gate still runs `--scope all` (C2). The no-directory-glob premise is itself tested, and an uncoupled fixture that trips the PTODO ratchet is caught on this path by the cheap PTODO gate (Infra selection, below).

Symbol: `scripts/reify_verify/scope.py::_fixture_signals`, `scripts/reify_verify/scope.py::derive_fixture_coupling`
Guard: `tests/infra/test_verify_scope.sh` (PG-1, PG-1b, PG-2, PG-3, PG-4, PG-5, PG-DRIFT-LEDGER, PG-DRIFT-DIR, GV-6)

### docs/gui-event-channels.md earns the gui family ahead of the docs catch-all

This one doc runs the gui family even though it sits under `docs/`, because two automated consumers read it directly: `scripts/check_event_inventory.sh` (the channel-name column) and `gui/src/__tests__/eventChannelConsumerCoverage.test.ts` (the consumer column, gated on the gui family) (task 6281). An in-place edit does not need the Rust family: `scripts/verify-pipeline-infra-tests.txt` maps the path to `tests/infra/test_check_event_inventory.sh`, which runs on any task-tier test run whose diff changes the doc, and is stronger than the lint-side inventory check the Rust family would add. Running the Rust family here would turn a docs-only hook commit into the full workspace gate for coverage it already has. A **rename** of the doc is the exception: the map matches the destination path only, so a rename forces the Rust family, whose lint-side inventory check fails when the doc is missing. The carve-out covers that exact path, not the per-channel pages under `docs/gui-event-channels/`, which neither consumer reads.

Symbol: `scripts/reify_verify/scope.py::_classify`, `scripts/reify_verify/scope.py::GUI_EVENT_CHANNELS`
Guard: `tests/infra/test_verify_scope.sh` (GEC-pos, GEC-neg, GEC-neg2, GEC-RENAME)

### A corpus leaf runs every family, and each one is earned

A changed `examples/*.ri` (nested directories included) runs the rust, gui and OCCT-gate families. Each is earned by a named consumer, not by fall-through caution (task 7427). Rust: the corpus gates are compiled test targets that open these leaves by path. Gui: `gui/src/__tests__/reifyGrammarCorpusLedger.test.ts` walks `examples/` recursively. OCCT gate: reify-eval and reify-cli, which read the corpus, are both in `scripts/occt-touching-crates.txt`. The planner reaches this result through `_classify`'s final arm, and the leaf seeds the corpus crates (`scripts/reify_path_attribution.py::RI_CORPUS_CRATES`) for narrowing, so a narrowed run tests the crates that read the corpus.

Symbol: `scripts/reify_verify/scope.py::_classify`
Guard: `tests/infra/test_verify_scope.sh` (EX-1, EX-1n, GV-8)

## Infra selection

### Changed artifacts select their infra tests through one map

On a task-tier run, each changed path is looked up in `scripts/verify-pipeline-infra-tests.txt`, and every row whose artifact matches adds its test glob to the selective-infra leaves (task 4523). A glob, not a name list, so a new `test_verify_*.sh` guard is covered without a map edit. Scope all carries no changed paths, so it selects nothing here; the merge and background roles run the wholesale infra pool instead, so each infra test runs once per gate. A map that is absent selects nothing, which keeps fixtures that omit it working.

Symbol: `scripts/reify_verify/selection.py::select_infra`
Guard: `tests/infra/test_verify_scope.sh` (VS-pos, VS-neg, VS-incl, VS-coverage, DS-pos, DS-neg)

### The harness-kLOC guard fires on a branch that grows a harness

`tests/infra/test_harness_kloc_cap.sh` has no map row, because its trigger is not one artifact: it is growing a harness in a consolidatable crate (task 5328). Under `--scope branch` it is selected when the merge-base diff adds or modifies a `crates/<c>/tests/harness_*.rs` root or a file under a `harness_*/` module directory, or adds a top-level standalone `crates/<c>/tests/*.rs`. Roots and module files accept A and M: the cap measures the root plus its module directory, and a modified root is the only trace a rename-based consolidation leaves, since the diff filter drops R entries. A standalone file accepts only A, because re-accretion is an add by construction and an edit to a grandfathered file carries no signal. The crate set is read from its one owner, `tests/infra/harness-layout-lib.sh`. Branch scope only: an introducer sees the violation on their own lane in seconds instead of at the merge gate, which stays the wholesale authority, so a miss here costs latency, never coverage.

Symbol: `scripts/reify_verify/selection.py::_harness_kloc`
Guard: `tests/infra/test_verify_scope.sh` (B-KLOC, B-KLOC-rename, B-KLOC-merge)

### The cheap PTODO ratchet runs on the staged hook path

Under `--scope staged`, a staged path with a swept extension selects `tests/infra/test_reify_audit_ptodo.sh`, with `REIFY_PTODO_RATCHET_REQUIRED=1` (task 6817). `hooks/project-checks` is the only production caller of `--scope staged`, and a hook-gated commit on `main` is the one landing path with no later gate. The ratchet had moved to the merge-tier pool only, so a docs landing carrying an uncoupled prd-gate fixture got neither; a phantom-tracking marker reached `main` that way and reddened every task's post-merge verify. Keying on the whole swept-extension set closes the same-class holes (`docs/**/*.ri`, `gui/**/*.{ts,tsx,js}`) in one rule. The leaf requires its ratchet, so a stale `reify-audit` whose rebuild fails refuses instead of skipping the fingerprint ratchet; it also leaves `REIFY_AUDIT_NO_COLD_BUILD` unset, so a stale binary rebuilds inside the leaf's wall. Not extended to `--scope branch`, where the merge gate already provides the signal. Not armed at the merge tier either: there the ratchet runs in the run_all pool under `REIFY_AUDIT_NO_COLD_BUILD=1`, where a stale binary can still skip it.

Symbol: `scripts/reify_verify/selection.py::_ptodo`
Guard: `tests/infra/test_verify_scope.sh` (PT-1, PT-1-vacuity, PT-CTRL-BRANCH, PT-CTRL-MERGE, PT-RATCHET-REQ)

### The PTODO extension list is a derived copy of is_swept_ext

The staged PTODO trigger's extension list copies `is_swept_ext` in `crates/reify-audit/src/ptodo.rs`, cited by function name, and the path is case-folded before matching, as `is_swept_ext` lowercases. The behavioural source of truth is a drift probe that re-derives the set from the Rust source and fails if `is_swept_ext` gains an extension the copy lacks. The probe is one-directional: a copy still carrying an extension the Rust function drops over-selects one cheap leaf, which is the safe direction of error.

Symbol: `scripts/reify_verify/selection.py::PTODO_SWEPT_EXTENSIONS`
Guard: `tests/infra/test_verify_scope.sh` (PT-DRIFT, PT-CASE), `tests/infra/test_verify_selector_copies.py`

### The PDIAG ratchet fires on a branch that could move a count

Under `--scope branch`, `tests/infra/test_reify_audit_pdiag.sh` is selected when the merge-base diff adds or modifies a file the PDIAG scan counts (a copy of `is_swept_path` in `crates/reify-audit/src/pdiag.rs`), or the baseline `crates/reify-audit/pdiag-baseline.txt` itself (task 7691). The ratchet had run only in the merge-tier pool, and task 7376 learned of two code-less diagnostic sites from two merge-gate cycles and a thrash escalation (esc-7376-2). Only A and M are selected, because a delete can yield only a Medium orphan row, which never reds the gate. Rename detection is off, because a renamed swept file moves its sites to a path with no baseline row (a High new-file verdict), so its new side must appear as an add. Edits to the scanner under `crates/reify-audit/src/` are not a trigger. The leaf leaves `REIFY_AUDIT_NO_COLD_BUILD` unset, so a stale binary rebuilds rather than skipping the ratchet.

Symbol: `scripts/reify_verify/selection.py::_pdiag_swept_path`, `scripts/reify_verify/selection.py::_branch_ratchet`
Guard: `tests/infra/test_verify_scope.sh` (PDIAG-DRIFT, B-PDIAG-mod, B-PDIAG-rename, B-PDIAG-del), `tests/infra/test_verify_selector_copies.py`

### The PDOCCOVER ratchet fires on any change to what it reads

Under `--scope branch`, `tests/infra/test_reify_audit_pdoccover.sh` is selected when the merge-base diff touches any input the PDOCCOVER scan reads: the MCP doc chunks, the compiler and stdlib sources it checks them against, and its baseline (task 7987). Every diff status counts, with rename detection off, because deleting or moving an input changes what the scan reads as much as editing it does. Scanner edits are not a trigger.

Symbol: `scripts/reify_verify/selection.py::_pdoccover_input_path`
Guard: `tests/infra/test_verify_scope.sh` (PDOCCOVER-DRIFT, B-PDOCCOVER-del-chunk, B-PDOCCOVER-del-oracle, B-PDOCCOVER-del-baseline, B-PDOCCOVER-rename-out)

### Whole-tree gates fire on any staged change

Under `--scope staged`, any staged change at all selects every whole-tree gate. Their verdict is a property of the whole tree, so no predicate over the staged set is sound. They otherwise ran only in the merge-tier pool, which a hook-gated commit on `main` never reaches: the hook runs with the task role, and a docs-only stage does not run the Rust family. That is a path asymmetry: a writer whose only landing path is that hook could commit content that passes its own gate and fails the whole-tree gate for everyone else. The ruling that every in-charter whole-tree gate gets this parity is `docs/legibility/landing-contract.md` §3 R3, and the leaf tuple is the one place a new gate is added. Residual: a staged run that fails wide (C5) carries no changed paths, so it selects none of these gates.

Symbol: `scripts/reify_verify/selection.py::_staged_whole_tree_gates`
Guard: `tests/infra/test_verify_scope.sh` (CT-CTRL-BRANCH, CANON-CTRL-BRANCH, CT-MERGE-SUPPRESSED, CANON-MERGE-SUPPRESSED)

### The cited-test-path gate takes no extension filter

`tests/infra/test_cited_test_paths_resolve.sh` checks that prose naming a `crates/<crate>/tests/**/*.rs` file names one that still resolves. It runs on any staged change, with **no extension filter**, unlike the PTODO trigger (task 7831). An unattended nightly commit landed a stale citation having passed its own hook, and every merge for the next 8 hours failed on it. Three independent reasons rule out a filter. The scan is extension-agnostic by construction (`cited_test_path_citations` in `tests/infra/cited-test-path-lib.sh`): stale citations have been measured across eight extensions, and there is no closed set to copy. The finding is a whole-tree join of citations against the tracked test index, so a commit that renames a test file reds the gate through files it never touched. And whether a file is text is already decided by the scan. The leaf is cheap: no cargo and no npm.

Symbol: `scripts/reify_verify/selection.py::CITED_TEST_PATH_LEAF`
Guard: `tests/infra/test_verify_scope.sh` (CT-1, CT-1-vacuity, CT-EXTLESS, CT-CORPUS-DRIFT)

### The canonical-config-path gate fires on any staged change

`tests/infra/test_orchestrator_config_canonical_path.sh` runs on any staged change (task 7797). Its verdict depends on the whole tracked tree and on whether `dark-factory-orchestrator.yaml` exists and parses, so a staged delete or a YAML-breaking edit of that file carries no legacy-name text for a predicate to see. The leaf is hermetic bash with no cargo and no npm, so always-on is affordable.

Symbol: `scripts/reify_verify/selection.py::CANONICAL_CONFIG_PATH_LEAF`
Guard: `tests/infra/test_verify_scope.sh` (CANON-1, CANON-1-vacuity, CANON-CONFIG, CANON-EXTLESS)

## Narrowing & gui reach

### Narrowing is eligible only off scope all, and every failure widens

A run may narrow its test, check and clippy passes to the affected-crate closure only when it runs the Rust family under `--scope branch`, or under `--scope staged` with `--narrow`. Scope all can never narrow (C1). The closure comes from one `affected_crates` call over every changed path. That call runs `cargo metadata --locked --offline`, so on the hook tier and under `--print-plan` it cannot rewrite `Cargo.lock` or reach the network. A stale lock or a cold registry cache fails fast to the `ALL` sentinel, which means the full workspace. That fail-wide costs one full-workspace verify and can never produce a false pass (C5), but it does not heal with time: the next real `cargo check` or `clippy` repopulates the cache. An empty closure licenses narrowing only when it was derived from this run's diff, never when it was not computed at all. `REIFY_AFFECTED_CRATES_OVERRIDE` substitutes for the derivation and never claims to be derived from the diff, so a whitespace-only override cannot read as "provably zero crates".

Symbol: `scripts/reify_verify/narrowing.py::narrow`
Guard: `tests/infra/test_verify_scope.sh` (C1-guard, B9-default, B9-narrowed), `tests/infra/test_verify_narrowing_selection.py`

### closure_reaches_reify_gui is the one answer to "is reify-gui affected?"

One predicate answers whether a run must treat reify-gui as affected. Two consumers read it: the gui-feature test pass and the vitest lane. Its arms have names, and citations use the names:

- MERGE-GATE: scope all → yes. The merge gate never narrows; that is a contract.
- FAIL-WIDE: the closure is unavailable → yes. That covers the `ALL` sentinel (a C4 global, a C5 metadata failure, an unmappable path), a malformed override (a token outside cargo's package-name grammar), and an empty closure this run did not derive.
- COMPUTED-EMPTY: the closure was derived from this diff and holds no crate → **no**. The question was answered, so reify-gui is provably unaffected (task 6268).
- MEMBERSHIP: otherwise → yes exactly when reify-gui is in the closure.

Membership uses the reverse-dependency closure, not a hand-listed trigger set, so a change to an indirect dependency cannot fall out of it. COMPUTED-EMPTY arises in practice from a `tests/infra`-only diff, which also sets the gui path signal, so it narrows the gui-feature pass away and keeps vitest. The exception is an inert file directly under `crates/` (a hypothetical `crates/README.md`; none exists today), which runs the Rust family without the gui signal; that is benign, because the same file one directory up runs no Rust at all. Role-specific skips belong to the consumer, not to this predicate.

Symbol: `scripts/reify_verify/narrowing.py::closure_reaches_reify_gui`
Guard: `tests/infra/test_verify_scope.sh` (GV-1, GV-2, GV-4, GV-4b, GV-5a, GV-5b, GV-7)

### Typecheck the frontend always; vitest must earn its run

Whenever the node lane runs, `npm run typecheck` runs, because the frontend consumes generated Rust→TS bindings and any Rust change can break typechecking. Vitest exercises frontend behaviour, so it runs only when the frontend could have changed (task 7427; contract C7). Three routes, any one sufficient: the gui path signal (a changed path a frontend consumer reads), the closure reaching reify-gui, or a request for named specs through `REIFY_GUI_RETRY_SPECS` (dark-factory's narrowed retry; a set value that this run cannot honour prints a warning). The only shape that skips vitest is a Rust-family branch or staged diff with a real closure that excludes reify-gui and no spec request. A frontend break outside that cone is caught at the merge gate, one gate late, never missed.

Symbol: `scripts/reify_verify/narrowing.py::narrow`, `scripts/reify_verify/narrowing.py::Narrowing.run_gui_vitest`
Guard: `tests/infra/test_verify_scope.sh` (GV-1, GV-3, GV-9)

### The narrowing header appends closure= and from_diff=

The plan header's narrowing line is `# narrowing — NARROW_ACTIVE=… affected=… closure=… from_diff=…`. New fields are appended, never inserted: `tests/infra/test_verify_scope.sh` matches the leading substrings `NARROW_ACTIVE=1 affected=…` and `NARROW_ACTIVE=0 affected=ALL`, and `tests/infra/plan_capture_lib.sh`'s `plan_narrow_active` matches `NARROW_ACTIVE=([0-9]+)`. All of them survive an append and none survives a reordering. It is a `#` comment line, so the plan's non-comment line count cannot see it. `from_diff=` makes the closure three-valued to a reader: `closure=` alone is empty both when a diff proved zero crates and when no closure was computed, and only the first licenses narrowing. Without it, an assertion of "no gui-feature pass" could be satisfied by an implementation that stopped computing the closure.

Symbol: `scripts/reify_verify/render.py::_header`
Guard: `tests/infra/test_verify_scope.sh`, `tests/infra/test_plan_capture_lib.sh`
