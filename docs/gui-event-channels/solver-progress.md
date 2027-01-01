# Per-Channel Event Spec: `solver-progress`

> **Source:** [`docs/prds/v0_3/gui-event-channel-inventory.md`](../prds/v0_3/gui-event-channel-inventory.md) §9 task ζ.
>
> **Owning task:** GR-016 ζ (task 3543).

---

## 1. Channel name + Rust + TS file/symbol locations

- **Channel:** `solver-progress`
- **Rust payload type:** `gui/src-tauri/src/types.rs` — `SolverProgress`
- **Rust kernel callback seam:** `crates/reify-solver-elastic/src/linear_solve/control.rs` —
  `SolveControl` (one event per solve phase entered and per PCG iteration).
- **Rust emit wrapper:** `gui/src-tauri/src/event_bus.rs` — `emit_typed`.
- **Rust emit site:** `gui/src-tauri/src/main.rs` — `TauriSolverProgressEmitter::on_iteration`, which
  calls `emit_typed(&app, "solver-progress", &payload)`.
- **TS listen site:** `gui/src/bridge.ts` — `onSolverProgress(callback): Promise<UnlistenFn>`
- **TS cancel command:** `gui/src/bridge.ts` — `cancelSolve(): Promise<void>`
- **Tauri cancel command impl:** `gui/src-tauri/src/commands.rs` — `cancel_solve_impl`

---

## 2. Payload Rust struct + TS interface

Field names match exactly (§3.2 — no `#[serde(rename_all)]`).

```rust
/// IPC payload for the `solver-progress` Tauri event channel (GR-016 ζ).
///
/// Field names match the TS interface exactly (no `serde(rename_all)` per PRD §3.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgress {
    /// The solver at work: `"direct"` or `"amg-pcg"`.
    pub solver_kind: String,
    /// 1-based PCG iteration just completed; 0 on entering a solve phase.
    pub iter: u32,
    /// Relative residual at this iteration; 1.0 on entering a solve phase.
    pub residual: f64,
}
```

```typescript
export interface SolverProgress {
  /** The solver at work: "direct" or "amg-pcg". */
  solver_kind: string;
  /** 1-based PCG iteration just completed; 0 on entering a solve phase. */
  iter: number;
  /** Relative residual at this iteration; 1.0 on entering a solve phase. */
  residual: number;
}
```

A phase-entry update (`iter: 0`, `residual: 1.0`) is how a direct solve, which has no iterations,
shows on this channel; #8383 gives phases their own field.

The payload has exactly these three keys. An earlier `eta_ms` field was never populated by any
producer and was removed (PRD §13 Q3).

---

## 3. Producer site(s) and emission triggers

### Elastic-static linear solve (`"direct"`, `"amg-pcg"`) — live

- **Kernel callback seam:** `SolveControl::on_event` in
  `crates/reify-solver-elastic/src/linear_solve/control.rs`. The solve calls it on entering each
  phase (`Analyse`, `Factor`, `Substitute` and `Verify` on the direct tier; `AmgSetup` once per
  multigrid level, `Iterate` and `Verify` on the iterative one) and after each PCG iteration. A
  solve that `Auto` sends to the iterative tier enters `Analyse` first, as `"direct"`.
- **Engine-side producer:** `SolveEdge` in
  `crates/reify-eval/src/compute_targets/static_linear_solve.rs`, built by
  `solve_elastic_static_trampoline` from `solver_progress::current_solve_dispatch_context()`. That
  context is installed by `run_compute_dispatch` in `crates/reify-eval/src/engine_compute.rs`
  through `solver_progress::install_solve_dispatch_context`. When the context carries a sink, each
  phase entry emits `SolverProgressUpdate { solver_kind, iter: 0, residual: 1.0 }` and each reported
  iteration emits its number and relative recurrence residual.
- **GUI emit site:** `EngineSession::set_solver_progress_sink` (`gui/src-tauri/src/engine.rs`)
  installs `TauriSolverProgressEmitter` (`gui/src-tauri/src/main.rs`) during Tauri setup. The emitter
  maps each `SolverProgressUpdate` to `types::SolverProgress` and emits it on this channel via
  `event_bus::emit_typed`.
- **Trigger:** during a `solve_elastic_static` dispatch, on every phase entry, and on PCG iteration 1
  and every `PROGRESS_STRIDE` (10) iterations after it. A direct solve emits 4 events; an iterative
  solve of 3 levels and 40 iterations emits 10.
- **Cooperative-cancellation seam:** the `cancel_solve` Tauri command (§1 above) calls `.cancel()`
  on the `CancellationHandle` that `EngineSession::with_solve_slot` published into
  `AppState::pending_solve_cancel`. The same dispatch context carries that handle, and `SolveEdge`
  polls it on every event (not throttled) and before each chunk of the stiffness assembly, ending
  the solve as `Cancelled` once it is set. The adaptive-refinement solves poll it the same way
  through `SolveEdge::cancel_only_from_dispatch_context`, without emitting. A cancel during a
  factorisation takes effect when the factorisation ends (#8382 removes that wait). PRD §11 Q2 /
  compute-node-contract §2 SLA.

### Constraint solver (Nelder-Mead) — producer only, no production caller

- **Producer:** `crates/reify-constraints/src/progress.rs`, reached through
  `DimensionalSolver::solve_with_progress` / `DimensionalSolver::solve_ranked_with_progress`. The
  caller hands the solve an `Arc<dyn SolveProgressSink>`. The solver reports a `SolveProgress` with
  kind tag `"nelder-mead"` (`SolverKind::NelderMead.tag()`), the running Nelder-Mead iteration count
  of the whole solve call (every multistart start and re-solve), and the best Nelder-Mead penalty
  cost of the current run. It reports once per `ITERATIONS_PER_REPORT` (100) iterations.
- **Not on this channel, and not planned to be:** no production path hands the constraint solver a
  callback, and none is planned. Leo ruled on 2026-12-13 that the new evaluation engine does not
  host `DimensionalSolver`'s loop (`docs/prds/solve-on-the-core.md` §5.9); the new engine's own
  searches report progress through the core (#11856). This callback goes with the old path at the
  switch, which the session layer (#10551) owns, together with the hop from the core to this
  channel.

---

## 4. Consumer site(s) and unlisten lifecycle owner

- **bridge.ts wrapper:** `gui/src/bridge.ts` — `onSolverProgress(callback): Promise<UnlistenFn>`
- **Subscribing store:** `gui/src/stores/engineStore.ts` — `subscribeToEvents` registers
  `onSolverProgress(applySolverProgress)` and releases the listener in that function's returned
  cleanup, which also resets the solver-progress state.
- **Rendering component:** `gui/src/panels/SolverProgressOverlay.tsx` (props-driven; does not
  subscribe internally). `gui/src/App.tsx` mounts it under `engineStore.state.solverProgress.visible`
  and passes `latest`, `trace` and `coarseReached` as props.
- **Reveal rule:** the overlay becomes visible when a tick arrives at least 1 s after the current
  solve window's first tick, which proves the solve is still running. The window resets when an
  evaluation starts (a transition into `evaluating` / `resolving`) and when it goes idle, and on
  cancel and teardown. No timer is involved, so nothing can reveal the overlay after idle.
- **Reveal latency:** the overlay, and its Cancel button, appear at the first tick at least 1 s
  into the window, so the reveal can lag 1 s by up to one producer report interval. The CG producer
  ticks on iterations 1, 10, 20, … (§3), so the first tick able to reveal is iteration 10's. On a
  model where one CG iteration takes 0.5–1 s, that tick comes about 4.5–9 s into the window. This
  is the cost of revealing on a tick. A direct solve ticks on its four phase entries only, so on a
  long factorisation the reveal comes when the factorisation ends. A timer would reveal sooner, but
  it cannot tell a running solve from a finished one.
- **Subscription pattern:** store-owned subscription, props-driven panel (the
  `FeaCasePickerDropdown` precedent — PRD §7 convention).

---

## 5. Versioning policy

Default per PRD §3.3 — no `version` field. No deviation.

---

## 6. Error semantics

Default per PRD §5 with one channel-specific deviation:

- **Malformed payload:** `console.warn` + drop in **both** debug and release builds (deviation from
  the default hard-fail in debug). Rationale: a malformed progress event should not abort a healthy
  in-flight solve. The solver continues; only the overlay is dark for that iteration.
- **Emit failure:** `tracing::warn!` and continue (default §5.3).
- **Missing emitter:** silent (default §5.1 + §6.1).

---

## 7. Test pointers

- **Rust solver callback tests (step-1, step-3):**
  `crates/reify-solver-elastic/src/solver.rs` (tests mod) —
  `solve_cg_with_progress_fires_callback_per_iteration_and_converges` and
  `solve_cg_with_progress_cancel_terminates_iteration_within_one_step`.
- **Rust IPC roundtrip test (step-5):**
  `gui/src-tauri/src/tests/types_tests.rs` —
  `solver_progress_serializes_to_expected_json_shape` (exactly 3 keys + round-trip).
- **TS bridge shape test (step-7):**
  `gui/src/__tests__/bridge/solver_progress.test.ts` —
  one happy-path case and 3 malformed-drop cases.
- **Constraint-solver producer tests:**
  `crates/reify-constraints/tests/nelder_mead_progress.rs` — one report per interval with a
  non-increasing best cost, one running count across every multistart start, and a reporting solve
  returning what a silent solve returns.
- **engineStore subscription and reveal-rule tests:**
  `gui/src/__tests__/engineStore.solverProgress.test.ts` — trace/coarse state, the tick-driven
  reveal, resets on idle / evaluation start / cancel / teardown, and the subscription lifecycle.
- **App overlay mount tests:**
  `gui/src/__tests__/App.analysis.test.tsx` — the overlay renders outside the side-panel grid,
  appears after ticks spanning 1 s, and its Cancel invokes `bridge.cancelSolve`.
- **Rust cancel_solve_impl tests (step-9):**
  `gui/src-tauri/src/tests/commands_tests.rs` —
  `cancel_solve_impl_fires_published_handle_and_clears_slot` and
  `cancel_solve_impl_returns_ok_when_slot_empty`.
- **SolverProgressOverlay panel tests (step-11):**
  `gui/src/__tests__/SolverProgressOverlay.test.tsx` —
  null-progress → empty render; non-null → content assertions and no ETA row; Cancel click →
  onCancel invoked.
