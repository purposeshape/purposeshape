//! Forward-kinematics snapshot stdlib (task 2535).
//!
//! Implements task 4 (FK tree-walk evaluator) and task 6 (Snapshot
//! value-type accessors) of the kinematic-constraints PRD.
//!
//! The Snapshot is encoded as a `Value::Map` paralleling the Mechanism
//! Map: `{ "kind": "snapshot", "bodies": List<body_record> }` where each
//! body record carries `{ id, solid, pose, world_transform }` (alphabetical
//! key order, matching `BTreeMap` iteration).
//!
//! Surface:
//!   - `bind(joint, value)`             → binding Map
//!   - `snapshot(mechanism, bindings)`  → Snapshot Map
//!   - `bodies(snapshot)`               → List<Int>
//!   - `transform_of(snapshot, id)`     → Transform | Undef
//!   - `center_of_mass(s, [densities])` → Point3<Length> | Undef
//!   - `bounding_box(snapshot)`         → Map { min, max } | Undef

use std::collections::{BTreeMap, BTreeSet};

use reify_core::diagnostics::{Diagnostic, DiagnosticCode};
use reify_ir::Value;

use crate::dynamics::mass_props::MassProperties;
use crate::eval_builtin;
use crate::joints::{is_driving_joint, is_joint_value, make_nondriving_joint_error};
use crate::loop_closure::{extract_loop_closure_chains, joint_range_midpoint};
use crate::loop_closure_solver::{
    NewtonConfig, NewtonOutcome, StartStrategy, closing_side_contains_closing_joint,
    free_joint_shapes, solve_loop_closure, solve_loop_closure_with_diagnostics,
    strip_world_sentinel,
};
use crate::mechanism::is_world;
use crate::resolve_body_mass;

/// Evaluate a snapshot/FK stdlib function by name.
///
/// Returns `Some(Value)` for known function names (including
/// `Some(Value::Undef)` on validation failure), or `None` for unknown names.
pub(crate) fn eval_snapshot(name: &str, args: &[Value]) -> Option<Value> {
    Some(match name {
        "bind" => {
            // Validation surface (each guard short-circuits to
            // Value::Undef or an error Map BEFORE constructing the
            // binding Map):
            //   args.len() == 2          → arity guard
            //   is_joint_value(args[0])  → joint-arg guard (non-joints → Undef)
            //   is_driving_joint(args[0])→ driving-joint guard (coupling/
            //                              fixed → E_MECHANISM_NONDRIVING_JOINT
            //                              error Map, not Undef)
            // The motion value (args[1]) is stored verbatim and
            // accepted lazily — downstream `transform_at` is the
            // single point of dimension/finite-value validation when
            // the binding is consumed by `snapshot()`. This means a
            // `bind(joint, Undef)` or a structurally-wrong motion
            // value flows through `bind()` silently and surfaces as
            // Undef at the snapshot/FK call site, NOT here.  Trade-
            // off: less local diagnostics in exchange for a single
            // canonical dimension-checking site.
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            if !is_joint_value(&args[0]) {
                return Some(Value::Undef);
            }
            if !is_driving_joint(&args[0]) {
                return Some(make_nondriving_joint_error(args[0].clone()));
            }
            make_binding(args[0].clone(), args[1].clone())
        }
        "snapshot" => {
            // Validation surface (each guard short-circuits to
            // Value::Undef BEFORE the FK walk):
            //   args.len() ∈ {2, 3}                            → arity guard
            //   args[0] is Map with kind="mechanism"           → mechanism guard
            //   args[1] is Value::List                         → bindings guard
            //   args[2] (when present) is List<List<Real>>     → warm-start
            //     shape guard (parsed below)                     guard
            // 3-arg form is the warm-start path (task 2678 step-8):
            // `snapshot(m, bindings, prev_free_values)` seeds the
            // loop-closure solver from the previous snapshot's
            // converged free values via `StartStrategy::WarmStart`.
            // Errored-mechanism short-circuit and per-binding
            // shape validation are layered on in subsequent steps.
            if args.len() != 2 && args.len() != 3 {
                return Some(Value::Undef);
            }
            let mech_map = match &args[0] {
                Value::Map(m) => m,
                _ => return Some(Value::Undef),
            };
            if mech_map.get(&Value::String("kind".to_string()))
                != Some(&Value::String("mechanism".to_string()))
            {
                return Some(Value::Undef);
            }
            // Errored-mechanism short-circuit (mirrors `body_id_of`'s
            // arm in mechanism.rs): a user who chains `snapshot()`
            // onto an errored mechanism must reckon with the error
            // before getting a plausible-looking Snapshot back.
            // Layered AFTER the kind validation so a non-mechanism
            // Map carrying an unrelated `error` key still hits the
            // mechanism-kind guard above, not this short-circuit.
            if mech_map.contains_key(&Value::String("error".to_string())) {
                return Some(Value::Undef);
            }
            // Bindings argument: must be a List, and every entry
            // must be a binding Map (kind="binding" with present
            // `joint`/`value` fields).  Whole-call rejection on any
            // malformed entry — silent skipping would paper over a
            // bug at the call site (e.g., a swapped arg order).
            let bindings_entries = match &args[1] {
                Value::List(b) => b,
                _ => return Some(Value::Undef),
            };
            for entry in bindings_entries {
                let map = match entry {
                    Value::Map(m) => m,
                    _ => return Some(Value::Undef),
                };
                if map.get(&Value::String("kind".to_string()))
                    != Some(&Value::String("binding".to_string()))
                {
                    return Some(Value::Undef);
                }
                if !map.contains_key(&Value::String("joint".to_string())) {
                    return Some(Value::Undef);
                }
                if !map.contains_key(&Value::String("value".to_string())) {
                    return Some(Value::Undef);
                }
            }
            // Read the mechanism's `bodies` list — defense-in-depth
            // (the `kind` guard above ensures this is well-formed
            // for any value produced by `mechanism()` / `body()`).
            let bodies = match mech_map.get(&Value::String("bodies".to_string())) {
                Some(Value::List(b)) => b,
                _ => return Some(Value::Undef),
            };
            if bodies.is_empty() {
                return Some(make_empty_snapshot());
            }

            // Read the mechanism's `joint_parents` map for parent-chain
            // walking.
            let joint_parents = match mech_map.get(&Value::String("joint_parents".to_string())) {
                Some(Value::Map(jp)) => jp,
                _ => return Some(Value::Undef),
            };

            let bindings_list = bindings_entries.as_slice();

            // Read `loop_closures` up-front so the cold FK walk can be
            // skipped on closed-chain mechanisms (task 2678 perf
            // amendment).  For closed-chain mechanisms the cold walk is
            // dead work: the closed-chain post-process below re-walks
            // the FK with synthesized free-variable bindings and
            // discards the cold-walk result entirely.  Open-chain
            // mechanisms still run the cold walk once; closed-chain
            // mechanisms walk only after the solver converges,
            // halving FK cost per snapshot for closed-chain sweeps.
            //
            // Closed-chain post-process (task 2678 step-4).
            //
            // For each `loop_closures` record on the mechanism, drive the
            // free joints in `path_b` to a configuration that closes the
            // loop, then walk the FK with the original user bindings
            // augmented by one synthesized binding per solved free joint.
            // Open-chain mechanisms (empty `loop_closures`) skip the entire
            // block — zero-cost early-out.
            //
            // Solver choice (task 3580): each loop calls
            // `solve_loop_closure_with_diagnostics` so the singularity
            // signal is available, but falls back to the plain
            // `solve_loop_closure` for the FK outcome whenever the report
            // carries a `KinematicOverconstrained` diagnostic. That
            // diagnostic means the wrapper's over-constrained pre-check
            // (`free_dof_count < 6`, single-DOF joints only) short-
            // circuited to a midpoint `NotConverged` outcome WITHOUT
            // running Newton — which regresses the simple 1-DOF
            // prismatic-X loops the v0.2 verification fixtures exercise
            // (those low-DOF chains are physically well-posed: the
            // rotational components of the 6-vector residual are
            // trivially zero, and Newton converges in one or two
            // iterations). Falling back to the plain solver on that one
            // branch preserves those numerics AND lets the real Newton
            // solve determine Converged-vs-Singular for rank-deficient
            // sub-6-DOF loops. `KinematicOverconstrained` /
            // `KinematicUnderconstrained` are otherwise intentionally not
            // surfaced from this path — see the module-level design-
            // decision note in plan.json (task 3580): the wrapper's
            // `<6`-twist-count check is a false positive for sub-6
            // effective-DOF translational/planar loops, and principled
            // surfacing needs a translational/rotational residual-
            // subspace decomposition this task defers.
            let loop_closures = match mech_map.get(&Value::String("loop_closures".to_string())) {
                Some(Value::List(lc)) => lc.as_slice(),
                // Defense-in-depth: hand-built mechanism Maps that pre-date
                // the v0.2 builder may omit `loop_closures` entirely; treat
                // as open-chain.
                _ => &[],
            };

            // Warm-start parsing (task 2678 step-8).
            //
            // When `args.len() == 3`, parse args[2] as
            // `Value::List<Value::List<Value::Real>>` matching the
            // `free_values` shape produced by step-6.  Outer-List length
            // MUST equal `loop_closures.len()` — defense-in-depth against
            // a caller threading a stale snapshot's free_values into a
            // structurally different mechanism.  Each inner row's width
            // is checked by the solver (see the strategy pick below).
            //
            // Open-chain (loop_closures empty) + 3-arg with empty outer
            // List is a no-op fast path: the warm-start vec stays empty
            // (`Some(vec![])`) and the closed-chain block doesn't run.
            // Functionally identical to `None` for open-chain mechanisms
            // — both skip the closed-chain block — but `Some(vec![])`
            // is what `build_snapshot_list` actually threads, so we
            // accept it explicitly rather than collapsing to None.
            // This is exactly what `build_snapshot_list` will do — it
            // threads the prev snapshot's `free_values` (which is `[]`
            // for open-chain mechanisms) through every step.
            let warm_start_seeds: Option<Vec<Vec<f64>>> = if args.len() == 3 {
                let outer = match &args[2] {
                    Value::List(l) => l,
                    _ => return Some(Value::Undef),
                };
                if outer.len() != loop_closures.len() {
                    return Some(Value::Undef);
                }
                let mut parsed: Vec<Vec<f64>> = Vec::with_capacity(outer.len());
                for entry in outer {
                    let inner = match entry {
                        Value::List(l) => l,
                        _ => return Some(Value::Undef),
                    };
                    let mut row: Vec<f64> = Vec::with_capacity(inner.len());
                    for v in inner {
                        match v {
                            Value::Real(r) if r.is_finite() => row.push(*r),
                            _ => return Some(Value::Undef),
                        }
                    }
                    parsed.push(row);
                }
                Some(parsed)
            } else {
                None
            };

            // Per-loop converged free-variable values, threaded into the
            // Snapshot Map's `free_values` key (task 2678 step-6).  Outer
            // List length == loop_closures.len(); inner List length == the
            // loop's flat Newton-state width (sum of `JointKind::storage_width`,
            // Sphere = 4), not its free-joint count; leaves are
            // `Value::Real` carrying SI-unit values (matches the warm-start
            // arg shape in step-8).
            // Open-chain mechanisms emit an empty outer List for shape
            // stability (the BTreeMap key invariant {bodies, free_values,
            // kind} stays alphabetically consistent across mechanism
            // shapes).
            // Which bodies take the rigid-tie base frame in the FK walk.
            // Derived once from the closure records
            // and shared by BOTH walks below — the cold open-chain walk (where
            // it is empty) and the synthesized-bindings re-walk.
            let closing_body_ids = parent_conflict_closing_body_ids(loop_closures);

            let mut free_values: Vec<Value> = Vec::with_capacity(loop_closures.len());
            // Accumulated across every loop's FINAL outcome (post
            // over-constrained-fallback, see the solver-choice comment
            // below) — a single source of truth threaded into
            // `make_snapshot` so `is_singular` tracks the outcome that
            // actually produced the FK re-walk's synthesized bindings.
            let mut any_singular = false;
            let snapshot_bodies = if loop_closures.is_empty() {
                // Open-chain: walk_fk once with user bindings; that's the
                // final answer.  Closed-chain mechanisms skip this walk
                // entirely (the synthesized re-walk below produces the
                // same shape with the solver-driven free-joint values
                // baked in).
                match walk_fk(bodies, joint_parents, &closing_body_ids, bindings_list) {
                    Some(b) => b,
                    None => return Some(Value::Undef),
                }
            } else {
                // Build the synthesized bindings list: original bindings
                // followed by one `make_binding(free_joint, wrapped_value)`
                // per converged free variable across all loops.
                //
                // Order matters: original bindings come first so a user-
                // supplied binding for a joint that ALSO appears as free
                // in some loop wins over the synthesized fallback (the
                // direct-binding scan in `value_for` is left-to-right
                // first-match).  In practice `extract_loop_closure_chains`
                // routes user-bound joints away from `free_b`, so the
                // synthesized entries cover only joints with no direct
                // binding — but the ordering stays correct under any
                // future refactor that loosens that invariant.
                let mut synth_bindings: Vec<Value> = bindings_list.to_vec();
                for (loop_idx, record) in loop_closures.iter().enumerate() {
                    let (chain_a, vals_a, chain_b, vals_b_initial, free_b) =
                        match extract_loop_closure_chains(record, bindings_list) {
                            Some(t) => t,
                            // A malformed loop_closure record (missing path,
                            // unresolvable joint) collapses the whole
                            // snapshot to Undef — surfaces the structural
                            // bug rather than masking it with a partial
                            // snapshot.
                            None => return Some(Value::Undef),
                        };

                    // A warm row is this loop's flat Newton state.  Its width
                    // rule is owned and enforced by the solver's
                    // `validate_loop_closure_inputs`; a mis-sized row comes
                    // back as `InvalidInput`, which maps to Undef below.
                    let strategy = match warm_start_seeds.as_ref() {
                        Some(seeds) => StartStrategy::WarmStart(seeds[loop_idx].clone()),
                        None => StartStrategy::Midpoint,
                    };

                    // KCC-γ step-12: the widened solver consumes
                    // `&[JointValue]` directly; no flatten_dofs bridge.
                    //
                    // Task 3580: route through the diagnostics-emitting
                    // wrapper first. When its over-constrained pre-check
                    // short-circuited (no Newton solve ran), fall back to
                    // the plain solver for the FK outcome — see the
                    // solver-choice comment above. Any other diagnostics
                    // the wrapper produced (e.g. `KinematicUnderconstrained`)
                    // are discarded: only singularity is surfaced from this
                    // path in task 3580.
                    let report = solve_loop_closure_with_diagnostics(
                        &chain_a,
                        &vals_a,
                        &chain_b,
                        &vals_b_initial,
                        &free_b,
                        &strategy,
                        &NewtonConfig::default(),
                    );
                    let over_constrained_short_circuit = report
                        .diagnostics
                        .iter()
                        .any(|d| d.code == Some(DiagnosticCode::KinematicOverconstrained));
                    let outcome = if over_constrained_short_circuit {
                        solve_loop_closure(
                            &chain_a,
                            &vals_a,
                            &chain_b,
                            &vals_b_initial,
                            &free_b,
                            &strategy,
                            &NewtonConfig::default(),
                        )
                    } else {
                        report.outcome
                    };
                    any_singular |= matches!(outcome, NewtonOutcome::Singular { .. });

                    // Extract the converged free-variable values.  We
                    // accept all three "produced an x" variants — converged
                    // is the success path; not-converged returns the last
                    // iterate (still useful as a best-effort approximation
                    // for downstream FK); singular returns the iterate
                    // where rank-deficiency was detected (preserves the
                    // PRD's "last-converged config" guarantee).  Only
                    // `InvalidInput` short-circuits, matching the
                    // structural-bug semantics of `extract_*` returning
                    // None above.
                    let x = match outcome {
                        NewtonOutcome::Converged { x, .. }
                        | NewtonOutcome::NotConverged { x, .. }
                        | NewtonOutcome::Singular { x, .. } => x,
                        NewtonOutcome::InvalidInput { .. } => return Some(Value::Undef),
                    };
                    // Per-free-joint shape descriptors, used to unflatten the
                    // converged x into typed JointValues and rehydrate the
                    // binding `Value` shapes per kind.
                    let free_shapes = match free_joint_shapes(&chain_b, &free_b) {
                        Some(s) => s,
                        None => return Some(Value::Undef),
                    };

                    // Collect this loop's converged free values as
                    // bare `Value::Real` leaves (SI units).  The dimensioned
                    // wrapping that follows for synth_bindings rehydrates
                    // these into `Value::length` / `Value::angle` / multi-DOF
                    // surfaces for the FK re-walk; the Snapshot Map carrier
                    // stays bare-Real so warm-start round-trips through pure
                    // f64 vectors (matches `StartStrategy::WarmStart(Vec<f64>)`).
                    let per_loop_reals: Vec<Value> = x.iter().map(|&v| Value::Real(v)).collect();
                    free_values.push(Value::List(per_loop_reals));

                    // Unflatten the converged Newton state x into typed
                    // JointValues (one per free joint) so multi-DOF surfaces
                    // can be wrapped back via wrap_jointvalue_for_joint.
                    let jvs = match crate::loop_closure_value::unflatten_dofs(&x, &free_shapes) {
                        Ok(v) => v,
                        Err(_) => return Some(Value::Undef),
                    };
                    for (k, &i) in free_b.iter().enumerate() {
                        let joint = chain_b[i].clone();
                        let wrapped = match wrap_jointvalue_for_joint(&joint, &jvs[k]) {
                            Some(v) => v,
                            None => return Some(Value::Undef),
                        };
                        synth_bindings.push(make_binding(joint, wrapped));
                    }
                }

                // Re-walk FK with the synthesized bindings.  A FRESH cache
                // is required because the first walk's cache holds
                // memoized world transforms keyed on joints that may now
                // be bound to different values (the synthesized bindings
                // override the midpoint fallback for free joints).
                match walk_fk(bodies, joint_parents, &closing_body_ids, &synth_bindings) {
                    Some(b) => b,
                    None => return Some(Value::Undef),
                }
            };

            make_snapshot(snapshot_bodies, free_values, any_singular)
        }
        "bodies" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() == 1                       → arity guard
            //   args[0] is Map with kind="snapshot"   → snapshot guard
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let snap_bodies = match snapshot_bodies(&args[0]) {
                Some(b) => b,
                None => return Some(Value::Undef),
            };
            // Project each body record's `id` field into a flat List.
            // A missing `id` (defense-in-depth — well-formed snapshots
            // always carry one) collapses the whole call to Undef.
            // Likewise non-Int ids are rejected: the documented return
            // type is `List<Int>`, and a non-Int id can only arise
            // from a hand-built snapshot Map that bypassed `snapshot()`
            // — surface that as Undef rather than silently violating
            // the type contract.
            let mut ids = Vec::with_capacity(snap_bodies.len());
            for body in snap_bodies {
                let body_map = match body {
                    Value::Map(b) => b,
                    _ => return Some(Value::Undef),
                };
                match body_map.get(&Value::String("id".to_string())) {
                    Some(v) if matches!(v, Value::Int(_)) => ids.push(v.clone()),
                    _ => return Some(Value::Undef),
                }
            }
            Value::List(ids)
        }
        "transform_of" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() == 2                       → arity guard
            //   args[0] is Map with kind="snapshot"   → snapshot guard
            //   args[1] is Value::Int                 → id-type guard
            if args.len() != 2 {
                return Some(Value::Undef);
            }
            let snap_bodies = match snapshot_bodies(&args[0]) {
                Some(b) => b,
                None => return Some(Value::Undef),
            };
            if !matches!(&args[1], Value::Int(_)) {
                return Some(Value::Undef);
            }
            // Linear scan: first body whose `id` field equals args[1]
            // by structural Value::Eq wins.  Returns Undef when no
            // body matches (caller's responsibility to gate on the
            // bodies() list when an unknown id is a programming
            // error rather than a queryable miss).
            for body in snap_bodies {
                let body_map = match body {
                    Value::Map(b) => b,
                    _ => return Some(Value::Undef),
                };
                if body_map.get(&Value::String("id".to_string())) == Some(&args[1]) {
                    return match body_map.get(&Value::String("world_transform".to_string())) {
                        Some(v) => Some(v.clone()),
                        None => Some(Value::Undef),
                    };
                }
            }
            Value::Undef
        }
        "center_of_mass" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() in {1, 2}                     → arity guard
            //   args[0] is Map with kind="snapshot"      → snapshot guard
            //
            // Rung precedence (task 4471):
            //   1. Explicit-mass rung — when EVERY body carries resolvable mass
            //      (via resolve_body_mass: explicit MassProperties solid or
            //      build-baked derived_mass_props), compute the mass-weighted
            //      COM honoring each body's full world_transform.  The densities
            //      arg is ignored entirely on this rung (mass ≠ density).
            //      All-or-nothing: a single unresolvable body drops to rung 2.
            //   2. Legacy density-weighted centroid — v0.1 semantic: weighted
            //      mean of per-body world-frame ORIGINS (translation of each
            //      body's `world_transform`).  Point-mass approximation — real
            //      volumetric centroid needs OCCT (`BRepGProp::VolumeProperties`),
            //      scope of FFI task #2530.
            //
            // Empty Snapshot → Undef (zero-mass divide-by-zero).
            //
            // Density resolution (uniform fallback for partial maps, rung 2):
            //   - args.len() == 1 OR args[1] is Undef OR args[1] is empty Map
            //     → all bodies get density 1.0 (uniform).
            //   - args[1] is non-empty Map → per-body lookup with 1.0
            //     fallback for absent ids (wired in step 26).
            if args.len() != 1 && args.len() != 2 {
                return Some(Value::Undef);
            }
            let snap_bodies = match snapshot_bodies(&args[0]) {
                Some(b) => b,
                None => return Some(Value::Undef),
            };
            if snap_bodies.is_empty() {
                return Some(Value::Undef);
            }

            // ── Explicit-mass higher-precedence rung (task 4471) ─────────
            // When EVERY body carries resolvable mass (explicit MassProperties
            // or build-baked derived_mass_props), return the mass-weighted COM
            // honoring the full world_transform.  If any single body is
            // unresolvable, fall through to the unchanged legacy density path.
            // The densities argument is intentionally ignored in the
            // all-resolved case (mass and density are different currencies).
            match explicit_mass_weighted_com(snap_bodies) {
                MassRung::Resolved(p) => return Some(p),
                MassRung::Degenerate => return Some(Value::Undef),
                MassRung::Fallback => {}
            }

            // Density resolution.  When args[1] is absent OR Undef OR an
            // empty Map → uniform 1.0 per body.  When args[1] is a non-
            // empty Map → per-body lookup with 1.0 fallback for absent
            // ids.  Any other shape (Real, List, String, …) is rejected
            // up-front; non-numeric density values inside a populated Map
            // collapse the whole call later (per-body loop below).
            //
            // Densities are intentionally dimensionless (point-mass
            // approximation, v0.1 spec §13.3): a `Value::Scalar` density
            // is read by its `si_value` regardless of `dimension`, so a
            // user who passes a Length or Mass scalar by mistake gets
            // the bare numeric value with no error.  A volumetric
            // centroid with proper dimensional density would arrive
            // with the OCCT FFI in task #2530.
            let densities_map: Option<&BTreeMap<Value, Value>> = if args.len() == 1 {
                None
            } else {
                match &args[1] {
                    Value::Undef => None,
                    Value::Map(m) if m.is_empty() => None,
                    Value::Map(m) => Some(m),
                    _ => return Some(Value::Undef),
                }
            };

            let mut weighted_xyz = [0.0_f64; 3];
            let mut total_density = 0.0_f64;
            for body in snap_bodies {
                let body_map = match body {
                    Value::Map(b) => b,
                    _ => return Some(Value::Undef),
                };
                let wt = match body_map.get(&Value::String("world_transform".to_string())) {
                    Some(v) => v,
                    None => return Some(Value::Undef),
                };
                let xyz = match world_transform_translation(wt) {
                    Some(t) => t,
                    None => return Some(Value::Undef),
                };

                // Resolve this body's density.  Uniform fallback when
                // densities_map is None (no arg / Undef / empty Map) OR
                // when this body's id isn't a key in the populated Map
                // (partial map → 1.0 for absent ids per spec §13.3).
                // Non-numeric density values reject the whole call.
                let id = match body_map.get(&Value::String("id".to_string())) {
                    Some(v) => v,
                    None => return Some(Value::Undef),
                };
                let density = match densities_map.and_then(|m| m.get(id)) {
                    None => 1.0_f64,
                    Some(Value::Real(r)) => *r,
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Scalar { si_value, .. }) => *si_value,
                    Some(_) => return Some(Value::Undef),
                };
                if !density.is_finite() {
                    return Some(Value::Undef);
                }
                if density < 0.0 {
                    return Some(Value::Undef);
                }
                for i in 0..3 {
                    weighted_xyz[i] += density * xyz[i];
                }
                total_density += density;
            }
            // Total density of zero (e.g., user supplies all-zero
            // densities) is a divide-by-zero — return Undef.  The
            // uniform default never hits this branch (every body
            // contributes 1.0).
            if total_density == 0.0 {
                return Some(Value::Undef);
            }
            // total_density > 0 is guaranteed: snap_bodies is non-empty,
            // negative densities are rejected per-body above, and the
            // all-zero case is caught by the total_density == 0.0 check.
            let com = [
                weighted_xyz[0] / total_density,
                weighted_xyz[1] / total_density,
                weighted_xyz[2] / total_density,
            ];
            make_length_point3(com)
        }
        "bounding_box" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() == 1                       → arity guard
            //   args[0] is Map with kind="snapshot"   → snapshot guard
            // v0.1 semantic: AABB of per-body world-frame ORIGINS
            // (translation of each body's `world_transform`). This is
            // a point-mass approximation — the real volumetric AABB
            // requires OCCT (`BRepBndLib::Add`), scope of FFI task
            // #2530. Empty Snapshot → Undef (no points to envelope).
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            let snap_bodies = match snapshot_bodies(&args[0]) {
                Some(b) => b,
                None => return Some(Value::Undef),
            };
            if snap_bodies.is_empty() {
                return Some(Value::Undef);
            }

            let mut min_xyz = [f64::INFINITY; 3];
            let mut max_xyz = [f64::NEG_INFINITY; 3];
            for body in snap_bodies {
                let body_map = match body {
                    Value::Map(b) => b,
                    _ => return Some(Value::Undef),
                };
                let wt = match body_map.get(&Value::String("world_transform".to_string())) {
                    Some(v) => v,
                    None => return Some(Value::Undef),
                };
                let xyz = match world_transform_translation(wt) {
                    Some(t) => t,
                    None => return Some(Value::Undef),
                };
                for i in 0..3 {
                    if xyz[i] < min_xyz[i] {
                        min_xyz[i] = xyz[i];
                    }
                    if xyz[i] > max_xyz[i] {
                        max_xyz[i] = xyz[i];
                    }
                }
            }

            let mut m = BTreeMap::new();
            m.insert(
                Value::String("max".to_string()),
                make_length_point3(max_xyz),
            );
            m.insert(
                Value::String("min".to_string()),
                make_length_point3(min_xyz),
            );
            Value::Map(m)
        }
        // ── Kinematic-query stubs (task 2531) ──────────────────────────────
        // The kernel-aware dispatch lives in
        // `reify_eval::geometry_ops::try_eval_kinematic_query` and is
        // invoked as a post-process from `engine_build.rs`.  These
        // value-level stubs only validate arity + arg shape (snapshot kind,
        // Int ids).  A successful validation returns `Value::Undef` — the
        // post-process overwrites the Undef cell with the kernel-resolved
        // value (a `Value::List` of pairs, `Value::Bool`, or
        // length-dimensioned `Value::Scalar` respectively). When the
        // dispatch falls through (no kernel, unsupported arg shape), the
        // cell stays at `Value::Undef`.
        //
        // FK world_transform (task 3906 T8): the post-process applies each
        // body's `world_transform` to its OCCT shape via
        // `GeometryOp::ApplyTransform` before issuing the `Distance` probe,
        // so distance/interference queries operate on FK-posed geometry.
        // Identity transforms short-circuit to the raw source handle (no
        // kernel op).
        "interferes" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() == 1                       → arity guard
            //   args[0] is Map with kind="snapshot"   → snapshot guard
            if args.len() != 1 {
                return Some(Value::Undef);
            }
            if snapshot_bodies(&args[0]).is_none() {
                return Some(Value::Undef);
            }
            Value::Undef
        }
        "interferes_with" | "min_clearance" => {
            // Validation surface (each guard short-circuits to Undef):
            //   args.len() == 3                       → arity guard
            //   args[0] is Map with kind="snapshot"   → snapshot guard
            //   args[1] is Value::Int                 → id-type guard
            //   args[2] is Value::Int                 → id-type guard
            if args.len() != 3 {
                return Some(Value::Undef);
            }
            if snapshot_bodies(&args[0]).is_none() {
                return Some(Value::Undef);
            }
            if !matches!(&args[1], Value::Int(_)) {
                return Some(Value::Undef);
            }
            if !matches!(&args[2], Value::Int(_)) {
                return Some(Value::Undef);
            }
            Value::Undef
        }
        _ => return None,
    })
}

/// Body ids of the PARENT-CONFLICT closing bodies recorded in `loop_closures`.
///
/// `walk_fk` composes exactly these bodies' `pose` off `T(body.parent)` instead
/// of `T(at)` — the rigid-tie rule `T_tree(at) == T(parent) ∘ pose` that task
/// 7186 gave a closing edge. Membership is read from the closure
/// RECORD rather than inferred from a `joint_parents` disagreement; the walk-site
/// comment records the cycle-body shape that makes the inference unsound.
///
/// **Branch discriminator.** [`closing_side_contains_closing_joint`] — the SPOT
/// this shares with `mechanism_loop_closure_chains`, so a record classified
/// `Cycle` there is never given the rigid-tie frame here. A record qualifies iff
/// `path_b` does NOT contain `closing_joint` anywhere. Three shapes are
/// therefore excluded, and each is excluded correctly:
///
/// - The cycle / self-loop branch of `append_body`, which appends the closing
///   joint to `path_b` as a tail marker.
/// - The ANCESTOR case: a parent-conflict edge whose `at` lies on `parent`'s
///   ancestor walk, so `path_b` passes THROUGH the closing joint mid-walk
///   (`body(m,A,j1,world); body(m,B,j2,j1); body(m,C,j1,j2)` → `path_b =
///   [world, j1, j2]`, `closing_joint = j1`). One joint would carry two
///   independent values — `chain_a` resolves it while `chain_b` iterates it as
///   a free variable — so whatever frame a solve lands on is meaningless, and
///   the body is deliberately left on the pre-7186 `T(at)` composition rather
///   than tied to it. (This module does NOT filter such a record out of the
///   solve: the arm above feeds every `loop_closures` entry to
///   `extract_loop_closure_chains` + `solve_loop_closure`. The
///   `WellFormed`/`Cycle` split is advisory here; only
///   `reify-constraints` consumes it as a filter.) Pinned by
///   `snapshot_ancestor_parent_conflict_body_keeps_its_own_frame`.
/// - `parent == at` with an identity pose (a self-parented edge whose `at`
///   already has a different tree parent). Harmless: `T(parent) == T(at)`
///   there, so both compositions agree.
///
/// Malformed records (non-Map, or missing `body_id` / `closing_joint` /
/// `path_b`) are skipped rather than rejected — an unrecognised record simply
/// leaves its body on the default `T(at)` composition, which is what every
/// pre-7186 body used.
///
/// `path_b` is normalised through [`strip_world_sentinel`] first, the same
/// gate `mechanism_loop_closure_chains` applies before it classifies. Sharing
/// the PRECONDITION and not just the predicate body is what makes the two
/// call sites agree: a record the solver rejects outright (a `path_b` shorter
/// than two entries, or one that does not head with the world sentinel) is
/// skipped here too, rather than putting its body on a rigid-tie frame no
/// solve ever enforced.
fn parent_conflict_closing_body_ids(loop_closures: &[Value]) -> BTreeSet<Value> {
    let mut ids = BTreeSet::new();
    for record in loop_closures {
        let Value::Map(r) = record else { continue };
        let (Some(body_id), Some(closing_joint), Some(Value::List(path_b))) = (
            r.get(&Value::String("body_id".to_string())),
            r.get(&Value::String("closing_joint".to_string())),
            r.get(&Value::String("path_b".to_string())),
        ) else {
            continue;
        };
        let Some(chain_b) = strip_world_sentinel(path_b) else {
            continue;
        };
        if !closing_side_contains_closing_joint(&chain_b, closing_joint) {
            ids.insert(body_id.clone());
        }
    }
    ids
}

/// FK walk over every body in a Mechanism's `bodies` list, returning the
/// per-body snapshot record vector.  Encapsulates the FK loop the
/// `eval_snapshot::"snapshot"` arm runs once for the cold first-pass
/// FK and again, after the closed-chain solver step (task 2678 step-4),
/// with synthesized bindings replacing the user bindings.
///
/// Returns `None` when any body's FK walk fails — propagated up to the
/// caller's `Value::Undef` result.  The cache is local to this call,
/// so the synthesized-bindings re-walk gets a clean memoization slate
/// (preventing the cold-walk's midpoint-derived world transforms from
/// leaking into the warm-walk's solver-derived chain).
///
/// `closing_body_ids` comes from [`parent_conflict_closing_body_ids`] and
/// selects which bodies take the rigid-tie base frame; pass an empty set for
/// an open-chain mechanism.
fn walk_fk(
    bodies: &[Value],
    joint_parents: &BTreeMap<Value, Value>,
    closing_body_ids: &BTreeSet<Value>,
    bindings: &[Value],
) -> Option<Vec<Value>> {
    let mut cache: BTreeMap<Value, Value> = BTreeMap::new();
    let mut snapshot_bodies = Vec::with_capacity(bodies.len());
    for body_value in bodies {
        let body_map = match body_value {
            Value::Map(b) => b,
            _ => return None,
        };
        let id = body_map.get(&Value::String("id".to_string()))?.clone();
        let solid = body_map.get(&Value::String("solid".to_string()))?.clone();
        let at = body_map.get(&Value::String("at".to_string()))?.clone();
        let pose = body_map.get(&Value::String("pose".to_string()))?.clone();

        // Which frame this body's pose offsets FROM.
        //
        // A PARENT-CONFLICT CLOSING body offsets from `T(body.parent)`, not
        // `T(at)`, because `append_body` records the closing edge as a rigid
        // 0-DOF TIE `parent --pose--> at` whose residual is
        // `T_tree(at) == T(parent) ∘ pose`. Composing `T(parent) ∘ pose` here
        // makes FK and the residual THE SAME composition: the body is placed on
        // chain_b's terminal frame, which equals chain_a's terminal
        // `T_tree(at)` exactly when the closure is satisfied. It therefore
        // always rides a frame the solve enforced, and on non-convergence
        // lands on the closure side rather than somewhere neither chain
        // describes. Offsetting from `T(at)` instead applies `pose` a SECOND
        // time — it is already inside the residual that placed `at`.
        //
        // Membership in `closing_body_ids` is the whole test. Inferring it from
        // a `joint_parents` disagreement instead would be unsound: a cycle body
        // acquires one RETROACTIVELY when a later open `body()` call registers
        // a tree parent for its `at`, and composing it off that parent would
        // silently move a body whose closure is a non-solver-feedable `Cycle`.
        // Pinned by
        // `snapshot_cycle_body_keeps_its_own_frame_after_later_tree_registration`.
        //
        // Membership IMPLIES the `joint_parents` disagreement, so the walk
        // below does not re-check it: `append_body` reaches its
        // parent-conflict arm only when the spanning tree already holds a
        // different parent for `at` (the body record keeps user intent, the
        // tree keeps the first-recorded edge — see `make_body_record`'s doc
        // note in mechanism.rs), and nothing rewrites `joint_parents[at]`
        // afterwards.
        //
        // A closing body ALWAYS carries a `parent` key — `make_body_record`
        // writes all five fields unconditionally — so the `?` below is not a
        // fallback but a rejection: a record missing it is a hand-built Map,
        // and it collapses the whole mechanism to `Undef` on the SHIPPED path
        // rather than only under `debug_assertions`. Silently falling back to
        // `T(at)` there would apply `pose` twice relative to the residual that
        // placed it — the silent-geometry class this rule exists to remove.
        //
        // EVERY other body keeps the plain `T(at)` composition: open-chain
        // bodies carry no closure record, and every body whose record
        // `mechanism_loop_closure_chains` calls `Cycle` — the cycle /
        // self-loop branch AND the ancestor case — is excluded by
        // `parent_conflict_closing_body_ids`, because both read the same
        // `closing_side_contains_closing_joint` predicate.
        let closing_parent = if closing_body_ids.contains(&id) {
            Some(body_map.get(&Value::String("parent".to_string()))?.clone())
        } else {
            None
        };

        // Walk the parent chain ancestor-ward to compute the frame this
        // body's `pose` offsets from — `T(body.parent)` for a parent-conflict
        // closing body, `T(at)` for every other body.
        let base_world = match &closing_parent {
            // The world sentinel as a closing body's `parent` is a shape
            // `body()` cannot produce: the builder rejects a world-parented
            // closing edge outright with `error = "world_parented_closure"`
            // (mechanism.rs), and the world sentinel is never a key in
            // `joint_parents`. Reaching this arm means a hand-built mechanism
            // Map carrying a record the builder would have refused.
            //
            // REJECTED, not composed off a bare identity. Such a record's
            // `path_b` is `[world]` alone, which `strip_world_sentinel` also
            // rejects, so the solver enforced NO closure for this body and
            // there is no "frame the solve enforced" to land on. An identity
            // would place the body at the world origin inside a normal-looking
            // Snapshot — the silent geometry this module's rules exist to
            // remove. Pinned by
            // `snapshot_world_parented_closing_body_is_undef`.
            Some(p) if is_world(p) => return None,

            // A REAL joint that was never registered as anyone's `at`.
            // `body()` validates only that `parent` IS a joint value
            // (mechanism.rs), not that it is registered, so
            // `body(m, "C", j2, j3)` with `j3` unused as an `at` builds
            // cleanly — see `non_world_parented_closing_edge_still_records`.
            //
            // Root it at the identity (it has no ancestors to walk) and then
            // compose ITS OWN transform. The second half is what makes this
            // agree with the residual: `walk_to_world` yields just `[parent]`
            // for an unregistered parent, so `chain_b == [parent]` and
            // `chain_transform` (loop_closure.rs) seeds at the identity and
            // composes `transform_at(parent, ..)`. Its terminal frame is
            // `T(parent)`, NEVER `I`; a bare identity here would place the
            // closing body a whole `T(parent)` away from the frame the
            // residual enforced. Pinned by
            // `snapshot_closing_edge_on_unregistered_parent_rides_that_parent_frame`.
            //
            // Not `joint_world_transform`: its leading `joint_parents.get(..)?`
            // would return None and collapse the WHOLE mechanism's snapshot to
            // `Value::Undef`. Teaching that function to treat a missing entry
            // as an implicit world root would unify the two, but it also
            // changes the `None` arm below, where cycle / self-loop bodies rely
            // on the `?` to reject.
            //
            // Deliberately uncached: this leaf is computed once per body, and
            // inserting a world-rooted entry under `p` would teach
            // `joint_world_transform` to resolve a joint it rejects by design.
            Some(p) if !joint_parents.contains_key(p) => joint_local_transform(p, bindings)?,
            // `body.parent` is a real joint with its own spanning-tree entry,
            // so this is a normal cached walk — no new recursion hazard, and
            // the shared `cache` stays valid because it is keyed on joints,
            // not bodies.
            Some(p) => joint_world_transform(p, joint_parents, bindings, &mut cache)?,
            None => joint_world_transform(&at, joint_parents, bindings, &mut cache)?,
        };

        // body's world_transform = T_base_world ∘ pose.
        let world_transform = eval_builtin("transform_compose", &[base_world, pose.clone()]);
        if world_transform.is_undef() {
            return None;
        }

        // Carry through `derived_mass_props` baked by the build-time mechanism-mass
        // derivation pass (task 4472) so that snapshot consumers and sibling 4471
        // snapshot-CoM can read it without re-querying the kernel.
        let derived_mass_props = body_map
            .get(&Value::String("derived_mass_props".to_string()))
            .cloned();

        snapshot_bodies.push(make_snapshot_body_record(
            id,
            solid,
            pose,
            world_transform,
            derived_mass_props,
        ));
    }
    Some(snapshot_bodies)
}

/// Extract the three SI-unit translation components from a `Value::Transform`.
///
/// Returns `None` (which callers map to `Value::Undef`) when:
/// - `t` is not a `Value::Transform`,
/// - `translation` is not a `Value::Vector` of exactly three components, or
/// - any component is non-numeric (e.g., a String) or non-finite.
///
/// The components' carried dimensions are NOT validated here — the FK
/// walk produces world transforms via `transform_compose`, which
/// preserves the LENGTH dimension on the translation vector.  This
/// helper is local to snapshot.rs because `geometry.rs::decompose_transform`
/// is private to that module; duplicating the destructure-and-validate
/// pattern keeps the FK accessors decoupled from geometry's internals.
fn world_transform_translation(t: &Value) -> Option<[f64; 3]> {
    let translation = match t {
        Value::Transform { translation, .. } => translation.as_ref(),
        _ => return None,
    };
    let comps = match translation {
        Value::Vector(c) if c.len() == 3 => c,
        _ => return None,
    };
    let read = |v: &Value| -> Option<f64> {
        let f = match v {
            Value::Real(r) => *r,
            Value::Scalar { si_value, .. } => *si_value,
            _ => return None,
        };
        if f.is_finite() { Some(f) } else { None }
    };
    Some([read(&comps[0])?, read(&comps[1])?, read(&comps[2])?])
}

/// Build a `Value::Point` of three LENGTH-dimensioned scalars from
/// raw f64 SI components (metres).  Mirrors the Point3<Length>
/// shape produced by `Value::length` / `point3(...)`.
fn make_length_point3(xyz: [f64; 3]) -> Value {
    Value::Point(vec![
        Value::length(xyz[0]),
        Value::length(xyz[1]),
        Value::length(xyz[2]),
    ])
}

/// Apply a body's full world_transform (rotation + translation) to a
/// com offset given in the body's local frame, returning the world-frame
/// position of the centre of mass.
///
/// Computation: `R_world · com + t_world`.
///
/// Reuses the existing `transform_compose` builtin (geometry.rs:810) to
/// avoid duplicating quaternion-rotate math.  `transform_compose(A, B)`
/// returns `(R_A · R_B, R_A · t_B + t_A)`.  Composing `world_transform`
/// with a pure-translation transform whose translation = LENGTH-vector(com)
/// yields a transform whose translation equals `R_world · com + t_world`.
/// We then extract that translation via `world_transform_translation`.
///
/// Returns `None` when:
/// - `world_transform` is not a valid `Value::Transform`, or
/// - `transform_compose` returns `Value::Undef` (malformed inputs), or
/// - the composed translation contains non-finite components.
fn world_apply_point(world_transform: &Value, com: [f64; 3]) -> Option<[f64; 3]> {
    // Build a pure-translation transform: identity rotation + com-as-LENGTH-Vector.
    let com_xform = Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(Value::Vector(vec![
            Value::length(com[0]),
            Value::length(com[1]),
            Value::length(com[2]),
        ])),
    };
    // compose: (R_world·I, R_world·com + t_world) = (R_world, R_world·com + t_world)
    let composed = eval_builtin("transform_compose", &[world_transform.clone(), com_xform]);
    if composed.is_undef() {
        return None;
    }
    // Extract the translation = R_world·com + t_world.
    world_transform_translation(&composed)
}

// ── Explicit-mass rung for center_of_mass (task 4471) ────────────────────

/// Canonical per-body resolution predicate shared by [`explicit_mass_weighted_com`]
/// and [`diagnose`].
///
/// Returns `true` when [`resolve_body_mass`] reports this body as carrying
/// explicit or build-baked mass (rung a: `MassProperties` solid; rung b:
/// `derived_mass_props`).  Both the compute helper and the diagnose hook must
/// agree on what "resolved" means so the mixed-case detection in `diagnose`
/// exactly mirrors the all-or-nothing gate in the rung — this single function
/// is the single source of truth for that agreement.
fn body_mass_resolved(body: &Value) -> bool {
    resolve_body_mass(body).is_some()
}

/// Result of attempting to compute a mass-weighted COM from explicit masses.
///
/// Used by [`explicit_mass_weighted_com`] to signal which branch the
/// `center_of_mass` arm should take:
/// - `Resolved(point)` — every body's mass was resolvable, total mass > 0,
///   all world_transforms valid → the mass-weighted COM as a `Value::Point`.
/// - `Degenerate` — every body resolved but total mass ≤ 0 / non-finite, or
///   a field was malformed → `Value::Undef` (mirrors legacy `total_density==0`).
/// - `Fallback` — ≥1 body unresolved → drop through to the unchanged legacy
///   density-weighted centroid path.
enum MassRung {
    Resolved(Value),
    Degenerate,
    Fallback,
}

/// Attempt to compute a mass-weighted `center_of_mass` using explicit mass
/// information on each snapshot body.
///
/// For each body:
/// - Call [`resolve_body_mass`] — `None` ⇒ return [`MassRung::Fallback`]
///   immediately (all-or-nothing: a single unresolved body drops the whole
///   call to the legacy density path).
/// - Extract `mass` and `com` via [`MassProperties::from_value`] — failure,
///   or `!mass.is_finite() || mass < 0.0` ⇒ [`MassRung::Degenerate`].
/// - Read the body's `"world_transform"` map key and accumulate
///   `weighted[i] += mass × world_apply_point(wt, com)[i]`
///   (full R·com + t — honors rotation); missing/bad
///   `world_transform` or failed compose ⇒ [`MassRung::Degenerate`].
///
/// After the loop:
/// - `!total.is_finite() || total <= 0.0` ⇒ [`MassRung::Degenerate`].
/// - Otherwise ⇒ [`MassRung::Resolved`]`(make_length_point3([weighted[i]/total]))`.
fn explicit_mass_weighted_com(snap_bodies: &[Value]) -> MassRung {
    let mut weighted = [0.0_f64; 3];
    let mut total = 0.0_f64;

    for body in snap_bodies {
        // Rung resolution — uses the same predicate as `diagnose` via
        // `body_mass_resolved`; here we also need the resolved `Value` so we
        // call `resolve_body_mass` directly rather than the boolean wrapper.
        let mp = match resolve_body_mass(body) {
            Some(v) => v,
            None => return MassRung::Fallback, // !body_mass_resolved(body)
        };

        // Extract scalar mass and com offset (SI metres).
        let MassProperties { mass, com, .. } = match MassProperties::from_value(&mp) {
            Some(t) => t,
            None => return MassRung::Degenerate,
        };

        // Guard: mass must be finite and non-negative.
        if !mass.is_finite() || mass < 0.0 {
            return MassRung::Degenerate;
        }

        // Apply the FULL world_transform (rotation + translation) to the
        // body's com offset: world_pos = R_world · com + t_world.
        let body_map = match body {
            Value::Map(m) => m,
            _ => return MassRung::Degenerate,
        };
        let wt = match body_map.get(&Value::String("world_transform".to_string())) {
            Some(v) => v,
            None => return MassRung::Degenerate,
        };
        let origin = match world_apply_point(wt, com) {
            Some(xyz) => xyz,
            None => return MassRung::Degenerate,
        };

        for i in 0..3 {
            weighted[i] += mass * origin[i];
        }
        total += mass;
    }

    // Degenerate: zero or invalid total mass.
    if !total.is_finite() || total <= 0.0 {
        return MassRung::Degenerate;
    }

    MassRung::Resolved(make_length_point3([
        weighted[0] / total,
        weighted[1] / total,
        weighted[2] / total,
    ]))
}

/// Extract the `bodies` list from a Snapshot Map, validating the
/// `kind="snapshot"` discriminant.  Returns `None` for any non-Map,
/// non-Snapshot, or malformed Snapshot (missing/non-List `bodies`
/// field).  Used by the accessor arms of `eval_snapshot` to share
/// the same validation predicate.
fn snapshot_bodies(snap: &Value) -> Option<&[Value]> {
    let map = match snap {
        Value::Map(m) => m,
        _ => return None,
    };
    if map.get(&Value::String("kind".to_string())) != Some(&Value::String("snapshot".to_string())) {
        return None;
    }
    match map.get(&Value::String("bodies".to_string())) {
        Some(Value::List(b)) => Some(b.as_slice()),
        _ => None,
    }
}

/// Build the canonical empty Snapshot `Value::Map`.
///
/// Shape (alphabetical key order, matching `BTreeMap` iteration):
/// - `bodies` → `Value::List(vec![])`
/// - `free_values` → `Value::List(vec![])`
/// - `kind` → `Value::String("snapshot")`
///
/// Never singular — an empty-bodies mechanism has no `loop_closures` to
/// solve — so `is_singular` is omitted (see [`make_snapshot`]).
fn make_empty_snapshot() -> Value {
    make_snapshot(Vec::new(), Vec::new(), false)
}

/// Build a Snapshot `Value::Map` carrying the supplied list of
/// per-body world-transform records and the per-loop converged
/// free-variable values from the loop-closure solver.
///
/// `free_values` is the carrier that lets sweep's warm-start path
/// round-trip the previous step's solver state into the next step
/// via the optional 3rd arg to `snapshot()` (task 2678 step-8).
/// Open-chain callers pass `Vec::new()` for shape stability — the
/// `free_values` key is always present, just with an empty outer
/// List for mechanisms that have no `loop_closures` records.
///
/// `is_singular` (task 3580): when `true`, bakes an
/// `is_singular = Value::Bool(true)` key onto the Snapshot Map, signalling
/// that ≥1 loop's solve outcome was `NewtonOutcome::Singular` (rank-
/// deficient Jacobian). The key is OMITTED (never set to `Bool(false)`)
/// when `is_singular` is `false` — minimal blast radius, since no
/// pre-existing Snapshot fixture is singular and every consumer reads
/// specific keys rather than asserting the full key set.
fn make_snapshot(bodies: Vec<Value>, free_values: Vec<Value>, is_singular: bool) -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("bodies".to_string()), Value::List(bodies));
    m.insert(
        Value::String("free_values".to_string()),
        Value::List(free_values),
    );
    if is_singular {
        m.insert(Value::String("is_singular".to_string()), Value::Bool(true));
    }
    m.insert(
        Value::String("kind".to_string()),
        Value::String("snapshot".to_string()),
    );
    Value::Map(m)
}

/// Build a snapshot body record `Value::Map` with either a four-key layout
/// `id`, `pose`, `solid`, `world_transform` (alphabetical, matching
/// `BTreeMap` iteration) or a five-key layout that also includes
/// `derived_mass_props` when `Some` is provided. Mirrors `make_body_record`
/// in mechanism.rs but adds the FK-derived `world_transform` and drops
/// `at`/`parent` (those belong to the source mechanism, not the snapshot).
///
/// The optional `derived_mass_props` is the build-time-baked `MassProperties`
/// StructureInstance written by the mechanism-mass derivation pass (task 4472).
/// Pass `None` to produce the canonical 4-key record; pass `Some(v)` to carry
/// the derived field through into the snapshot body record.
fn make_snapshot_body_record(
    id: Value,
    solid: Value,
    pose: Value,
    world_transform: Value,
    derived_mass_props: Option<Value>,
) -> Value {
    let mut b = BTreeMap::new();
    b.insert(Value::String("id".to_string()), id);
    b.insert(Value::String("pose".to_string()), pose);
    b.insert(Value::String("solid".to_string()), solid);
    b.insert(
        Value::String("world_transform".to_string()),
        world_transform,
    );
    if let Some(mp) = derived_mass_props {
        b.insert(Value::String("derived_mass_props".to_string()), mp);
    }
    Value::Map(b)
}

/// Compute the world-frame transform of a joint by walking the
/// `joint_parents` chain ancestor-ward to the world sentinel and
/// folding `transform_at(joint_k, value_for(joint_k))` into a running
/// composition.
///
/// Returns `None` on any of:
///   - a joint along the chain has no resolvable motion value (no
///     binding entry and the midpoint fallback is not yet wired in
///     this step — added in step 12),
///   - `transform_at` or `transform_compose` returns Undef.
///
/// Cycle safety lives upstream in `mechanism::body()`, which rejects
/// any edge that would close a chain — every `joint_parents` Map a
/// well-formed mechanism produces is acyclic, so this recursion
/// terminates without an explicit depth counter.
///
/// Memoizes per-joint results in `cache` so a chain shared by many
/// bodies is O(D + N) instead of O(D·N). Keys are joint Map values
/// themselves — equal joints share a cache entry by `Value::Eq`.
/// The constant factor on `cache.get`/`cache.insert` is the cost of
/// a structural Ord comparison + clone of the joint Map — acceptable
/// for v0.1's small chain depths; revisit with hash- or Rc-identity
/// keys if profiling shows this hot.
fn joint_world_transform(
    joint: &Value,
    joint_parents: &BTreeMap<Value, Value>,
    bindings: &[Value],
    cache: &mut BTreeMap<Value, Value>,
) -> Option<Value> {
    // Cache hit: return the memoized world transform directly.
    if let Some(cached) = cache.get(joint) {
        return Some(cached.clone());
    }

    // Resolve this joint's parent in the recorded `joint_parents` map.
    // A missing entry means the joint was never registered as an `at`
    // value — defence-in-depth, not reachable for joints in
    // mechanism's `bodies` list (every body's `at` joint has its
    // parent recorded by `append_body`).
    let parent = joint_parents.get(joint)?;

    // Compute the parent's world transform first (recursive walk).
    // The world sentinel is the chain's terminator: its world frame
    // is the SE(3) identity.
    let parent_world = if is_world(parent) {
        eval_builtin("transform3_identity", &[])
    } else {
        joint_world_transform(parent, joint_parents, bindings, cache)?
    };
    if parent_world.is_undef() {
        return None;
    }

    // Compose: T_joint_world = T_parent_world ∘ T_joint_local.
    let t_local = joint_local_transform(joint, bindings)?;
    let t_world = eval_builtin("transform_compose", &[parent_world, t_local]);
    if t_world.is_undef() {
        return None;
    }

    cache.insert(joint.clone(), t_world.clone());
    Some(t_world)
}

/// A single joint's LOCAL transform: `transform_at(joint, value_for(joint))`.
///
/// SPOT for the leaf every base-frame walk in this module ends on — the
/// ancestor-ward recursion in [`joint_world_transform`] and the
/// unregistered-closing-parent arm of [`walk_fk`], which has no ancestors to
/// walk and IS this leaf.
///
/// PRD §7.2 no-bypass invariant (route 2): the per-joint transform MUST route
/// through `transform_at` and MUST NOT be reconstructed from the joint Map's
/// fields directly. `transform_at` applies the `origin` pre-compose uniformly,
/// so any pivot offset is baked in automatically. Verified behaviourally by
/// `joint_world_transform_offset_equals_transform_at_route2` and
/// `snapshot_analytic_two_link_offset_chain_world_transform`.
///
/// Returns `None` when the joint has no resolvable motion value, or when
/// `transform_at` rejects the joint/value pair.
fn joint_local_transform(joint: &Value, bindings: &[Value]) -> Option<Value> {
    let motion_value = value_for(joint, bindings)?;
    let t_local = eval_builtin("transform_at", &[joint.clone(), motion_value]);
    if t_local.is_undef() {
        return None;
    }
    Some(t_local)
}

/// Look up the motion value for `joint` in a bindings list.
///
/// Resolution order:
/// 1. **Direct binding** — linear scan; first match by structural
///    `Value::Eq` on the binding's `joint` field wins.
/// 2. **Coupling-tracks-parent** — when `joint` is a coupling and isn't
///    directly bound, recurse on the coupling's `parent` joint.  This
///    realises the kinematic-constraint semantic that a coupling's
///    "free variable" is its parent's free variable: the user binds
///    only the parent (the actual degree of freedom) and the coupling
///    tracks it through the ratio/offset applied by `transform_at`'s
///    coupling arm. Without this recursion, `transform_at(coupling,
///    midpoint_of_parent_range)` would surface a constant offset
///    that breaks counter-mass-balance stationarity (PRD task 6
///    acceptance test).
/// 3. **Range-midpoint fallback** — when neither the joint nor any
///    coupling ancestor is bound, fall back to the joint's range
///    midpoint via [`joint_range_midpoint`] (per spec §13.3).  The
///    resulting f64 (in SI units) is wrapped back into a dimensioned
///    `Value::length` / `Value::angle` via [`wrap_midpoint_for_joint`]
///    so it round-trips through `transform_at`'s `length_input` /
///    `trig_input` checks.
///
/// Returns `None` only when the joint is non-Map, lacks a range, or
/// has an unbounded range — `joint_range_midpoint` already filters
/// those.  The FK walk's caller maps `None` to `Value::Undef`.
///
/// Defensive against malformed binding entries (non-Map, missing
/// `joint`/`value` keys): such entries are skipped, not failed-on.
fn value_for(joint: &Value, bindings: &[Value]) -> Option<Value> {
    // 1. Direct binding by structural Value::Eq on the joint Map.
    for entry in bindings {
        let map = match entry {
            Value::Map(m) => m,
            _ => continue,
        };
        if map.get(&Value::String("joint".to_string())) == Some(joint)
            && let Some(v) = map.get(&Value::String("value".to_string()))
        {
            return Some(v.clone());
        }
    }
    // 2. Coupling-tracks-parent: when this joint is a coupling and
    //    isn't directly bound, look up the parent's value.  This
    //    expresses the design intent that the user binds the actual
    //    degree of freedom (the parent), and the coupling derives its
    //    motion via the ratio/offset applied downstream by
    //    `transform_at`'s coupling arm.  Termination is guaranteed:
    //    `couple` rejects coupling parents at construction, so the
    //    recursion bottoms out at depth 1 in a prismatic/revolute
    //    parent, where direct-binding lookup or midpoint fallback
    //    settles the value.
    if let Value::Map(map) = joint
        && map.get(&Value::String("kind".to_string()))
            == Some(&Value::String("coupling".to_string()))
        && let Some(parent) = map.get(&Value::String("parent".to_string()))
    {
        return value_for(parent, bindings);
    }
    // 2b. Zero-DOF `fixed` joint: no motion variable to bind. The
    //     range-midpoint fallback below returns None for `fixed` (per
    //     `joint_range_midpoint`'s `"fixed" => None` arm — empty free-
    //     variable space). Without this arm the FK walk would surface
    //     `Some(Value::Undef)` for any chain through a fixed joint and
    //     `snapshot()` would collapse to `Value::Undef`, blocking
    //     task 2531's interferes / min_clearance acceptance test which
    //     uses `fixed()` for sub-assembly grouping. The sentinel value
    //     is unused: `transform_at`'s `"fixed"` arm ignores the second
    //     argument and unconditionally returns the identity transform
    //     (kept defensively against `Value::Undef`, see joints.rs:172).
    //     `Value::Real(0.0)` matches the minimal-value style used by
    //     the `motion_vars_for_joint` fixture's `"fixed"` arm.
    if let Value::Map(map) = joint
        && map.get(&Value::String("kind".to_string())) == Some(&Value::String("fixed".to_string()))
    {
        return Some(Value::Real(0.0));
    }
    // 3. Range-midpoint fallback (spec §13.3).
    // KCC-γ: joint_range_midpoint now returns Option<JointValue>; the
    // single-DOF wrap path here extracts the Scalar f64 and re-wraps via
    // the kind-specific dimensioned constructor.  Multi-DOF wrapping is
    // deferred to step-10's `wrap_jointvalue_for_joint` helper which the
    // closed-chain post-process loop in this file will consume.
    let mid_jv = joint_range_midpoint(joint)?;
    match mid_jv {
        crate::loop_closure_value::JointValue::Scalar(mid_si) => {
            wrap_midpoint_for_joint(joint, mid_si)
        }
        _ => None,
    }
}

/// Wrap a midpoint f64 (in SI units) back into a dimensioned `Value`
/// based on the joint's underlying kind.
///
/// - `prismatic` → `Value::length(mid_si)` (metres)
/// - `revolute`  → `Value::angle(mid_si)`  (radians)
///
/// Returns `None` for non-Map joints, missing `kind`, or unknown kinds —
/// symmetric with `joint_range_midpoint`'s defensive failure modes.
fn wrap_midpoint_for_joint(joint: &Value, mid_si: f64) -> Option<Value> {
    let map = match joint {
        Value::Map(m) => m,
        _ => return None,
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return None,
    };
    match kind {
        "prismatic" => Some(Value::length(mid_si)),
        "revolute" => Some(Value::angle(mid_si)),
        // Couplings cannot reach this function under the documented call path:
        // `value_for` short-circuits coupling joints at the Coupling-tracks-parent
        // arm before ever reaching the joint_range_midpoint +
        // wrap_midpoint_for_joint fallback.  Any future caller that violates
        // this precondition is handled harmlessly by `_ => None`.
        //
        // 3-DOF planar joint: defense-in-depth explicit deferral arm.
        // Today this arm is unreachable from a planar joint: joint_range_midpoint
        // returns None for planar, and value_for only calls
        // wrap_midpoint_for_joint after joint_range_midpoint returns Some.
        // The explicit arm keeps the dispatch table symmetric across all kinds
        // in JOINT_KINDS, and is the documented breadcrumb when PRD v0.2 task 2
        // (#2670) extends joint_range_midpoint to return per-DOF defaults for planar.
        "planar" => None,
        _ => None,
    }
}

/// Wrap a converged `JointValue` back into the dimensioned `Value` shape
/// that `transform_at` consumes per joint kind (mirrors
/// `loop_closure::value_for_joint`).  Used by the closed-chain post-process
/// loop in `snapshot()` to bind the Newton solver's converged outputs back
/// into `synth_bindings` for the FK re-walk.
///
/// Per-kind surface contract:
///   * `prismatic`   ← `Scalar(s)`           → `Value::length(s)`
///   * `revolute`    ← `Scalar(s)`           → `Value::angle(s)`
///   * `coupling`    ← `Scalar(s)`           → delegates to parent kind
///   * `fixed`       ← any                   → `Value::Real(0.0)` sentinel
///   * `planar`      ← `Planar([x, y, θ])`   → `Value::List([length, length, angle])`
///   * `spherical`   ← `Sphere([w, x, y, z])` → `Value::Orientation { w, x, y, z }`
///   * `cylindrical` ← `Cyl([d, θ])`         → `Value::List([length, angle])`
///
/// Returns `None` for non-Map joints, missing `kind`, unknown kinds, or
/// when the `JointValue` variant does not match the joint kind.
///
/// KCC-γ step-10: added as the closed-chain post-process binding helper.
/// KCC-γ step-12: live caller is snapshot's closed-chain block, which
/// unflattens the converged Newton state via `unflatten_dofs(&x, &shapes)`
/// and wraps each per-free-joint JointValue back into the dimensioned
/// `Value` shape `transform_at` consumes.
fn wrap_jointvalue_for_joint(
    joint: &Value,
    jv: &crate::loop_closure_value::JointValue,
) -> Option<Value> {
    use crate::loop_closure_value::JointValue;
    let map = match joint {
        Value::Map(m) => m,
        _ => return None,
    };
    let kind = match map.get(&Value::String("kind".to_string())) {
        Some(Value::String(s)) => s.as_str(),
        _ => return None,
    };
    match (kind, jv) {
        ("prismatic", JointValue::Scalar(s)) => Some(Value::length(*s)),
        ("revolute", JointValue::Scalar(s)) => Some(Value::angle(*s)),
        ("coupling", JointValue::Scalar(s)) => {
            let parent_map = match map.get(&Value::String("parent".to_string())) {
                Some(Value::Map(pm)) => pm,
                _ => return None,
            };
            let parent_kind = match parent_map.get(&Value::String("kind".to_string())) {
                Some(Value::String(s)) => s.as_str(),
                _ => return None,
            };
            match parent_kind {
                "prismatic" => Some(Value::length(*s)),
                "revolute" => Some(Value::angle(*s)),
                _ => None,
            }
        }
        // 0-DOF — `transform_at("fixed", _)` ignores the value; sentinel
        // matches `value_for_joint`'s fixed arm and the `value_for`
        // fixed-joint binding established in this file.
        ("fixed", _) => Some(Value::Real(0.0)),
        ("planar", JointValue::Planar([x, y, theta])) => Some(Value::List(vec![
            Value::length(*x),
            Value::length(*y),
            Value::angle(*theta),
        ])),
        ("spherical", JointValue::Sphere([w, x, y, z])) => Some(Value::Orientation {
            w: *w,
            x: *x,
            y: *y,
            z: *z,
        }),
        ("cylindrical", JointValue::Cyl([d, theta])) => Some(Value::List(vec![
            Value::length(*d),
            Value::angle(*theta),
        ])),
        // Mismatched JointValue variant / joint kind
        _ => None,
    }
}

/// Build a binding `Value::Map` with the standard three-key layout:
/// `kind`, `joint`, `value` (alphabetical, matching `BTreeMap` iteration).
/// Mirrors `make_joint`/`make_coupling` in `joints.rs` and the kind-
/// discriminated Map convention used across the stdlib value types.
///
/// This is the INTERNAL binding constructor. It produces the identical Map
/// that the public `bind` builtin's happy path returns, but WITHOUT `bind`'s
/// user-input validation surface — notably the L1 non-driving-joint guard
/// (`is_driving_joint`, snapshot.rs `bind` arm), which rejects `coupling`/
/// `fixed` joints supplied by `.ri` authors. Internal callers that assemble
/// per-body / per-free-joint FK bindings (loop-closure free-joint synthesis at
/// [`snapshot`]'s closed-chain arm above, and `snapshot_for_sample` in
/// `dynamics::eval`) bind joints already validated upstream and MUST bypass
/// that guard — those joints legitimately include non-driving kinds, and
/// routing them through `bind` would yield `nondriving_joint` error Maps that
/// fail the `kind=="binding"` validation loop and collapse the snapshot to
/// `Undef`. `pub(crate)` so `dynamics::eval` can reach it.
pub(crate) fn make_binding(joint: Value, value: Value) -> Value {
    let mut m = BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("binding".to_string()),
    );
    m.insert(Value::String("joint".to_string()), joint);
    m.insert(Value::String("value".to_string()), value);
    Value::Map(m)
}

// ── Diagnostic hook: center_of_mass fallback (task 4471), snapshot binds ──

/// Diagnostic hook for `snapshot` and `center_of_mass`.
///
/// `snapshot` (PRD 5 boundary row B7): on a `Value::Undef` result, one
/// `DimensionedArgRejected` Error per binding whose value its joint refuses
/// by dimension, named `bindings[i].value`
/// ([`crate::loop_closure::binding_rejections`]). A correct snapshot is not
/// diagnosed.
///
/// `center_of_mass` — the fallback Warning:
///
/// Mirrors the `dfm::diagnose` / `flexure_diagnose` **both-path** pattern:
/// runs on both the success AND `Value::Undef` result paths (registered as
/// `emit_snapshot_diagnostics` in `reify-expr`, called immediately after
/// `emit_dfm_diagnostics` at `lib.rs:475`).
///
/// Returns a single `Severity::Warning` with code
/// [`DiagnosticCode::SnapshotCenterOfMassDensityFallback`] **only** in the
/// **mixed** case: at least one body resolves via [`resolve_body_mass`] AND at
/// least one does not.  The message names the first unresolved body's integer
/// id so authors can identify which body to annotate.
///
/// All other cases return an empty `Vec`:
/// - Any name other than `"snapshot"` / `"center_of_mass"`.
/// - `result` is `Value::Undef` (arity error, degenerate all-zero-mass path,
///   etc. — the explicit rung was used correctly or the call was invalid).
/// - All bodies are unresolved (pure-legacy — stays silent).
/// - All bodies are resolved (no fallback occurred).
pub fn diagnose(name: &str, args: &[Value], result: &Value) -> Vec<Diagnostic> {
    if name == "snapshot" {
        return match (result, args.get(1)) {
            (Value::Undef, Some(Value::List(bindings))) => {
                crate::loop_closure::binding_rejections(name, bindings)
            }
            _ => Vec::new(),
        };
    }
    if name != "center_of_mass" {
        return Vec::new();
    }
    // Undef result → arity error or degenerate explicit path — no fallback warning.
    if matches!(result, Value::Undef) {
        return Vec::new();
    }
    // Need at least one argument (the snapshot).
    let snap = match args.first() {
        Some(v) => v,
        None => return Vec::new(),
    };
    // Extract bodies — None or empty → nothing to diagnose.
    let bodies = match snapshot_bodies(snap) {
        Some(b) if !b.is_empty() => b,
        _ => return Vec::new(),
    };

    let mut any_resolved = false;
    let mut first_unresolved_id: Option<String> = None;

    for body in bodies {
        if body_mass_resolved(body) {
            any_resolved = true;
        } else if first_unresolved_id.is_none() {
            // Read the body's integer id for the diagnostic message.
            let id_str = match body {
                Value::Map(bm) => match bm.get(&Value::String("id".to_string())) {
                    Some(Value::Int(k)) => k.to_string(),
                    _ => "?".to_string(),
                },
                _ => "?".to_string(),
            };
            first_unresolved_id = Some(id_str);
        }
    }

    // Fire only in the mixed case (>=1 resolved AND >=1 unresolved).
    match (any_resolved, first_unresolved_id) {
        (true, Some(id)) => vec![
            Diagnostic::warning(format!(
                "center_of_mass: body '{id}' has no resolvable mass; falling back to \
                 legacy density-weighted centroid (explicit point_mass/mass_properties \
                 on other bodies ignored)"
            ))
            .with_code(DiagnosticCode::SnapshotCenterOfMassDensityFallback),
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
