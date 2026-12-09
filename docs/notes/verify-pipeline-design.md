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
