# Verify pipeline — design rationale

This note explains **why** the verify planner behaves as it does. The planner is the `scripts/reify_verify` package, which the `scripts/verify.sh` shim execs through `scripts/verify.py`. Each section states one rule, says why it holds, and points at the Python symbol that implements it. A `Guard:` line names the test that enforces the rule, where one exists.

**Provenance.** These sections home the comment blocks that ζ classified as persistent rationale when it replaced the bash body with the Python planner, in commit 1102de0467 (`task/9112`, "feat: scripts/verify.sh becomes the two-line exec shim (#9112 step-8, S18 ζ)"). The pre-cutover text is readable with `git show 1102de0467^:scripts/verify.sh`. Each rule here was re-derived against the current Python code. Where a bash comment had gone stale, the section describes what the code does now.

**Pointers** take the form `scripts/reify_verify/<module>.py::<symbol>`, with `Class.member` for a property or method. Cite by symbol, never by line.

**Where the rest lives.** Knob names, parsers, defaults and the admission-gate tables are in `docs/notes/verify-pipeline-knobs.md`; this note names a knob and points there. The scope contracts (C1–C7) are defined in `docs/prds/verify-scope-contract.md`; this note cites them by name.

## Entry point & contracts

### One entry point, its contracts and its outer walls

**One entry point.** dark-factory's verify commands (`test_command`, `lint_command` in `dark-factory-orchestrator.yaml`) and the main-branch git gate (`hooks/project-checks`, `hooks/pre-merge-commit`) all run `scripts/verify.sh`. The orchestrator gate and the hook gate are therefore one program and cannot drift apart.

**Scope contracts, by name.** `--scope all` is the full workspace with no narrowing (C1). A role whose policy sets `force_scope_all` (merge, background) turns any `staged` or `branch` request into `all` (C2), except a `branch` request carrying `--narrow-merge-gate`, C2's one sanctioned exception (`docs/prds/verify-scope-contract.md` §C2); a merge in progress (`MERGE_HEAD` present) forces `all` the same way. A `branch` request whose `git merge-base main HEAD` cannot be resolved fails wide to `all` rather than guessing a narrower set (C5). Each forced widening prints a notice naming its cause, so a log shows why a narrow request ran wide. The profile has the same shape on its own axis: a role whose policy sets `force_profile_both` (merge) widens a narrower `--profile` to `both` (`policy.resolve_profile`), with the JSON plan header's `profile_widened` and, for an action that runs tests (`test`, `all`), a notice; `lint` and `typecheck` ignore `--profile`, so they announce no widening.

**`--print-plan` is a faithful oracle.** `--print-plan` and a real run build the plan through the same call, and only the last step differs: render the steps, or run them. A printed plan is therefore what a run would execute, and a test can assert a plan's shape without running cargo. Planning-time probes still run under `--print-plan` (the nextest availability probe, for one), because the plan they shape must match what a run would get.

**`--confirm-failed` owns its whole output.** Its merged stdout and stderr are a wire contract, one confirmed-failing test id per line, so it bypasses the plan executor. See the `--confirm-failed` part below.

**The background role.** `DF_VERIFY_ROLE=background` is the role of dark-factory's review checkpoint Phase 1 (`review_phase1.py::run_phase1`), its one remaining caller, which verifies a throwaway worktree pinned at one commit (dark-factory task 11085). It was built for the main-tip integrity sweep (task 5210), which dark-factory task 12492 removed. It has merge-level completeness: `--profile both` by default, `--scope` forced to `all`, and the wholesale infra pool. It runs at idle priority. Unlike merge it is not admission-exempt, and it draws on the task jobserver pool, so it competes with task lanes and never takes the merge fast lane. It runs its release pass straight after the static gates ("A background run takes its release pass first" below).

**Outer-wall derivations.** The values are in the knobs registry. The reasoning behind them is here, because the registry has no column for it:

- debug test pass, 60m: η/4521's worst observed completion (798.9 s) × 4.5, the house production-weighted margin;
- release test pass, 90m: a cold sccache relink of the native kernels (OCCT, OpenVDB, gmsh, manifold) runs under a separate sccache profile from debug, and pushed the combined release build and execution past the 60m debug budget (task 5382, esc-5370-2);
- merge-path release pre-builds, 45m: the cold duration has never been measured. The only datum is a lower bound: a fixed 10m wall SIGTERM'd `reify-cli` mid-compile on a cold merge lane with no failing assertion (esc-5382-1). 45m is that 10m × 4.5. A margin on a truncation point carries less assurance than one on an observed completion, so if a pre-build is ever cut at 45m, **measure the real duration and re-derive; never multiply again**. The pre-builds take this budget from the release test pass, which then inherits a warm native cone, so the two budgets are not additive;
- gui-feature test pass, 45m: a cold `--features gui` build (tauri, webkit2gtk, OCCT link) measured 20m42s; a warm re-run took 137 s, of which nextest execution over 906 tests was 59 s. It is a separate knob from the clippy wall because it budgets build plus execution, where the two clippy passes compile and execute nothing.

The merge role's outer wall, which must not preempt these inner walls, is `merge_verify_cold_command_timeout_secs` in `dark-factory-orchestrator.yaml`; that key's comment block is the single source for the relationship.

Symbol: `scripts/reify_verify/cli.py::USAGE`, `scripts/reify_verify/cli.py::parse_invocation`, `scripts/reify_verify/scope.py::resolve_scope`, `scripts/reify_verify/policy.py::ROLE_TABLE`
Guard: `tests/infra/test_verify_policy.py` (`TestUsage`, `TestForcedScopeInTreeUnderTestClone`), `tests/infra/test_verify_role_policy.py` (`TestMergeOuterWall`)

## Admission

### compile_gate is a thin cpu_admit call with a higher threshold and no window

`compile_gate` resolves the `REIFY_COMPILE_GATE_*` knobs and makes one `cpu_admit admit` call. Unlike `psi_gate` it has no spacing window and no dispatch file: compiles already run concurrently under the jobserver, which owns their throttling. A role the role table marks `admission_exempt` (merge) passes straight through. Its threshold, its two PSI dimensions and their reasoning are in the knobs doc § "The three verify-pipeline admission controls" (the `compile_gate()` bullet).

Symbol: `scripts/reify_verify/admission.py::_compile_gate`
Guard: `tests/infra/test_verify_plan_structure.py` (`TestAdmissionGatesPerRole`)

### compile_gate holds until pressure drops, inside clock-stop scope, and never exits 75

`compile_gate` sets cpu_admit's clock reason, so it holds until pressure drops rather than admitting on a timeout, and it never exits 75: it can delay a compile but never requeue a task (task 4920). A contended wait reuses `psi_gate`'s `reason=psi_pressure` clock-stop token, so dark-factory's marker-based parser needed no change to bring compile_gate into clock-stop scope. The markers, the indefinite hold under saturation and why the memory ceiling is the likelier trigger are in the knobs doc § "The three verify-pipeline admission controls" (the `compile_gate()` bullet) and § "Exit-75 premise correction & clock-stop seam".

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

A rename is a removal plus an addition, and every planner stage counts both paths. A staged or branch diff is read twice: once for the changed paths, which hold only a rename's destination, and once more, with explicit `-M`, for the source of each rename, `.task/` sources dropped. `ChangedSet.touched_paths` is the two lists together, and the `ScopeDecision` carries that set to the later stages. Classification, every path-keyed infra selector and the affected-crate closure read both paths. Without the source, `git mv <coupled>.ri <new>.ri` presents a fresh basename, classifies as needing no heavy checks, and breaks the compiled test that opens the old path, on a hook-gated docs commit on `main` that has no later gate (task 5536); `git mv` of a doc that keys an infra-map row selects none of its leaves, and a crate source moved into `docs/` plans no Rust (task 6077). The sources are not filtered by path, so a newly coupled path needs no second registration here. Explicit `-M` makes the result independent of the ambient `diff.renames` config. A failure of either diff fails wide to scope all (C5); an empty rename list is the normal case.

Symbol: `scripts/reify_verify/scope.py::gather_changed`, `scripts/reify_verify/scope.py::ChangedSet.touched_paths`
Guard: `tests/infra/test_verify_scope.sh` (PG-RENAME, PG-RENAME-b, GEC-RENAME), `tests/infra/test_verify_scope_record.py`, `tests/infra/test_verify_narrowing_selection.py`, `tests/infra/test_verify_scope_gui_vitest.sh` (GV-FAILWIDE-1, GV-FAILWIDE-2)

### A prd-gate fixture runs heavy checks only when something reads it

A changed `tests/prd-gate/fixtures/*.ri` runs every check family when a compiled Rust test names it, the gui family when the vitest ledger pins it, and nothing otherwise. This keeps the `/prd` one-commit landing on `main` (PRD, capability manifest and its fixtures, through the pre-commit hook's `--scope staged`) a seconds-long hook instead of a full workspace run. Adding a fixture is safe because nothing globs the directory: Rust tests name fixtures one leaf at a time. Both coupled sets are now **derived** from the tree, not hand-listed: the Rust set from tracked `*.rs` lines naming a fixture (minus lines carrying the reviewed `pg-drift:allow` marker), and the gui set from `gui/src/__tests__/reifyGrammarCorpus.expected-clean.json`. Under `--scope staged` both are read from the index, which is what the commit holds. A failed derivation counts every fixture as coupled (C5). The merge gate still runs `--scope all` (C2). The no-directory-glob premise is itself tested, and an uncoupled fixture that trips the PTODO ratchet is caught on this path by the cheap PTODO gate (Infra selection, below).

Symbol: `scripts/reify_verify/scope.py::_fixture_signals`, `scripts/reify_verify/scope.py::derive_fixture_coupling`
Guard: `tests/infra/test_verify_scope.sh` (PG-1, PG-1b, PG-2, PG-3, PG-4, PG-5, PG-DRIFT-LEDGER, PG-DRIFT-DIR), `tests/infra/test_verify_scope_gui_vitest.sh` (GV-6)

### docs/gui-event-channels.md earns the gui family ahead of the docs catch-all

This one doc runs the gui family even though it sits under `docs/`, because two automated consumers read it directly: `scripts/check_event_inventory.sh` (the channel-name column) and `gui/src/__tests__/eventChannelConsumerCoverage.test.ts` (the consumer column, gated on the gui family) (task 6281). An in-place edit does not need the Rust family: `scripts/verify-pipeline-infra-tests.txt` maps the path to `tests/infra/test_check_event_inventory.sh`, which runs on any task-tier test run whose diff changes the doc, and is stronger than the lint-side inventory check the Rust family would add. Running the Rust family here would turn a docs-only hook commit into the full workspace gate for coverage it already has. A **rename** of the doc is the exception: besides the mapped test, which a rename selects through the old path, it forces the Rust family, whose lint-side inventory check fails when the doc is missing. The carve-out covers that exact path, not the per-channel pages under `docs/gui-event-channels/`, which neither consumer reads.

Symbol: `scripts/reify_verify/scope.py::_classify`, `scripts/reify_verify/scope.py::GUI_EVENT_CHANNELS`
Guard: `tests/infra/test_verify_scope.sh` (GEC-pos, GEC-neg, GEC-neg2, GEC-RENAME)

### A corpus leaf runs every family, and each one is earned

A changed `examples/*.ri` (nested directories included) runs the rust, gui and OCCT-gate families. Each is earned by a named consumer, not by fall-through caution (task 7427). Rust: the corpus gates are compiled test targets that open these leaves by path. Gui: `gui/src/__tests__/reifyGrammarCorpusLedger.test.ts` walks `examples/` recursively. OCCT gate: reify-eval and reify-cli, which read the corpus, are both in `scripts/occt-touching-crates.txt`. The planner reaches this result through `_classify`'s final arm, and the leaf seeds the crates that declare `corpus_reader` (`docs/prds/verify-scope-contract.md` §3, "Crate scope classes") for narrowing, so a narrowed run tests the crates that read the corpus.

Symbol: `scripts/reify_verify/scope.py::_classify`
Guard: `tests/infra/test_verify_scope.sh` (EX-1, EX-1n), `tests/infra/test_verify_scope_gui_vitest.sh` (GV-8)

## Infra selection

### Changed artifacts select their infra tests through one map

On a task-tier run, each changed path is looked up in `scripts/verify-pipeline-infra-tests.txt`, and every row whose artifact matches adds its test glob to the selective-infra leaves (task 4523). A glob, not a name list, so a new `test_verify_*.sh` guard is covered without a map edit. Scope all carries no changed paths, so it selects nothing here; the merge and background roles run the wholesale infra pool instead, so each infra test runs once per gate. A map that is absent selects nothing, which keeps fixtures that omit it working.

Symbol: `scripts/reify_verify/selection.py::select_infra`
Guard: `tests/infra/test_verify_scope_infra_map.sh` (VS-pos, VS-neg, VS-incl, VS-coverage), `tests/infra/test_verify_scope.sh` (DS-pos, DS-neg)

### The harness-layout member fires on a branch that grows a harness

`tests/infra/test_harness_layout.sh` is selected by two triggers besides its infra-map rows, neither of them one artifact. Under `--scope branch`, a merge-base diff that adds or modifies a `crates/<c>/tests/harness_*.rs` root or a file under a `harness_*/` unit directory, or adds a top-level standalone `crates/<c>/tests/*.rs`, of a consolidatable crate selects it (introduced by task 5328 for the since-deleted kLOC guard, and moved to this member by #9405). Roots and unit files accept A and M: an edit there can break a unit's registration, membership or a selector naming it, and a modified root is the only trace a rename-based consolidation leaves, since the diff filter drops R entries. A standalone file accepts only A, because re-accretion is an add by construction and an edit to a grandfathered file carries no signal. Under any scope, any changed `Cargo.toml` selects it too, whatever the crate declares: the manifest holds the `[[test]]` entries, `autotests` and `harness_consolidatable`, and the member checks that the last two agree. An edit that breaks the agreement can be the one that takes the crate out of the consolidatable set, so this trigger does not ask for the set. Both triggers select the same one leaf. The test-unit trigger's crate set is the crates that declare `harness_consolidatable`, read through `tests/infra/harness-layout-lib.sh`, so no infra-map row restates it. The cap and membership rules are not this member's: they are the merge gate's `check-dep-info` step (below). The test-unit trigger is branch scope only: an introducer sees the violation on their own lane in seconds instead of at the merge gate, which stays the wholesale authority, so a miss here costs latency, never coverage.

Symbol: `scripts/reify_verify/selection.py::_harness_layout_triggers`
Guard: `tests/infra/test_verify_scope_branch.sh` (B-LAYOUT, B-LAYOUT-rename, B-LAYOUT-merge), `tests/infra/test_verify_narrowing_selection.py` (the test-unit and manifest scenarios)

### The cheap PTODO ratchet runs on the staged hook path

Under `--scope staged`, a staged path with a swept extension selects `tests/infra/test_reify_audit_ptodo.sh`, with `REIFY_PTODO_RATCHET_REQUIRED=1` (task 6817). `hooks/project-checks` is the only production caller of `--scope staged`, and a hook-gated commit on `main` is the one landing path with no later gate. The ratchet had moved to the merge-tier pool only, so a docs landing carrying an uncoupled prd-gate fixture got neither; a phantom-tracking marker reached `main` that way and reddened every task's post-merge verify. Keying on the whole swept-extension set closes the same-class holes (`docs/**/*.ri`, `gui/**/*.{ts,tsx,js}`) in one rule. The leaf requires its ratchet, so a stale `reify-audit` whose rebuild fails refuses instead of skipping the fingerprint ratchet; it also leaves `REIFY_AUDIT_NO_COLD_BUILD` unset, so a stale binary rebuilds inside the leaf's wall. Not extended to `--scope branch`, where the merge gate already provides the signal. Not armed at the merge tier either: there the ratchet runs in the run_all pool under `REIFY_AUDIT_NO_COLD_BUILD=1`, where a stale binary can still skip it.

Symbol: `scripts/reify_verify/selection.py::_ptodo`
Guard: `tests/infra/test_verify_scope.sh` (PT-1, PT-1-vacuity, PT-CTRL-BRANCH, PT-RATCHET-REQ), `tests/infra/test_verify_scope_narrowing.sh` (PT-CTRL-MERGE)

### reify-audit and selection read the ratchets' scope from one file

What the PTODO, PDIAG, PDOCCOVER and PDROP ratchets read is declared once, in `crates/reify-audit/scope-predicates.toml` (task 9314). reify-audit embeds the file (`crates/reify-audit/src/scope_predicates.rs`) and selection reads it from the tree, so one edit there moves both what a ratchet sweeps and what selects it. The file states data only; its header gives the grammar. Two readers still interpret that grammar, so every path rule lists example paths inside and outside it, and each reader refuses a file whose examples it contradicts. Each reader's own tests also give it the same probes. An unreadable or invalid file fails wide, in contract C5's direction: every changed path counts as an input of all four ratchets, with one warning. The file is a declared planner input, so an edit of it takes the full gate, and the infra map runs all five ratchets on it (PVAC sweeps the same declaration scope and stdlib census).

Symbol: `scripts/reify_verify/auditscope.py::load`, `scripts/reify_verify/auditscope.py::parse`
Guard: `tests/infra/test_verify_audit_scope.py`, `crates/reify-audit/src/scope_predicates.rs` (its tests), `tests/infra/test_verify_scope.sh` (PT-CASE)

### The PDIAG ratchet fires on a branch that could move a count

Under `--scope branch`, `tests/infra/test_reify_audit_pdiag.sh` is selected when the merge-base diff adds or modifies a file the PDIAG scan counts, or the baseline `crates/reify-audit/pdiag-baseline.txt` itself (task 7691). The ratchet had run only in the merge-tier pool, and task 7376 learned of two code-less diagnostic sites from two merge-gate cycles and a thrash escalation (esc-7376-2). Only A and M are selected, because a delete can yield only a Medium orphan row, which never reds the gate. Rename detection is off, because a renamed swept file moves its sites to a path with no baseline row (a High new-file verdict), so its new side must appear as an add. Edits to the scanner under `crates/reify-audit/src/` are not a trigger. The leaf leaves `REIFY_AUDIT_NO_COLD_BUILD` unset, so a stale binary rebuilds rather than skipping the ratchet.

Symbol: `scripts/reify_verify/auditscope.py::AuditScopes.pdiag_input`, `scripts/reify_verify/selection.py::_branch_ratchet`
Guard: `tests/infra/test_verify_scope_branch.sh` (B-PDIAG-mod, B-PDIAG-rename, B-PDIAG-del), `tests/infra/test_verify_audit_scope.py`

### The PDOCCOVER ratchet fires on any change to what it reads

Under `--scope branch`, `tests/infra/test_reify_audit_pdoccover.sh` is selected when the merge-base diff touches any input the PDOCCOVER scan reads: the MCP doc chunks, the compiler and stdlib sources it checks them against, and its baseline (task 7987). Every diff status counts, with rename detection off, because deleting or moving an input changes what the scan reads as much as editing it does. Scanner edits are not a trigger.

Symbol: `scripts/reify_verify/auditscope.py::AuditScopes.pdoccover_input`
Guard: `tests/infra/test_verify_scope_branch.sh` (B-PDOCCOVER-del-chunk, B-PDOCCOVER-del-oracle, B-PDOCCOVER-del-baseline, B-PDOCCOVER-rename-out), `tests/infra/test_verify_audit_scope.py`

### The PDROP ratchet fires on any change to what it reads

Under `--scope branch`, `tests/infra/test_reify_audit_pdrop.sh` is selected when the merge-base diff touches any input the PDROP scan reads: a tracked stdlib `.ri` (the census, `crates/reify-compiler/stdlib/`), a production `.rs` in the declaration scope (`crates/<crate>/src/` outside `reify-audit` and the test paths), the ledger `crates/reify-audit/pdrop-baseline.txt`, or PDROP's own sources (task 13055). Every diff status counts, with rename detection off, because a delete reds the gate as surely as an edit: deleting a declaration leaves its trampoline undeclared (High), deleting a stdlib file stales its ledger rows, and deleting the ledger makes every undeclared target High. A rename out of an input set therefore selects through its delete side.

Unlike PDIAG and PDOCCOVER, PDROP's scanner sources are a trigger (`PDROP_SCANNER_PREFIXES`: `crates/reify-audit/src/pdrop*` and the `pdrop-baseline-gen` bin), pending #8180's one ruling on scanner edits for every reify-audit branch ratchet; the tuple is the one place that ruling edits. The shared modules PDROP reads (`stdlib_census.rs`, `declaration_scope.rs`, `const_literal.rs`, `source_shape.rs`) are not a trigger: PVAC and PDIAG read them too, so they belong to the same ruling. The census and the declaration scope are separate tables of the scope file, so a later PVAC selector can compose them. A narrow merge-gate delta holds only docs `.md` or `.rs` paths (the docs allowlist admits markdown alone, and the comments set vouches for `.rs` only; `docs/notes/narrow-merge-gate.md`), so there PDROP is selected only by a `.rs` path, which already plans the reify-audit pre-build; PDROP is not a Rust-comment reader. A data input (a stdlib `.ri`, the ledger) never reaches a narrow gate, so the leaf never builds reify-audit cold under one.

Symbol: `scripts/reify_verify/auditscope.py::AuditScopes.pdrop_input`, `scripts/reify_verify/selection.py::PDROP_SCANNER_PREFIXES`
Guard: `tests/infra/test_verify_scope_branch.sh` (B-PDROP-mod, B-PDROP-del-decl, B-PDROP-del-baseline, B-PDROP-rename-out, B-PDROP-scanner), `tests/infra/test_verify_audit_scope.py`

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

### The manifest-fixture-citation gate fires on a staged change, and on a branch that changes what it reads

`tests/infra/test_manifest_fixture_citations.sh` checks that every `.ri` fixture a capability manifest cites is a full path that resolves (task 6432; the rule is `tests/prd-gate/README.md` "Enforced citation grammar"). It runs on any staged change as a whole-tree gate. It also has a branch selector, because `hooks/pre-commit` runs `project-checks` only on `main`: without one, a task lane first meets this gate at merge. Under `--scope branch` it is selected when the merge-base diff touches a capability manifest or a `.ri` in a `fixtures/` directory, or deletes any `.ri`. Every diff status counts for the first two, with rename detection off, because adding or deleting a fixture changes the verdict without touching a manifest: an add can turn a manifest's bare name into a citation, and a delete leaves a full path dangling. Any deleted `.ri` counts because the checker ignores a bare name that a non-fixture `.ri` shares, so deleting that file makes the name a citation. Edits to the checker select the leaf through the infra map.

Symbol: `scripts/reify_verify/selection.py::MANIFEST_FIXTURE_CITATION_LEAF`, `scripts/reify_verify/selection.py::_feeds_manifest_citations`
Guard: `tests/infra/test_verify_narrowing_selection.py` (TestInfraSelectionMatchesPlanText), `tests/infra/test_verify_scope.sh` (Scenario 1, PG-1, PG-1b, PT-CTRL-DOCS, PT-CTRL-BRANCH)

### The lock-charter guard fires on a diff that adds a path its allowlist rejects

Under `--scope staged` and `--scope branch`, the paths the diff adds, with rename detection off so a renamed-to path counts as an add and minus those under `.task/` as the scope stage drops them, are read NUL-separated (`-z`, so git quotes no path) and passed to `scripts/lock-charter-guard.sh check` at plan time (task 9061). A rejected path selects `tests/infra/test_lock_charter_guard.sh`, with a warning naming the path and the allowlist. That test's live-corpus sweeps classify every tracked path against the same allowlist, so one add the allowlist lacks reds it for everyone: on 2026-10-15 a `.tsv` added by task 8662 kept `main` red until task 9058 extended the allowlist. Since task 9871 every merge runs the wholesale infra pool, so the live holes were task-verify latency and the staged hook path, which is the only gate for direct commits on `main` and for unattended writers. The guard decides selection and the test decides the verdict, so the allowlist keeps one home; an over-selection (a gitlink) costs one leaf run, never a false red. The guard classifies both vectors, extension (`_EXTS`) and whole basename (`_EXTLESS`), so the extensionless sweep (Cycle 9) shares the trigger. A diff that cannot be read, or a guard exit other than 0 or 1, selects the leaf (fail wide, C5), because nothing stands behind the staged path. That includes a run whose scope stage already failed wide, since such a decision keeps its requested mode and carries no paths. Running the guard makes it a `--print-gates` path, so the infra map carries a row from it back to `tests/infra/test_lock_charter_*.sh`.

Symbol: `scripts/reify_verify/selection.py::_lock_charter`
Guard: `tests/infra/test_verify_narrowing_selection.py` (TestInfraSelectionMatchesPlanText, TestLockCharterSelectionFollowsTheAllowlist)

## Narrowing & gui reach

### Narrowing is eligible only off scope all, and every failure widens

A run may narrow its test, check and clippy passes to the affected-crate closure only when it runs the Rust family under `--scope branch`, or under `--scope staged` with `--narrow`. Scope all can never narrow (C1). The closure comes from one `affected_crates` call over every changed path. That call runs `cargo metadata --locked --offline`, so on the hook tier and under `--print-plan` it cannot rewrite `Cargo.lock` or reach the network. A stale lock or a cold registry cache fails fast to the `ALL` sentinel, which means the full workspace. That fail-wide costs one full-workspace verify and can never produce a false pass (C5), but it does not heal with time: the next real `cargo check` or `clippy` repopulates the cache. An empty closure licenses narrowing only when it was derived from this run's diff, never when it was not computed at all. `REIFY_AFFECTED_CRATES_OVERRIDE` substitutes for the derivation and never claims to be derived from the diff, so a whitespace-only override cannot read as "provably zero crates".

Symbol: `scripts/reify_verify/narrowing.py::narrow`
Guard: `tests/infra/test_verify_scope_narrowing.sh` (C1-guard, B9-default, B9-narrowed), `tests/infra/test_verify_narrowing_selection.py`

### closure_reaches_reify_gui is the one answer to "is reify-gui affected?"

One predicate answers whether a run must treat reify-gui as affected. Two consumers read it: the gui-feature test pass and the vitest lane. Its arms have names, and citations use the names:

- MERGE-GATE: scope all → yes. The merge gate never narrows; that is a contract.
- FAIL-WIDE: the closure is unavailable → yes. That covers the `ALL` sentinel (a C4 global, a C5 metadata failure, an unmappable path), a malformed override (a token outside cargo's package-name grammar), and an empty closure this run did not derive.
- COMPUTED-EMPTY: the closure was derived from this diff and holds no crate → **no**. The question was answered, so reify-gui is provably unaffected (task 6268).
- MEMBERSHIP: otherwise → yes exactly when reify-gui is in the closure.

Membership uses the reverse-dependency closure, not a hand-listed trigger set, so a change to an indirect dependency cannot fall out of it. COMPUTED-EMPTY arises in practice from a `tests/infra`-only diff, which also sets the gui path signal, so it narrows the gui-feature pass away and keeps vitest. The exception is an inert file directly under `crates/` (a hypothetical `crates/README.md`; none exists today), which runs the Rust family without the gui signal; that is benign, because the same file one directory up runs no Rust at all. Role-specific skips belong to the consumer, not to this predicate.

Symbol: `scripts/reify_verify/narrowing.py::closure_reaches_reify_gui`
Guard: `tests/infra/test_verify_scope_gui_vitest.sh` (GV-1, GV-2, GV-4, GV-4b, GV-5a, GV-5b, GV-7)

### Typecheck the frontend always; vitest must earn its run

Whenever the node lane runs, `npm run typecheck` runs, because the frontend consumes generated Rust→TS bindings and any Rust change can break typechecking. Vitest exercises frontend behaviour, so it runs only when the frontend could have changed (task 7427; contract C7). Three routes, any one sufficient: the gui path signal (a changed path a frontend consumer reads), the closure reaching reify-gui, or a request for named specs through `REIFY_GUI_RETRY_SPECS` (dark-factory's narrowed retry; a set value that this run cannot honour prints a warning). The only shape that skips vitest is a Rust-family branch or staged diff with a real closure that excludes reify-gui and no spec request. A frontend break outside that cone is caught at the merge gate, one gate late, never missed. The gui/sidecar suite runs on the same condition as the gui suite, and always in full: the specs in `REIFY_GUI_RETRY_SPECS` are gui-relative, so they narrow the gui suite alone.

Symbol: `scripts/reify_verify/narrowing.py::narrow`, `scripts/reify_verify/narrowing.py::Narrowing.run_gui_vitest`
Guard: `tests/infra/test_verify_scope_gui_vitest.sh` (GV-1, GV-3, GV-9), `tests/infra/test_verify_plan_structure.py` (`TestGuiVitestArm`)

### The narrowing header appends closure= and from_diff=

The plan header's narrowing line is `# narrowing — NARROW_ACTIVE=… affected=… closure=… from_diff=…`. New fields are appended, never inserted. The `tests/infra/test_verify_scope*.sh` members read `NARROW_ACTIVE` and `affected` by name through `tests/infra/plan_capture_lib.sh`'s `plan_header_fields_are`, and its `plan_narrow_active` matches `NARROW_ACTIVE=([0-9]+)`; both survive an append. The affected and closure lists are comma-joined, so the header is one physical line however many crates the closure holds (PRD §2.4 defect 7, fixed by ρ #9115). That one line is a `#` comment line, so the plan's non-comment line count cannot see it. `from_diff=` makes the closure three-valued to a reader: `closure=` alone is empty both when a diff proved zero crates and when no closure was computed, and only the first licenses narrowing. Without it, an assertion of "no gui-feature pass" could be satisfied by an implementation that stopped computing the closure.

Symbol: `scripts/reify_verify/render.py::_header`
Guard: `tests/infra/test_verify_scope_branch.sh` (DEL-crate-branch, DEL-global-branch), `tests/infra/test_verify_scope_narrowing.sh`, `tests/infra/test_plan_capture_lib.sh`, `tests/infra/test_verify_plan_cases.py`, `tests/infra/test_verify_narrowing_selection.py`

## Test region

### The offline role's 13h test wall is whole-run headroom

Under `DF_VERIFY_ROLE=offline` both test passes default to a 13h wall instead of the debug and release knob defaults. The wall exists for **whole-run** headroom: the offline lane runs the heavy filterset, and its release pass is the only pass that also runs `--run-ignored all`, the convergence studies included. Recorded offline sub-runs reached 2625 s against the 5400 s base release wall, and heavy membership keeps growing. It says nothing about any single test. It no longer exists to make `.config/nextest.toml`'s heavy per-test ceiling reachable (re-justified by task 7552): since that ceiling was re-sized, the base walls already clear it by more than a pass takes to reach a test. An explicit valid knob value still wins verbatim; a malformed one falls back to 13h, never to the base default. Which wall binds which role, and how the per-test ceiling is derived, are normative in `docs/prds/offline-deep-test-lane.md` DA6.

Symbol: `scripts/reify_verify/policy.py::ROLE_TABLE`, `scripts/reify_verify/policy.py::test_wall`
Guard: `tests/infra/test_verify_offline_debug_profile.py`, `tests/infra/test_nextest_slow_priority.sh`

### Each test pass has its own outer wall

The debug, release and gui-feature passes each run under their own wall (task 5382 restored the debug/release split). A role's `test_wall_default` replaces the debug and release knobs' defaults, never an explicit value. The derivation of each value is in the header section above, and the values are in the knobs registry. The merge role's outer wall, which must not preempt these inner walls, is modelled in the comment block of `merge_verify_cold_command_timeout_secs` in `dark-factory-orchestrator.yaml`. Do not restate its arithmetic elsewhere: it has drifted once already. Background runs the heavy tests without the offline tier, because its 60m debug wall clears the per-test ceiling by more than the measured time that pass takes to reach a heavy test.

Symbol: `scripts/reify_verify/policy.py::test_wall`, `scripts/reify_verify/testregion.py::PassWalls`
Guard: `tests/infra/test_verify_timeout_knobs.sh` (D17, D17b, T1-T18-BG), `tests/infra/test_verify_role_policy.py` (`TestMergeOuterWall`)

### The release pass runs only the release-sensitive crates, unnarrowed

The release pass runs the crates that declare `release_sensitive` in their `Cargo.toml` in one nextest pass (task 4451). Only tests that depend on `debug_assertions` or overflow checks behave differently in release, and the debug pass already covers every other crate. The affected-crate narrowing is never applied to it: it is scoped by release sensitivity, a separate axis, and over-running the release-sensitive set on a narrow run is safe. The one sanctioned skip is the whole-pass profile-axis carve-out below, never crate-set narrowing. The offline role selects the whole workspace instead, because its positive heavy filter alone decides membership, so a heavy crate that stops declaring `release_sensitive` cannot silently shrink offline's coverage.

Symbol: `scripts/reify_verify/policy.py::ReleaseSelector`, `scripts/reify_verify/testregion.py::_profile_pass`
Guard: `tests/infra/test_verify_timeout_knobs.sh` (D11)

### The gui-feature pass runs the code no workspace pass reaches

reify-gui's `#[cfg(feature = "gui")]` code is reached by no workspace pass, since none builds with `--features gui`. Until this pass existed that code was only compile-checked, so a change that flipped a gui-gated arm compiled clean and passed every pass silently (task 5076; `docs/prds/compute-fea-hardening.md` A5). The pass runs `-p reify-gui --features gui` behind the gui crate's guard: `scripts/ensure-gui-sidecar-placeholder.sh` first, because the tauri build script panics without the sidecar binary. It runs inside the semaphore slot, because its tauri, webkit2gtk and OCCT link is exactly the RSS-heavy wave the slot bounds. It runs once per run, not once per profile, because features are not a profile axis. It names the plan's one nextest config file, so the OCCT test-group and pool caps apply. It carries no `-E` filter, which would narrow away the gui-gated tests it exists to run. It runs only when the closure reaches reify-gui, because its cold link costs about 20 minutes and no edit outside reify-gui's cone can regress it. The offline role skips it, since its plan runs only the heavy partition.

Symbol: `scripts/reify_verify/testregion.py::_gui_feature_pass`
Guard: `tests/infra/test_verify_gui_feature_test_pass.sh`, `tests/infra/test_verify_plan_model.py` (`TestPassInvariants`)

### A delta-clean merge may skip its release pass

With `REIFY_RELEASE_DELTA_SKIP=1`, a merge whose delta cannot change release behaviour replaces the release test pass with the marker `RELEASE-PASS: skipped (delta-clean)`. This is C2's profile-axis carve-out (`docs/prds/verify-scope-contract.md`): it never narrows the crate set. Only a role the role table marks eligible (merge) asks. The knob defaults off, and reify's `dark-factory-orchestrator.yaml` sets it to 1. Every widening path keeps the pass: an underivable merge delta, the `ALL` sentinel, an unreadable declared set, and a predicate that fails or never runs. Only the predicate's explicit "skippable" answer skips. Background never skips.

A release-only breakage from a delta-clean merge is not caught at the gate. The backstops Leo accepted on 2026-12-26 (esc-13097-1; full record in `docs/prds/merge-gate-riders.md` §5.4) are:

1. the next merge whose delta meets a crate that declares `release_sensitive`, which runs the release pass in full;
2. dark-factory's periodic review checkpoint (role=background), due every 40 landings; a full review is also due once 24 h have passed since the last full one and 20 landings have landed since it. It runs the release-sensitive set ahead of the node lane, the debug pass and the infra pool (next section), and its failures land in a review report, not a red-main alarm. No checkpoint run reached that set between 2026-12-01 and 2026-12-27; dark-factory task 11085 and #13144 restore it, as Leo ruled on 2026-12-27 (esc-13136-1; causes in §5.4);
3. the narrow merge gate's list (esc-11729-3; `docs/notes/narrow-merge-gate.md` "Backstops"): later code merges' full gates, dark-factory's reactive main-health probe, the weekly warm-verify shadow cold leg and the task-role verify.

Activation was first conditioned on the main-tip sweep, which Leo ruled off on 2026-11-29 and dark-factory task 12492 removed.

Symbol: `scripts/reify_verify/releasescope.py::decide_release_delta`
Guard: `tests/infra/test_verify_release_delta_skip.sh`, `tests/infra/test_verify_plan_structure.py` (`TestReleaseDeltaDerivation`)

### A background run takes its release pass first

A run of a role that fails fast stops at its first red step, so the plan's order decides what a red run still reports. A role with `release_first` set (background) runs its test region straight after the static gates, ahead of the node lane, the static infra checks, the release pre-builds and the infra pool, and inside the region it runs the release pass ahead of the debug pass. Every other role runs those checks before the region, and the debug pass first. The field moves steps; it adds and drops none.

The release-sensitive set is the one result a background run alone supplies: a delta-clean merge skipped it, while the merge gate already ran the debug pass and the pool. In the old order it was also the result most easily lost. Of the 89 red background test runs in the ledger from 2026-10-14 to 2026-12-29, the first red step was the infra pool in 62, the debug pass or its build in 17, the node lane in 9 and the release pass in 1 (task 13144).

The steps are reordered rather than made to defer their failures. Deferral would also reach the release pass after a red pool, but a run killed at dark-factory's 7200 s command timeout would still lose it, every red run would take longer, and a gate role would stop failing fast. The accepted cost is that a red release pass ends the run before the debug pass and the pool.

No pass of the region needs a step it overtakes, but only the release pass was measured: on 2026-12-29, run alone with no `node_modules` and no pre-built release binaries, it passed 13236 tests (the heavy set left out). For the debug and gui-feature passes, which move with it, the basis is a reading of the sources. No Rust test reads what the node lane writes, and the `gui` feature builds without `gui/dist` (`gui/src-tauri/Cargo.toml`, `embedded-frontend`). No test needs a pre-built release binary to pass, though one looks for it: in the debug pass, `the_real_fast_tier_has_no_unbaselined_parity_divergence` (`crates/reify-spec-conformance/tests/parity_gate.rs`) asks `scripts/reify-bin-freshness.sh` for a `reify` that `target/.reify-bin-sha` vouches for, and the `reify-cli` pre-build writes that stamp. With no such binary it records its cases as UNPROVABLE and passes. So a background run, whose pre-build now follows the region, cannot count on this test to compare the library with the binary; a merge run stamps the binary before its region. Today the test compares nothing in any role, because a vouched binary is not run until #12143 reads its diagnostics.

Symbol: `scripts/reify_verify/policy.py::pass_order`, `scripts/reify_verify/build.py::emitter_order`
Guard: `tests/infra/test_verify_release_first.py`

### A CLI --test-threads reaches only the nextest config generator

`scripts/gen-nextest-config.sh` is the one place the derived global test pool exists, so it is the one place that can refuse a `--test-threads` value that would raise that pool; nextest's CLI value outranks `--config-file` (task 6375). The value reaches the generator alone, as `REIFY_NEXTEST_CLI_TEST_THREADS` in that call's environment, and is never exported. An exported value would reach every infra suite verify runs, several of which drive the generator with a pool of their own and go red under an inherited value (measured). A refusal ends the run with the generator's diagnostic and a line naming the generator, so the log says who refused. `--print-plan` names a placeholder config and runs no generator.

Symbol: `scripts/reify_verify/nextest.py::generate_config`, `scripts/reify_verify/nextest.py::CLI_TEST_THREADS`
Guard: `tests/infra/test_verify_test_threads.sh`, `tests/infra/test_verify_plan_structure.py` (`TestNextestConfigRefusal`)

### A recording run never fails fast

A run that records a confirm manifest (the offline role) runs its passes with `--no-fail-fast`, and a pass's failure is deferred so the passes after it still run. The manifest feeds `--confirm-failed`, and it is sound only if it names **every** failing test. Under nextest's default fail-fast, the tests scheduled after the first failure are not run and are not even reported as skipped, so the recorded set would silently under-capture (task 7423; measured). The two facts are one invariant: the role table and the test runner both refuse a policy that records while failing fast. The gate roles (task, merge, background) keep failing fast, as a gate should.

Symbol: `scripts/reify_verify/policy.py::refuse_fail_fast_recording`, `scripts/reify_verify/nextest.py::TestRunner`
Guard: `tests/infra/test_verify_plan_model.py` (`TestRolePolicyInvariants`, `TestDeferredFailure`), `tests/infra/test_verify_confirm_failed.sh`

### A retry subset and the heavy filter compose in one -E

When a pass carries both a heavy-filter expression and a retry's exact ids, they render as one expression, `-E '(<heavy>) & (<ids>)'`. nextest **unions** several `-E` expressions, so a second `-E` would widen the pass instead of narrowing it. The intersection is sound: under heavy-exclude, attempt-0 never ran a heavy test, so no did-not-pass id can be heavy. `--run-ignored all` stays a separate flag outside the filterset. Without retry ids the heavy expression is rendered alone.

Symbol: `scripts/reify_verify/render.py::_filter_fragments`
Guard: `tests/infra/test_verify_retry_subset.sh`, `tests/infra/test_verify_plan_cases.py`

### The confirm-manifest write is fused into its pass

On a recording run, each nextest pass is wrapped so that `scripts/confirm-failed-manifest.sh record` runs inside the same command, straight after nextest, with nextest's exit code, and the wrapper then exits with that code. Two constraints force the fusion rather than a later step (task 7423). The write needs the pass's own exit code, which no later step can observe. And the JUnit report is shared: it resolves under the one declared nextest profile, so a `--profile both` run's two passes write the same file, and each pass must extract its ids before the next overwrites them. Which exit codes count as a usable report is decided once, in the recorder.

Symbol: `scripts/reify_verify/plan.py::ConfirmRecorded`, `scripts/reify_verify/render.py::_confirm_recorded`
Guard: `tests/infra/test_verify_executor_contract.py` (`TestConfirmRecording`), `tests/infra/test_verify_confirm_failed.sh`

### verify itself opens the test-unit cache's session, and hands it to the steps that run tests through it

Dark-factory's test-unit cache may start a verify inside a session: `DF_VERIFY_UNITS` and two more variables. Around each Rust pass, verify then asks `begin` which programs to build, tells `open` what was built, and lets `.cargo/run-with-occt.sh` start each test through the cache's client; on every way out it calls `close` once (task 12929; `docs/prds/v0_6/skip-unchanged-tests.md`). Two facts fix who does what. The cache's collector ends when no process of the session that made the first call is left, and the executor gives each rendered step a session of its own, so the calls are verify's own: `begin` and `open` are SENTINEL steps, and a program that `open` does not vouch for is built by running the pass's own build step again. And a verify nested in an infra member would close the outer session if it inherited it, so `STEP_DROPPED_ENV` keeps the variables from every step, and `TestUnits.step_env` gives them back only to the steps whose tests go through the cache: a pass's run step, and the steps that start infra scripts. No call can fail a run: one that fails, is late (`REIFY_TEST_UNITS_CALL_SECS`) or answers something unknown prints one line, and everything is built and run. The one exception is no call's: when a program left out has to be built after all and the pass's files cannot be put back for it (a full disk), the open step fails, since the run would go without tests nobody vouched for. What may differ between two runs of a test is `verify-units.toml`'s to say.

The steps that start infra scripts are the static checks, the selected leaf loops and `run_all.sh` (task 12931). `scripts/run-test-unit.sh` stands in front of each script they start: it execs the cache's client when the step was handed the session, fail-open, keeps every host-exclusive script away from it, and removes the session's variables before the script starts. The plan is the same with and without a session, so a leaf and a static check always show that script. An infra step can come before every Rust pass, and its `run` calls would then be the first, which would end the collector with the step. So before the first such step `step_env` opens the session with a `begin` whose document names no program, unless a pass's own call has succeeded. When that fails, one line says so, and the scripts run without the cache, with `run_all.sh`'s content skip as before. While the class `infra` is on, that content skip stands down (`run_all_content_skip_lib.sh::_ra_skip_stood_down`).

`close` is made once, when every test has ended, and where depends on how the run ends. A run that executed every step closes right after the last one, because the attestation that follows needs the session's report. That close is outside the cleanup on purpose: it may take minutes (`REIFY_TEST_UNITS_CLOSE_SECS`) and dark-factory's process-group kill follows TERM with KILL within seconds, so a signal has to be able to interrupt it and get the run's records written (task 12930). The price is that a TERM during it ends a run whose steps all passed with 143. On every other way out the cleanup closes, after the teardown, since the node lane may still be running: a failed or refused run before its records, which then hold the session's counts, and a signalled one after them, for the same reason as above.

Once closed, the session's `report.json` is read once, by `unitdocuments.read_session_counts`, and every output takes its numbers from there, never from what the client printed: one line per class on stderr (`verify.sh: test-unit cache: rust: <n> tests replayed, <n> would have replayed but ran, <n> others ran, <n> programs not built`), the ledger's `steps[].test_units` (`docs/notes/verify-instrumentation-ledger.md`) and the attestation. The reader checks the schema's name, `complete` and the fields it uses, and ignores the rest, because dark-factory changes the others without changing that name. Its left-out programs must be the ones `open` vouched for, with the same tests; a report that says otherwise is not counted, since an attestation built on it could understate what was selected. Without counts the run goes on, with one line saying why.

Symbol: `scripts/reify_verify/testunits.py::TestUnits`, `scripts/reify_verify/testunits.py::infra_scripts`, `scripts/run-test-unit.sh`, `tests/infra/run_all.sh::_ra_spawn_member`, `scripts/reify_verify/unitdocuments.py::read_session_counts`, `scripts/reify_verify/execute.py::_run_plan`, `scripts/reify_verify/execute.py::RunState.clean_up`, `scripts/reify_verify/plan.py::pass_build`
Guard: `tests/infra/test_verify_test_units.py`, `tests/infra/test_verify_unit_documents.py`, `tests/infra/test_run_with_occt_units.py`, `tests/infra/test_run_test_unit.py`, `tests/infra/test_run_all_test_units.py`, `tests/infra/test_verify_units_policy.py`

### The gui vitest step records its failures as they happen

On a recording run (the offline role), the gui project is wrapped as the nextest passes are: the gui vitest reporter streams one JSON event line per hook (run start, module start and end, test start and end, run end) to an event file, and after the project `scripts/vitest-confirm-record.py` reduces that stream, with the project's exit code, to the gui record (task 12227). The reporter appends per event, synchronously, because the class this exists for ends in a wall kill: GNU `timeout` TERMs the whole process group, so vitest never reaches its run end, and a writer at run end would record nothing in exactly the timeout case. What is on disk by then names every test that already failed (a 15000 ms test timeout comes long before the step's wall) and every test or module still in flight. Only something running after the step sees its exit code, so the record is written there. The gui step makes one vitest run; if a stream ever holds more, the last one wins. An exit of 0 records nothing. A non-zero exit with no ids (npm ci or typecheck failed, or a kill before vitest started a module) is still a named failure: the record carries the step's exit, and the confirm refuses it by name rather than answering "nothing failed". A stream the recorder cannot parse is recorded the same way, as the step's exit with no ids. Before the project runs, the step removes the old record and empties the stream, so a record found afterwards is this step's own, never an earlier run's on the same tree, and a stream left with no record beside it marks a step that ended unrecorded (its recorder failed, or a kill ended the step before the recorder ran), which the confirm also refuses by name. Every other role's plan is unchanged.

Symbol: `gui/vitest-confirm-failed-reporter.ts`, `scripts/reify_verify/vitestrecord.py::reduce`, `scripts/reify_verify/plan.py::VitestRecorded`
Guard: `tests/infra/test_vitest_confirm_record.py`, `tests/infra/test_verify_offline_gui_confirm.py` (`TestTheGuiStepRecordsItsFailures`), `gui/src/__tests__/vitestConfirmFailedReporter.test.ts`

## Merge retry

### reify ships the failed-only retry primitive; dark-factory owns the subset

A merge-gate retry can re-run only the tests attempt-0 did not pass, against the warm `_merge-verify` `target/`, instead of a full recompile and a full test run (task 5287; `docs/prds/verify-retry-failed-only.md`). reify ships the **primitive**: an exact-match `test(=<id>)` filterset (never a substring, so the subset cannot pull in an unintended test), a tree-OID guard, a loud full fallback, and a subset-size ceiling. dark-factory owns the **content**: the exact-id filter files and the retry environment. The retry narrows only when the attempt-0 sidecar's `tree_oid` equals the tree dark-factory retries, so the warm `target/` is the one that tree built. The sidecar's `profiles` records what attempt-0 planned, not what ran, so dark-factory must give every profile its own filter file or retry in full. With every retry knob unset, the plan is unchanged.

Symbol: `scripts/reify_verify/retry.py::eligibility`, `scripts/reify_verify/retry.py::read_sidecar_tree_oid`
Guard: `tests/infra/test_verify_retry_subset.sh`

### Attempt-0 stamps the tree target/ was built from, before every test step

A full merge gate (not a failed-only retry) writes the attempt sidecar, `{tree_oid, profiles, timestamp}`, as the first step of the test region. That comes after the lint wave, the node lane and the infra pool, so `target/` is already built from this tree, and before the psi gate, the compile gate and every nextest pass, so the pin survives a red test step as well as a green attempt-0 (task 5548). A red lint or pool step ends the run before the stamp, so such an attempt-0 is not retry-eligible. The schema is the PRD's verbatim, and dark-factory's fixtures pin its bytes. The stamp tolerates a git or write failure, lives under `target/` so it survives a warm-lane reseed, and is never rewritten by a retry.

Symbol: `scripts/reify_verify/testregion.py::_attempt_stamp`, `scripts/reify_verify/plan.py::AttemptStamp`
Guard: `tests/infra/test_verify_retry_subset.sh`, `tests/infra/test_verify_retry_failed_only.sh`

### Without nextest, an eligible retry says it runs in full

The cargo-test fallback has no `-E` filterset, so an eligible retry cannot narrow there. Each of its passes runs in full and prints `retry refused: no nextest — …`. Every other refusal (tree drift, no subset, subset too large) is loud too, and this path must not be the one silent exception. In practice it is unreachable on a merge host, since the nextest probe refuses rather than falling back while cargo-nextest is installed.

Symbol: `scripts/reify_verify/retry.py::NO_NEXTEST_REFUSAL`, `scripts/reify_verify/testregion.py::_narrow`
Guard: `tests/infra/test_verify_retry_subset.sh`

### The honest marker announces a retry that really narrowed

A failed-only retry in which at least one suite really narrowed prints `@@REIFY_RETRY_SCOPE=failed_only@@ nextest_debug=… nextest_release=… run_all=… gui=…` on stdout, before the plan header (task 5290, INV-6). It is part of the plan, built at planning time, never an executed step, so it appears identically under `--print-plan` and in a real run. Each count is the subset size applied at the one place that suite narrows. The marker is absent on a non-retry and on every full-fallback path, unless run_all or the gui specs narrowed, so dark-factory can tell a real subset gate from a full re-verify.

Symbol: `scripts/reify_verify/retry.py::marker`, `scripts/reify_verify/plan.py::RetryMarker`
Guard: `tests/infra/test_verify_retry_failed_only.sh`

### The marker's run_all count comes from run_all.sh itself

The marker's `run_all=` is the number of `REIFY_RUN_ALL_MEMBER_SUBSET` members that `tests/infra/run_all.sh` actually matches, from its own count-only probe, not a word count of the supplied list (task 5373). run_all.sh owns the member-skip predicate: a member renamed or deleted since attempt-0 is warned about and dropped there, and a word count would still count it. The word count survives only as a fallback for when the script or its count is missing.

Symbol: `scripts/reify_verify/retry.py::_run_all_subset_size`
Guard: `tests/infra/test_verify_retry_failed_only.sh`

## --confirm-failed

### --confirm-failed answers one question on a merged stream

`--confirm-failed` answers: of the tests a recording run saw fail on **this** tree, which still fail? dark-factory's offline lane spawns it with stdout and stderr merged and reads every non-blank line as a confirmed-failing test id, so any stray diagnostic would become a fabricated test name it files a fix task against. The runner therefore bypasses the plan executor, which echoes every step. For each profile with a recorded manifest, it plans that profile's own test run, steered to exactly the recorded ids by the same retry inputs dark-factory's merge retry supplies, and runs only the cargo steps of its test region. So the exact-id filterset, its intersection with the heavy filter and the size ceiling all come from the one construction site. Running the whole gate instead would cost minutes of npm and infra work that confirms nothing, and an unrelated failure before the test region would leave no report. The answer is the sorted ids, a debug id carrying ` (debug profile)`, with exit 100; nothing with exit 0; or one `verify.sh: ERROR — confirm refused: …` line on stderr, which the consumer discards, with exit 64. Empty output deliberately means both "nothing was recorded" and "nothing still fails". Design: `docs/prds/verify-confirm-failed-self-discovery.md`.

Symbol: `scripts/reify_verify/confirm.py::run`
Guard: `tests/infra/test_verify_confirm_failed.sh`, `tests/infra/test_verify_executor_contract.py` (`TestConfirmPurity`)

### The private log takes fds 1 and 2 before anything else runs

The confirm runner makes stdout and stderr a private log (by default under `target/`) before it resolves anything but the log's own path, and every child it starts writes there; only the answer reaches the caller, through the descriptors saved first. Dispatch routes a `--confirm-failed` invocation to this runner before any planning starts. Many diagnostics fire early in an ordinary run (priority-tool warnings, forced-scope notices, the retry pipeline's refusal lines), and any of them on the merged stream would become a bogus test id. Redirecting once, first, makes stream purity structural: it does not depend on having listed every diagnostic verify can print, now or later.

Symbol: `scripts/reify_verify/confirm.py::_private_log`
Guard: `tests/infra/test_verify_executor_contract.py` (`TestConfirmPurity`)

### Four artifacts carry the answer between recording and confirming

A recording run leaves four artifacts, all under `target/` and each redirectable for hermetic tests. The **manifest** (per profile) holds the failing bare test ids; the recorder writes it inside each pass, and `--confirm-failed` reads it as the subset to re-run. An empty manifest means "recorded, zero failures"; an absent one means "never recorded". The **sidecar** (per profile) holds the tree OID the manifest was recorded against, in the attempt-0 stamp's `{tree_oid, profiles, timestamp}` shape, so one reader covers both. The **JUnit report** is where nextest writes results; it is not per profile, which is why the manifest write is fused into each pass. The **gui record** holds the gui vitest step's failed and unfinished tests (or whole modules), its exit and the tree it ran on, in one tree-pinned JSON file beside the manifests; it is the gui step's own, never a nextest manifest, since a vitest id handed to nextest would match nothing and read as cleared. These paths are distinct from the merge attempt sidecar, which the offline role never writes. Manifest and sidecar are per profile because a `--profile both` run records two independent failed sets. The paths are in the knobs registry.

Symbol: `scripts/reify_verify/nextest.py::ConfirmPaths`, `scripts/reify_verify/nextest.py::ConfirmRecording`, `scripts/reify_verify/vitestrecord.py::GuiRecord`
Guard: `tests/infra/test_verify_executor_contract.py` (`TestConfirmRecording`), `tests/infra/test_verify_offline_debug_profile.py`

### Refuse on tree drift; never skip

A profile whose sidecar does not pin HEAD's tree is **refused**, never skipped. A skip would print nothing, and empty output is the wire encoding of "confirmed clean", so a skip would report a clean tree that was never examined. A missing or unreadable JUnit report after the subset pass is refused for the same reason. A refusal names both trees, because naming one tells an operator that something drifted but not from what. If another profile confirmed ids, those ids are the answer and the refusal goes to the log alone; only when no profile confirmed an id is the first refusal the answer (exit 64, one `ERROR` line). Accepted limitation: dark-factory discards that line, so on the wire "cannot confirm" and "confirmed clean" still collapse to the same empty observation. Making them distinguishable needs a dark-factory-side change.

Symbol: `scripts/reify_verify/confirm.py::_confirm_profile`
Guard: `tests/infra/test_verify_confirm_failed.sh`

### The gui leg reruns recorded modules and matches on (module, test)

The gui record is the confirm's third leg, beside the two profiles. It reruns by **module**: it plans the role's test run in print mode with `REIFY_GUI_RETRY_SPECS` set to the recorded modules, the merge retry's existing gui-subset input, already validated by the planner (a rejected list falls back to the full suite, which only widens the rerun). It runs only that plan's recorded gui step, so the gui suite has one definition of how it is invoked, and points the step's record and event stream at scratch paths beside the confirm report, so the rerun never overwrites the detect run's record and shrinks what a later confirm re-checks. Narrowing by `-t` name patterns was rejected: it would need an ad-hoc regex escaper over arbitrary test names. A recorded test still fails when the rerun fails or leaves unfinished the same (module, test), or names its module as a whole; a recorded module still fails when the rerun names anything in it. Matching is on those pairs, and the wire id, `gui/<module> > <full test name>` or `gui/<module>`, is formatted only at print time, with CR and LF folded to spaces so a multi-line test name stays one id on the line-per-id wire. The leg refuses, by name, an unreadable record, a stream left with no record, a record pinned to another tree, a failed step that named no test (exit 124 is named as its outer timeout), a role whose plan has no recording gui step to rerun with, a rerun that left no record, and a rerun that failed naming no test; a refusal joins the profiles' under the rule above.

Symbol: `scripts/reify_verify/confirm.py::_confirm_gui`, `scripts/reify_verify/vitestrecord.py::still_failing`
Guard: `tests/infra/test_verify_offline_gui_confirm.py` (`TestTheConfirmRerunsTheGuiRecord`), `tests/infra/test_vitest_confirm_record.py` (`TestTheConfirmSide`)

## Lint/build side & infra emitters

### The harness-layout registration step is diff-scoped and fails closed

Among the early static gates, `python3 -I -B scripts/harness_layout.py check-registration` fails fast, naming the crate, the entry and its file, when **this diff** adds a standalone test target (any `[[test]]` path that is not `tests/harness_*/main.rs`) to a crate with `autotests = false` (task 9403). Membership is by path, so renaming a grandfathered standalone is refused too: the standalone set only shrinks. The step compares each package's standalone set at a base revision with the working tree, so it fires only on the offending diff and leaves rebasers green. The base is `MERGE_HEAD`'s HEAD during a merge, `HEAD^1` on a merge commit, and `merge-base main HEAD` otherwise. A base that cannot be derived is a FAIL (`reason=cannot-derive-diff`), never a silent pass. The tree side is the working tree, not the index, as it is for the cargo steps: under the hook's `--scope staged`, an unstaged `[[test]]` addition reds a commit that does not contain it, and a staged addition reverted in the working tree passes. It is cheap (Cargo.toml files through `tomllib`, and git; no cargo). Like every static gate, it is emitted only for a plan that runs the Rust family, so docs-only and frontend-only plans carry none of the static gates (a docs-only plan has no command steps at all).

Symbol: `scripts/reify_verify/build.py::STATIC_GATES`
Guard: `tests/infra/test_harness_layout.sh`

### The harness-layout dep-info step runs right after the debug nextest build

At the merge, background and task roles, `python3 -I -B scripts/harness_layout.py check-dep-info --left-out <the debug pass's left-out file>` runs right after the debug nextest pass's build, inside the test region, before that pass's listing and run (tasks 9404, 12926). At background the release pass has already run by then. It reads each harness unit's rustc dep-info, proves it fresh, and reds a tracked `.rs` under a unit's directory that rustc never read (`undeclared-member`) and a unit over the code-line cap (`exceeds-cap`). The position is the point: dark-factory runs lint concurrently with the test process, so no clippy build precedes the infra pool, and warm-lane seeding leaves seeded dep-info stale; only the debug pass's build has just compiled the units the step reads, so every `.d` it reads is fresh by construction. A debug pass narrower than the workspace, as task's usually is, does not build every unit. Its naming step lists the programs it leaves out, and the check skips exactly the units on that list. The role table carries the step as `RolePolicy.harness_dep_info_check`, which any role may set; a check whose debug pass does not cover the workspace must name that pass's left-out programs with `--left-out`, or the plan is refused, since the check would red on the units the pass skipped (`policy.refuse_partial_dep_info_check`, applied in `build.dep_info_check_step`). It fails closed: a missing or stale dep-info is a FAIL naming the unit, never a skip, and the step runs no build of its own. Holding the test slot for its few seconds is cheap; the step is a TOOL step, run with `close_fds`, so it cannot leak the slot.

Symbol: `scripts/reify_verify/build.py::_dep_info_check`, `scripts/reify_verify/build.py::dep_info_check_step`, `scripts/reify_verify/policy.py::refuse_partial_dep_info_check`
Guard: `tests/infra/test_harness_layout.sh`; `tests/infra/test_verify_pass_split.py` and `tests/infra/test_verify_plan_model.py` (the refusal)

### Force a tree-sitter parser rebuild before any cargo step

The static gate `scripts/tree-sitter-freshness.sh ensure` runs before the compile gate and every cargo step. cargo re-runs a build script only when a watched path's mtime moves, and warm-lane seeding rewinds source mtimes, so without it the gate could link a parser archive built from different `grammar.js` or `src/scanner.c` bytes than the tree it verifies: a false GREEN (task 5629, esc-5392-1). `ensure` repairs, bumping the watched inputs' mtimes so cargo must rebuild, rather than failing. Its position is load-bearing: a bump applied after the compile repairs nothing.

Symbol: `scripts/reify_verify/build.py::STATIC_GATES`
Guard: `tests/infra/test_tree_sitter_pipeline.sh` (`test_verify_plan_brackets_the_cargo_wave_with_freshness`)

### The lane preflight outputs precede every infra step

In every RUN_RUST plan, the static gates make the generated `tree-sitter-reify/src/` (`scripts/tree-sitter-generate.sh`) and the GUI sidecar placeholder (`scripts/ensure-gui-sidecar-placeholder.sh`). Both come before the infra pool and before every selective-infra loop (task 12900). Infra members such as `tests/infra/test_verify_semaphore_e2e_slot.sh` read these gitignored outputs and never make them, because they share the lane with other run_all members, and a fresh acquire's `git clean` removes both. Every infra-tests-map source that selects `test_verify_semaphore_e2e_slot.sh` is non-inert, so its plan runs the Rust family and therefore the static gates; the guard plans each such source staged alone. The gui cargo passes keep their own setup call in front of the cargo command (`GUI_CRATE_GUARD.around`). It is idempotent, so the second call is a no-op, but it is a second producer of the placeholder, and a change to the placeholder's preconditions must keep both in step.

Symbol: `scripts/reify_verify/build.py::STATIC_GATES`
Guard: `tests/infra/test_verify_plan_cases.py` (`TestInfraAfterPreflight`)

### Assert parser freshness after the last cargo step

`ensure` only **attempts** the repair, and by design never fails for a condition it believes it repaired. So the plan's last step is `scripts/tree-sitter-freshness.sh check`, which asserts that the archives cargo built match the sources on disk. Without it a failed mtime force would go green having linked an archive it never compiled, the same false GREEN one level up. It must follow the last cargo step that can compile the parser: clippy builds into a different fingerprint directory than the test build, and under `--profile both` each nextest pass compiles the parser again, so an earlier check would attest an archive no test binary linked. It is emitted whenever a Rust-family plan runs lint, typecheck or test, because every one of those compiles the parser. `check` asserts over every fingerprint directory this run's build touched; untouched ones, of which a checkout carries several, stay notes, or a whole-tree assertion would be permanently red.

Symbol: `scripts/reify_verify/build.py::_freshness_check`, `scripts/reify_verify/build.py::FRESHNESS_CHECK`
Guard: `tests/infra/test_tree_sitter_pipeline.sh` (`test_verify_plan_brackets_the_cargo_wave_with_freshness`)

### The node lane typechecks on the test side too, and overlaps clippy

The node lane (the gui, sidecar and tree-sitter npm projects) runs when the gui family runs and the action is test or lint. A pure typecheck action skips it: verify's `typecheck` action means `cargo check`, and the frontend has no equivalent. `npm run typecheck` runs on the test side as well as the lint side, because the task-lane inner loop runs `verify.sh test`, and a type-only break that renders fine at runtime would otherwise stay invisible until lint or merge, where every task inheriting it goes red (task 4448). The lane is built once per plan, so action=all typechecks once. It runs before the test region (after it at background, which takes its release pass first), so a broken typecheck fails in minutes, not after the long Rust build and test. When the plan also runs clippy, the lane starts in the background before clippy and is joined after the gui-feature clippy pass. npm uses no jobserver tokens, so the overlap costs nothing in compile contention. Otherwise its projects run in the foreground, one step each.

When the lane runs vitest, the sidecar project ends in `npm test`, its whole suite (task 7815).

- **Its wall is 15 minutes, the gui project's.** Before the suite was added, the 3603 sidecar steps in the verify ledger had a median of 24 s and a p99 of 128 s, but four took 498 to 601 s, the last one killed at the wall of that time, 10 minutes. The suite adds roughly 20 to 110 s, measured at quotas from 3 CPUs down to 0.2 CPU.
- **Both suites run vitest 4, which puts no time bound on a worker's calls to the vitest process** (#9248; knobs doc § "GUI vitest under host starvation (vitest 4, #9248)"). A test that waits for a long child process must still do so asynchronously, as `built-bundle.test.ts` does for its builds: a synchronous child blocks the worker's event loop, so the test's own timeout cannot fire and the worker reports nothing until the child exits.
- **Both suites take their CPU-starvation allowances from `gui/vitest-verify-lane.ts`**: the per-test and per-hook timeouts, and under verify the worker cap and `teardownTimeout`.
- **Only the gui project is recorded for `--confirm-failed`.** When no test id was recorded, a red sidecar step in the offline role is refused by name (`unnamed red`), as a red sidecar typecheck is.

Symbol: `scripts/reify_verify/build.py::NodeLane`, `scripts/reify_verify/build.py::_node_lane_start`, `scripts/reify_verify/build.py::_node_lane_join`, `gui/vitest-verify-lane.ts` (`STARVATION_TIMEOUTS`, `verifyLanePool`)
Guard: `tests/infra/test_verify_executor_contract.py` (`TestNodeLane`), `tests/infra/test_verify_failfast_order.sh`, `tests/infra/test_verify_plan_model.py` (`TestCountedSteps`), `gui/sidecar/src/__tests__/vitestConfig.test.ts`

### Retry specs reach vitest only as path characters

On the test side the gui project runs vitest through `scripts/gui-vitest-run.sh` when the vitest lane is earned. On dark-factory's narrowed retry, `REIFY_GUI_RETRY_SPECS` names the gui-relative spec paths to re-run, and they are forwarded to the runner. The specs reach a `bash -c '…'` string raw, so they are word-split, globbed and evaluated there. The value is therefore accepted only if every character is in `[A-Za-z0-9._/ -]` and no token begins with `-`, which vitest would parse as an option. A rejected value runs the full suite with a warning, the same loud fallback as an empty value. The runner itself is described in the knobs doc § "GUI vitest under host starvation (vitest 4, #9248)".

Symbol: `scripts/reify_verify/build.py::VitestArm`
Guard: `tests/infra/test_verify_gui_retry_specs.sh`, `tests/infra/test_verify_plan_structure.py` (`TestGuiVitestArm`)

### The gui-feature clippy pass sits on the lint side

`cargo clippy -p reify-gui --features gui --all-targets -- -D warnings` lints and type-checks the `#[cfg(feature = "gui")]` code: debug_server's axum/DebugBridge half, event_bus and main.rs. The workspace clippy pass builds without the feature and cannot see that code. `debug_protocol`, the debug-MCP half with no tauri or axum contact, is ungated, so the workspace pass lints it and its tests need no gui feature. The gui-feature pass sits on the lint side beside the workspace clippy pass and shares its wall, `REIFY_VERIFY_CLIPPY_TIMEOUT`; the lint side runs on every gate path. It runs when the Rust family runs, not when the gui family does, because only a Rust change can break gui-gated Rust; frontend-only and docs-only commits stay fast. `scripts/ensure-gui-sidecar-placeholder.sh` runs first, because the tauri build script panics when the sidecar binary is absent; the placeholder satisfies it without clobbering a real built sidecar.

The pass carries no `--no-deps`, so clippy also lints the workspace members in reify-gui's dependency graph, some of them under fewer features than the workspace union gives them (`reify-kernel-occt` without `mesh-morph`, for one). That is deliberate. clippy-driver records `CLIPPY_ARGS` as an env dependency of every unit it compiles, and `--no-deps` travels in `CLIPPY_ARGS`. So the units both passes share, such as the featureless build-dependency `reify-build-utils`, would be invalidated by each pass in turn, and the rebuild cascades to their dependents. Measured on 2026-12-09 in one warm lane, without sccache (task 6964): with `--no-deps` on this pass, the workspace pass that followed rebuilt 33 units in 4m31s, and this pass rebuilt 31 after a workspace pass. With today's arguments, alternating the two passes rebuilt nothing.

Symbol: `scripts/reify_verify/build.py::_gui_feature_check`
Guard: `tests/infra/test_verify_gui_feature_check.sh`

### The wholesale infra pool runs at the merge tier only

The full `tests/infra/run_all.sh` pool runs for roles whose infra tier is wholesale (merge and background), and never on a task lane, whatever `--include-infra` says (task 5125). It used to be gated on `--include-infra`, which every task lane passes and the merge hook does not, so the full suite ran on every task lane and never at merge, starving the shared pool until outer walls fired. Each role's infra tier is exactly one of wholesale or selective, so no run gets both. A run can get neither: verify nested inside an infra suite, a plan with no test family, or a selective-tier run that selected no leaf. The cost is accepted: ratchets that live in the pool (the PTODO fingerprint ratchet among them) give merge-time feedback rather than task-time feedback, which is latency, not a coverage gap, since the merge gate still blocks landing. The pool is suppressed when verify itself runs nested inside an infra suite (`REIFY_INFRA_SUITE_ACTIVE`), which breaks the recursion an infra test driving a real merge-role verify would otherwise start. That sentinel is set only at the recursion source, never broadcast onto the pool step, where it would leak into every member.

Symbol: `scripts/reify_verify/build.py::_infra_pool`, `scripts/reify_verify/policy.py::InfraTier`
Guard: `tests/infra/test_run_all_tiering.sh`, `tests/infra/test_verify_scope_infra_map.sh` (VS-incl)

### Release pre-builds run outside the run_all envelope

Before the pool runs, the plan builds `reify-audit` and `reify-cli` in release, each under the pre-build wall, so the cold native build happens outside run_all's wall and the pool's in-wall freshness guard finds the binaries fresh (task 4624). The wall's derivation is in the header section. These steps sit outside the admission gates because of where they fall in the plan, not because of any per-role exemption. That is harmless for merge, which is exempt anyway, but not for background, which is otherwise non-exempt; what bounds background here is its idle priority, a scheduler mitigation rather than admission control. cargo's diagnostics go to stderr, and dark-factory archives only stdout, so each pre-build merges stderr into stdout (task 5139).

Symbol: `scripts/reify_verify/build.py::_release_prebuild`, `scripts/reify_verify/build.py::RELEASE_PREBUILDS`
Guard: `tests/infra/test_verify_failfast_order.sh`

### Assert the reify-audit binary exists after its pre-build

After the `reify-audit` pre-build, a step fails the run with `ERROR(#4624): reify-audit binary missing after pre-build step …` when the crate's manifest exists but `target/release/reify-audit` does not. Without it, a removed or reordered pre-build would leave the pool's PTODO gate silently skipping under its no-cold-build backstop. The message goes to stdout with the rest, so a fired assertion leaves archived evidence.

Symbol: `scripts/reify_verify/build.py::AUDIT_BINARY_MISSING`
Guard: `tests/infra/test_verify_executor_contract.py` (`TestReleaseArtifactAssertion`)

### Stamp the reify-cli binary with the HEAD it was built from

After the `reify-cli` pre-build, the plan writes HEAD to `target/.reify-bin-sha`, provided the binary exists (task 5133). The PRD-gate members inside the pool use whatever `target/*/reify` exists, and in the shared merge-verify lane that can be a leftover built by a sibling merge candidate. The stamp lets them prove the binary matches the current candidate, and refuse a verdict (a clean skip) when it does not. It must come before the pool step, and it never stamps a missing binary.

Symbol: `scripts/reify_verify/build.py::CLI_BINARY_STAMP`
Guard: `tests/infra/test_reify_bin_freshness.sh` (Check 18, the plan ordering); `tests/infra/test_prd_gate_corpus.sh` consumes the stamp

### The tests' mesh worker is pre-built with its faults and named to every test

A plan with a test region builds `reify-mesh-worker` with `--features fault-injection`, in the debug profile, immediately before the region, behind its manifest guard and under the pre-build wall (task 12319). That build writes `target/debug/reify-mesh-worker`. The worker runs gmsh, which is native, so one debug build serves both passes. Every nextest pass, debug or release, runs its tests under the generated config's wrapper script, `env REIFY_MESH_WORKER=<that path>`, so a test that spawns a worker finds one that honours injected faults. When the caller's environment already names a worker (a `REIFY_MESH_WORKER` that is set and not empty), the prebuild is not planned, and the generator names the caller's value instead.

`scripts/gen-nextest-config.sh` writes the variable, not build.py, so confirm-failed re-runs, which call the same generator, see it too. It is a wrapper script because nextest has no per-test env key (an `env` in an override is ignored), and a setup script would add an `@setup-script:<name>` testsuite to the JUnit report the gate counts and confirm-failed reads. A wrapper adds nothing to the report. Wrapper scripts are experimental, so the generated file opens with `experimental = ["wrapper-scripts"]`: a top-level key must precede every table. The wrapper's filter is `all()`, because a `package()` filter naming a non-member is a hard config error, and the generator is copied into scratch repos. The cargo target runner, `.cargo/run-with-occt.sh`, still runs, inside the wrapper (`target-runner = "within-wrapper"`), so nextest runs `env REIFY_MESH_WORKER=<worker> <runner> <test-binary> <args>`. env and the runner both exec, so the test keeps its own pid. nextest's default for a wrapper is `ignore`, which would drop the runner and with it the loader path that test binaries needing libgmsh or libopenvdb without a RUNPATH for them depend on.

The generator refuses two worker paths, with exit 64 and nothing on stdout. It refuses one that a TOML basic string cannot hold verbatim (a double quote, a backslash or a control character). It refuses a relative one, because nextest runs each test in its package's directory, where a relative path names another file. Both are checked before the temp file exists, so a refusal leaves none.

The worker crate has unit tests only, in its `main.rs`. It has no `tests/` and no `examples/`, because cargo copies a bin to `target/debug/<bin>` whenever it builds that bin in Build mode, which nextest does for a package with integration tests or examples. With either, the nextest build after the prebuild would overwrite the fault-injection worker with a featureless one. Every process-level test of the worker therefore lives in `crates/reify-meshing/tests/` and finds the worker through `REIFY_MESH_WORKER`. In a lane, build it with `cargo build -p reify-mesh-worker --features fault-injection` and export the variable.

Symbol: `scripts/reify_verify/build.py::_mesh_worker_prebuild`, `scripts/gen-nextest-config.sh`
Guard: `tests/infra/test_verify_plan_model.py` (`TestMeshWorkerPrebuild`, `TestNextestConfigPath`)

### The run_all envelope carries exactly three tokens, one of them a backstop

The pool step runs `tests/infra/run_all.sh` under one envelope wall with three environment tokens. `REIFY_AUDIT_NO_COLD_BUILD=1` is the backstop: if the pre-build was bypassed, the freshness guard skips rather than cold-building inside the wall. `REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1` keeps host-exclusive members on their own lane. `REIFY_RUN_ALL_CONTENT_SKIP=1` arms run_all's content-addressed member skip, which run_all applies only for an inbound merge role. Each member is bounded inside the envelope by run_all.sh's own per-member timeout. Stderr is merged into stdout so dark-factory archives it; run_all's classifier markers stay intact, each being one write. The loader scrub stays a leading statement ahead of the `if`, never a fourth token beside these three: `tests/infra/test_run_all_ambient_isolation.sh` derives the injected-variable set from that window (knobs doc § "Loader path").

Symbol: `scripts/reify_verify/build.py::RUN_ALL_POOL_ENV`, `scripts/reify_verify/build.py::RUN_ALL_POOL_WALL`
Guard: `tests/infra/test_run_all_tiering.sh`, `tests/infra/test_run_all_ambient_isolation.sh`

### Selective infra leaves run before the long pole

On a task-tier test run, each selected infra glob becomes one loop step that runs every matching member. The steps come before the test region, so a broken infra guard fails before the long Rust build and test. The glob is kept literal in the plan and expands at execution time, at the repo root, so a member added since planning is still run. Each member runs under the git-environment scrub and its own wall. The steps are suppressed when the infra suite is already active (the same re-entrancy guard as the pool), and under the merge and background roles, which run the wholesale pool, so each test runs once. Per-member walls: knobs doc § "Selective-infra leaf walls (task 10313)".

Symbol: `scripts/reify_verify/build.py::_selective_infra`, `scripts/reify_verify/build.py::EMITTERS`, `scripts/reify_verify/render.py::_infra_leaf_loop`
Guard: `tests/infra/test_verify_plan_structure.py` (`TestSelectiveInfraSteps`), `tests/infra/test_verify_plan_cases.py` (`TestSelectiveInfraLeafWalls`)

## Test-count attestation

When dark-factory names a path in `DF_VERIFY_TEST_COUNTS`, verify writes there how many tests the run selected and how many it reported (task 11975). Dark-factory's verify cache records a tree green only when the two agree. The contract (schema `df.verify-test-counts/1`, exactly the fields `schema`, `selected` and `reported`, both non-negative ints) lives in dark-factory's `orchestrator/src/orchestrator/verify_cache/attested_counts.py`; its policy refuses a non-zero exit first, then unknown counts, then `reported != selected`. A missing file is dark-factory's safe refusal, so whenever verify cannot vouch for the counts it writes nothing.

### Only a run that executed every step attests, and no step sees the variable

The attestation is written at the natural end of the plan, held deferred failures included, and for the empty "nothing to verify" plan as 0/0. It follows the close of a test-unit cache session, when there is one, because only that session's report holds the tests of the programs a pass left out. An early stop on a failing step, a refusal to plan and a signal write nothing: steps that never started have no knowable selection, so a partial sum could understate `selected` and claim equality for a truncated run, the one outcome the contract forbids. Both dark-factory roles that read the attestation (task, merge) fail fast, so a red step ends the plan anyway, and dark-factory checks the exit status before the counts. Any counted step whose counts are unknown withholds the whole attestation, with one `no test-count attestation: step N (<phase>) …` line on stderr naming the step and why. Counting never changes verify's exit status: the readers return an unknown instead of raising, the write is atomic (a temporary file in the target's directory, then a rename), and a failed write is one WARNING line. The variable is read once, from verify's own environment, and dropped from every step's: steps run verify itself (psi-gate and compile-gate are `verify.sh` children, and infra members run verify fixtures), and a nested verify that inherited the path would overwrite the leg's attestation with its own counts. Dark-factory makes the same cut on its side (a leg never inherits an enclosing verify's variable).

Symbol: `scripts/reify_verify/execute.py::_run_plan`, `scripts/reify_verify/environment.py::STEP_DROPPED_ENV`, `scripts/reify_verify/testcounts.py::TestTally.attest`, `scripts/reify_verify/attestation.py::write`
Guard: `tests/infra/test_verify_test_counts.py` (`TestAttestedRuns`, `TestAttestationContract`)

### A nextest pass counts its JUnit testcases, vouched for by exit 0

Every pass writes its JUnit report to one shared path (`nextest.confirm_report`, which composes the file name `nextest.CONFIRM_REPORT_NAME` that `generate_config` hands the generator), so the tally deletes the report before each pass and reads it straight after. The report holds only the tests that ran (a probe on nextest 0.9.136: `tests="1"` for a 3-test fail-fast run), so it never states the selection by itself. A pass that exited 0 is counted with selected = reported = its testcases, because nextest's exit 0 is its own statement that every selected test finished (cancellation exits 100, a kill exits non-zero); a red pass is unknown, and its leg is refused on its exit status anyway. The independent alternative, a `cargo nextest list --message-format json` per pass, was costed from the ledger's `pre_exec_secs` floors on 1500 recent merge records at 34s debug, 57s gui-feature and 78s release, a cost every green merge verify would pay for a cache in log mode. Parsing nextest's `Summary … X/Y tests run` line was rejected too: verify would have to relay each step's stderr through a pipe instead of passing fd 2 on, which risks a hang on a leaked writer, and it routes on human text.

A test the test-unit cache replays is a testcase like any other, because its runner exits 0. The tests of a program the cache left out of the pass are not: nextest never sees the program. `attest` adds them, as selected and reported, from the session's report (task 12930). If they cannot be counted the attestation is withheld, but only for a pass that did leave a program out: with every program built, the JUnit count is the whole selection, whatever became of the session. A pass whose every program was left out needs no case of its own. nextest 0.9.136 writes a report with no testcase for a run of nothing, so a missing report is always a fault.

Symbol: `scripts/reify_verify/testcounts.py::nextest_counts`, `scripts/reify_verify/testcounts.py::TestTally.step_began`, `scripts/reify_verify/testcounts.py::TestTally.attest`
Guard: `tests/infra/test_verify_test_counts.py` (`TestNextestCounts`, `TestTallyOverPlanSteps`, `TestAttestedRuns`), `tests/infra/test_verify_test_units.py` (`TestFailOpenInAWholeRun`), `tests/infra/test_test_programs_build.py` (`TestNarrowedBuild`, `TestUnitsPrefix`)

### vitest is counted per test by reify's own reporter, the latest run of a module winning

When verify names `REIFY_VITEST_TEST_COUNTS` on a vitest step, `gui/vitest-test-counts-reporter.ts` appends one JSON line per vitest run, one entry per module: its project, module, whether it was collected, and its selected and reported tests. The reporter's docblock is the line schema's home. `gui/vitest.config.ts` and `gui/sidecar/vitest.config.ts` both register it. In a background lane both suites append to one file, so the reader folds the lines keyed on (project, module), where the module is an absolute path that keeps the two suites' entries apart. If a file holds two runs of one module, its latest entry wins. vitest's selection is known only once each file is collected. A module whose latest entry was never collected (an import failure, a module the run never finished, a planned module never reported) has an unknowable test count, so the attestation is withheld rather than guessed. vitest's built-in json reporter was rejected: a second run overwrites its output file, and the union would mean parsing its jest-shaped schema. Drift between producer and reader fails safe: an unreadable line or a missing file is unknown, never a wrong count.

Symbol: `gui/vitest-test-counts-reporter.ts` (`VitestTestCountsReporter`), `scripts/reify_verify/testcounts.py::vitest_counts`
Guard: `gui/src/__tests__/vitestTestCountsReporter.test.ts`, `gui/sidecar/src/__tests__/vitestConfig.test.ts`, `tests/infra/test_verify_test_counts.py` (`TestVitestCounts`, `TestAttestedRuns`)

### Infra tests count one per member

The run_all pool is counted from run_all.sh's own C2 event records in its `REIFY_RUN_ALL_TIMING_OUT` copy: selected is the first run's `run_start.discovered` (which already excludes content-skipped members), reported is the distinct members with a `member_finish`, a member-subset SKIP counting as reported. An interrupted pool therefore reports itself honestly short. The tally reads the journal's per-step file when the run keeps a journal, which gives each step a fresh one, and otherwise names its own, replacing any `REIFY_RUN_ALL_TIMING_OUT` inherited from verify's caller, which may already hold another run's records; `verify_events_lib.first_run` is the one rule for which records in that file are this run's, shared with the verify ledger. A selective leaf counts the regular files its glob matches (the loop's own `[ -f ]` filter), reported only when the loop exited 0: it stops at its first failing member and prints no machine-readable record, so a red loop's reported count is unknowable. The static test check (`tests/sync_comments_test.sh`) is one member when its guard file exists.

Symbol: `scripts/reify_verify/testcounts.py::run_all_counts`, `scripts/reify_verify/testcounts.py::infra_leaf_counts`, `scripts/reify_verify/testcounts.py::infra_script_counts`, `scripts/verify_events_lib.py::first_run`
Guard: `tests/infra/test_verify_test_counts.py` (`TestRunAllCounts`, `TestInfraLeafCounts`, `TestInfraScriptCounts`, `TestFirstRun`)

### The planner declares which steps run tests and how they are counted

The emitter that composes a test-running step marks it with how its tests are counted (`Step.counted_by`), and a table checks at construction that the step holds a command that way of counting can read. Phase cannot carry the fact: the gui node phase holds the two vitest projects (gui and sidecar) beside the tree-sitter install, and the static infra phase holds the test check beside the lint checks; matching on command text such as the vitest runner's path would route on strings. The field is executor-facing and stays out of the `--print-plan=json` projection, which dark-factory's PRD and reify's parity members read byte for byte.

Symbol: `scripts/reify_verify/plan.py::CountedBy`, `scripts/reify_verify/plan.py::COUNTED_COMMANDS`, `scripts/reify_verify/plan.py::Step`
Guard: `tests/infra/test_verify_plan_model.py` (`TestCountedByInvariant`, `TestCountedSteps`)

## Ledgers

### A completed background run records its verdict in the main checkout

Each completed run of a role with `sweep_ledger` set (background) appends one JSON verdict line to a ledger in the **main checkout**, never in the running worktree, whose files may die with it (task 7423, GAP 2). Every failure (no main checkout, an unwritable path) writes nothing and leaves the exit code untouched: an observation channel must never gate the gate it observes. The ledger path is in the knobs registry.

The ledger was built for dark-factory's main-tip integrity sweep. The sweep ran in an ephemeral worktree that it removed afterwards, and returned silently on every path that found no drift, so "passed" could not be told from "never ran", while the release-delta skip relied on it as its backstop. The sweep is gone (`docs/notes/main-tip-sweep-observation.md` is its historical record). The review checkpoint is now the role's one caller and one of that skip's three accepted backstops (esc-13097-1; "A delta-clean merge may skip its release pass" above), so its ledger lines still show whether that run passed.

Symbol: `scripts/reify_verify/sweep.py::background_verdict`
Guard: `tests/infra/test_verify_background_sweep_ledger.sh`
