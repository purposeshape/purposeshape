//! Kinematic distance queries (selector-resolution-factoring β, task 8748).
//!
//! The kinematic-constraint helpers `interferes`, `interferes_with` and
//! `min_clearance` over an FK snapshot, single and swept, answered through
//! the kernel's `GeometryQuery::Distance`.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, KernelHandle};

use super::args::positional::resolve_int_value_ref;
use super::pose::decompose_transform_to_arrays;

// ── Kinematic-query dispatch (task 2531) ────────────────────────────────────
//
// `try_eval_kinematic_query` is the kernel-aware eval-time dispatch for the
// stdlib helpers `interferes`, `interferes_with`, `min_clearance` (kinematic-
// constraints PRD task 8). Sibling to `try_eval_conformance_query`.
//
// Each helper consumes a Snapshot let-cell (the FK-evaluated Map produced by
// `snapshot()`) plus, for the binary forms, two Int let-cells holding body
// ids. The Snapshot's body records carry a `solid: Value::String("name")`
// field — the helper resolves each `name` to a `GeometryHandleId` via the
// per-template `named_steps` map populated by `execute_realization_ops`.
// All three helpers share OCCT's `BRepExtrema_DistShapeShape` primitive
// (`GeometryQuery::Distance`) — `interferes_with` is just `Distance ≤ 0`.
//
// FK placement via ApplyTransform (task 3906 T8): the Snapshot's per-body
// `world_transform` IS applied to the OCCT shape before the distance probe via
// the shared `GeometryOp::ApplyTransform` primitive — the same path T5 static
// `at` placement uses (`decompose_transform_to_arrays` + `surface_subtree`
// identity short-circuit). Each non-identity body transform is applied ONCE
// (O(N) `ApplyTransform` ops) before the O(N²) pairwise `Distance` probes,
// so posed handle ids are reused across all pairs. Identity / missing /
// undecomposable `world_transform` falls back to the raw source handle with
// no kernel op — preserving `fixed()`-joint fixtures unchanged.
//
// Self-pair exclusion: `interferes` iterates pairs as `i < j` upper-triangular
// — excluding both `(a, a)` self-pairs and the duplicate `(b, a)` ordering.
// Same-chain-segment exclusion (parent/child immediate joints sharing a face)
// is not done here — task 8 acceptance only requires self-pair exclusion.
//
// Returns:
//   `Some(Value::List(_))`   for `interferes` — list of pair Maps
//                            `{ "a": Int, "b": Int }`. Empty when no pair
//                            satisfies `Distance ≤ 0`.
//   `Some(Value::Bool(_))`   for `interferes_with`.
//   `Some(Value::Scalar { dimension: LENGTH, .. })` for `min_clearance`.
//   `Some(Value::Undef)`     when arg shapes pass but a runtime resolution
//                            fails (unresolvable `solid` name in
//                            `named_steps`, kernel error, missing body id,
//                            etc.) — defensive downgrade with Warning.
//   `None`                   when the expression is not a recognised
//                            kinematic-query helper, or the arg shape is
//                            unsupported (literal, non-`ValueRef`, missing
//                            snapshot in `values`). Callers fall through to
//                            the cell's compiled default (`Value::Undef`).
pub(crate) fn try_eval_kinematic_query(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
    pose_cache: &mut HashMap<(GeometryHandleId, [u64; 4], [u64; 3]), GeometryHandleId>,
) -> Option<reify_ir::Value> {
    // (1) Must be a FunctionCall — anything else is unsupported.
    let (function, args) = match &expr.kind {
        reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args),
        _ => return None,
    };

    // (1b) Swept flat_map branch: flat_map(snaps, |s| [kin_helper(s, a, b)]).
    // Checked before the helper-name match (step 2) so the `flat_map` name
    // does not fall through to the `_ => return None` arm. Non-kinematic
    // flat_map lambdas (e.g. `center_of_mass`) return None from
    // `try_eval_swept_kinematic_query`, preserving the pure-eval value.
    if function.name == "flat_map" {
        return try_eval_swept_kinematic_query(
            args,
            named_steps,
            values,
            kernel,
            diagnostics,
            pose_cache,
        );
    }

    // (2) Must be one of the three recognised helper names.
    let helper = match function.name.as_str() {
        "interferes" => KinematicHelper::Interferes,
        "interferes_with" => KinematicHelper::InterferesWith,
        "min_clearance" => KinematicHelper::MinClearance,
        _ => return None,
    };

    // (3) Per-helper arity guard.
    let expected_args = helper.arity();
    if args.len() != expected_args {
        return None;
    }

    // (4) args[0] must be a `ValueRef` to a let-cell holding the Snapshot
    // Map. Literal / inline-call shapes fall through to None so the cell
    // stays at its compiled default (`Value::Undef`) — mirrors the
    // `try_eval_conformance_query` arg-shape contract.
    let snapshot_cell = match &args[0].kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    let snapshot_value = values.get(snapshot_cell)?;

    // For the binary forms, args[1] / args[2] are the `Value::Int` body ids
    // (evaluate-then-accept, task ε: an inline integer literal now works, and a
    // defined-but-wrong value emits a Warning rather than falling through
    // silently). Pulled out so the unary `interferes` arm doesn't pay for it.
    let body_id_args = if expected_args == 3 {
        let a = resolve_int_value_ref(&args[1], values, &function.name, "body_a", diagnostics)?;
        let b = resolve_int_value_ref(&args[2], values, &function.name, "body_b", diagnostics)?;
        Some((a, b))
    } else {
        None
    };

    // (5–7) Delegate the per-snapshot core (extract bodies → build id→handle
    // with FK ApplyTransform → dispatch per-helper) to
    // `eval_kinematic_on_snapshot`. The swept flat_map branch calls the same
    // function for each element of the snapshot list (task 3844).
    eval_kinematic_on_snapshot(
        helper,
        &function.name,
        snapshot_value,
        body_id_args,
        named_steps,
        kernel,
        diagnostics,
        pose_cache,
    )
}

/// Per-snapshot kinematic dispatch: resolve bodies from a Snapshot Map, apply
/// FK world_transforms via `GeometryOp::ApplyTransform`, and run the
/// per-helper kernel probe (`interferes`, `interferes_with`, `min_clearance`).
///
/// Extracted from `try_eval_kinematic_query` so the swept flat_map branch
/// (`try_eval_swept_kinematic_query`) can invoke the same per-snapshot logic
/// for each element of a snapshot list (task 3844, KCC-epsilon).
///
/// `fn_name` is used only in Warning diagnostics; pass the stdlib function
/// name (e.g. `"min_clearance"`) for readable messages.
///
/// Returns:
///   `Some(Value)` on success — List / Bool / length Scalar per helper.
///   `Some(Value::Undef)` when the snapshot Map is malformed or a kernel
///     operation fails — the caller receives the per-snapshot Undef rather
///     than collapsing the entire swept result.
#[allow(clippy::too_many_arguments)]
fn eval_kinematic_on_snapshot(
    helper: KinematicHelper,
    fn_name: &str,
    snapshot_value: &reify_ir::Value,
    body_id_args: Option<(i64, i64)>,
    named_steps: &HashMap<String, KernelHandle>,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
    pose_cache: &mut HashMap<(GeometryHandleId, [u64; 4], [u64; 3]), GeometryHandleId>,
) -> Option<reify_ir::Value> {
    // (5) Read the Snapshot's bodies list. Returns Some(Value::Undef) (not
    // None) when the cell value isn't a well-formed Snapshot — the stdlib
    // stub already validated this on the value-eval pass, so reaching here
    // with a non-Snapshot indicates a stale / mismatched cell rather than
    // a parser-time shape; surfacing Undef is more visible than silently
    // falling back to the compiled default.
    let bodies = match extract_snapshot_bodies(snapshot_value) {
        Some(b) => b,
        None => return Some(reify_ir::Value::Undef),
    };

    // (6) Build (id → handle) by resolving each body's `solid` String against
    // `named_steps`. Bodies whose `solid` doesn't appear in `named_steps`
    // (e.g. a snapshot of a mechanism whose source let-name was never
    // realised because the structure has no realization for it) are
    // skipped — the helper still works for the realised subset.
    let mut id_to_handle: Vec<(i64, GeometryHandleId)> = Vec::with_capacity(bodies.len());
    for body in bodies {
        let body_map = match body {
            reify_ir::Value::Map(m) => m,
            _ => return Some(reify_ir::Value::Undef),
        };
        let id = match body_map.get(&reify_ir::Value::String("id".to_string())) {
            Some(reify_ir::Value::Int(n)) => *n,
            _ => return Some(reify_ir::Value::Undef),
        };
        // Binary helpers only probe two specific body ids — skip all others to
        // avoid O(N-2) wasted ApplyTransform ops per query (e.g. a 50-body
        // snapshot calling min_clearance(s, a, b) would otherwise pose 48
        // irrelevant bodies). The unary `interferes` helper needs all bodies.
        if let Some((qid_a, qid_b)) = body_id_args
            && id != qid_a
            && id != qid_b
        {
            continue;
        }
        let solid_name = match body_map.get(&reify_ir::Value::String("solid".to_string())) {
            Some(reify_ir::Value::String(s)) => s,
            // Non-string `solid` (e.g. a stale `Value::Undef` from a body whose
            // source-let was a geometry call) is not resolvable here — skip the
            // body silently rather than collapsing the entire query to Undef.
            _ => continue,
        };
        if let Some(handle) = named_steps.get(solid_name) {
            let raw_id = handle.id;
            // Apply the body's FK world_transform (if present and decomposable)
            // via the shared ApplyTransform primitive so the distance probe
            // operates on FK-posed geometry. Identity/missing world_transform
            // falls back to the raw handle (no kernel op).
            let posed_id = if let Some(wt) =
                body_map.get(&reify_ir::Value::String("world_transform".to_string()))
            {
                match decompose_transform_to_arrays(wt) {
                    Some((rotation, translation))
                        if rotation != [1.0, 0.0, 0.0, 0.0] || translation != [0.0, 0.0, 0.0] =>
                    {
                        // Cache posed handles for the duration of the build
                        // pass: a typical structure calls interferes/interferes_with/min_clearance on
                        // the same snapshot, so without a cache each non-identity
                        // body is re-posed once per query (3× the kernel ops
                        // for the same geometry). The key is (source handle,
                        // rotation bits, translation bits) — bit-exact to avoid
                        // float equality pitfalls across calls.
                        let cache_key = (
                            raw_id,
                            rotation.map(f64::to_bits),
                            translation.map(f64::to_bits),
                        );
                        if let Some(&cached_id) = pose_cache.get(&cache_key) {
                            cached_id
                        } else {
                            match kernel.execute(&reify_ir::GeometryOp::ApplyTransform {
                                target: raw_id,
                                rotation,
                                translation,
                            }) {
                                Ok(posed) => {
                                    pose_cache.insert(cache_key, posed.id);
                                    posed.id
                                }
                                Err(e) => {
                                    // A partial pose would mix FK-posed and
                                    // unposed handles in the same pairwise
                                    // probe, yielding a geometrically
                                    // meaningless result. Collapse the whole
                                    // query to Undef (consistent with the
                                    // kernel_distance error arm) so the failure
                                    // is visible rather than silently wrong.
                                    diagnostics.push(Diagnostic::warning(format!(
                                        "{fn_name}: ApplyTransform failed for body '{solid_name}': {e}",
                                    )));
                                    return Some(reify_ir::Value::Undef);
                                }
                            }
                        }
                    }
                    _ => raw_id,
                }
            } else {
                raw_id
            };
            id_to_handle.push((id, posed_id));
        }
        // Bodies whose solid name isn't in named_steps: skipped (see comment
        // above the loop).
    }

    // (7) Dispatch per-helper.
    match helper {
        KinematicHelper::Interferes => {
            let mut pairs = Vec::new();
            for i in 0..id_to_handle.len() {
                for j in (i + 1)..id_to_handle.len() {
                    let (id_a, handle_a) = id_to_handle[i];
                    let (id_b, handle_b) = id_to_handle[j];
                    match kernel_distance(kernel, handle_a, handle_b, diagnostics, fn_name) {
                        Some(d) if d <= 0.0 => {
                            pairs.push(make_pair_map(id_a, id_b));
                        }
                        Some(_) => {}
                        // Kernel error already emitted a Warning diagnostic
                        // — collapse the whole query to Undef so the cell
                        // exposes the failure rather than a partial list.
                        None => return Some(reify_ir::Value::Undef),
                    }
                }
            }
            Some(reify_ir::Value::List(pairs))
        }
        KinematicHelper::InterferesWith => {
            let (id_a, id_b) = body_id_args.expect("3-arg form populated body_id_args");
            // Self-pair: per the PRD acceptance, "a single body's interference
            // with itself is not reported". Returning Bool(false) here is a
            // defensive fallback — typical user-code uses distinct ids.
            if id_a == id_b {
                return Some(reify_ir::Value::Bool(false));
            }
            let handle_a = match handle_for_id(&id_to_handle, id_a) {
                Some(h) => h,
                None => return Some(reify_ir::Value::Undef),
            };
            let handle_b = match handle_for_id(&id_to_handle, id_b) {
                Some(h) => h,
                None => return Some(reify_ir::Value::Undef),
            };
            match kernel_distance(kernel, handle_a, handle_b, diagnostics, fn_name) {
                Some(d) => Some(reify_ir::Value::Bool(d <= 0.0)),
                None => Some(reify_ir::Value::Undef),
            }
        }
        KinematicHelper::MinClearance => {
            let (id_a, id_b) = body_id_args.expect("3-arg form populated body_id_args");
            // Self-pair clearance is undefined — surfacing 0.0 would lie about
            // a degenerate input. Returning Undef pushes the user toward
            // distinct ids; pinned by the smoke-test self-pair arm.
            if id_a == id_b {
                return Some(reify_ir::Value::Undef);
            }
            let handle_a = match handle_for_id(&id_to_handle, id_a) {
                Some(h) => h,
                None => return Some(reify_ir::Value::Undef),
            };
            let handle_b = match handle_for_id(&id_to_handle, id_b) {
                Some(h) => h,
                None => return Some(reify_ir::Value::Undef),
            };
            match kernel_distance(kernel, handle_a, handle_b, diagnostics, fn_name) {
                Some(d) => Some(reify_ir::Value::length(d)),
                None => Some(reify_ir::Value::Undef),
            }
        }
    }
}

/// Swept kinematic-query dispatch for `flat_map(snaps, |s| [kin_helper(s, a, b)])`.
///
/// Called by `try_eval_kinematic_query` when the outer function name is
/// `flat_map`. Validates that:
///   - `args[0]` is a `ValueRef` to a `Value::List` of Snapshot Maps.
///   - `args[1]` is a `Lambda { param_ids: [s_id], body: ListLiteral([inner]) }`.
///   - `inner` is a binary kinematic helper call (`interferes_with` or
///     `min_clearance`) with `args[0] == ValueRef(s_id)` (the lambda param)
///     and `args[1..]` resolving to `Int` body ids in `values`.
///
/// On match: runs `eval_kinematic_on_snapshot` for each snapshot and returns
/// `Some(Value::List(results))` — one result per snapshot (Undef on per-
/// snapshot failure, rather than collapsing the whole list).
///
/// On any mismatch (non-kinematic inner, wrong shape, non-Int captures):
/// returns `None` so the cell keeps the pure-eval value (e.g.
/// `center_of_mass` swept cells computed by the regular eval pass).
///
/// The unary `interferes` swept form is intentionally not supported: it would
/// concatenate pair-lists ambiguously. Falls through to None.
fn try_eval_swept_kinematic_query(
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
    pose_cache: &mut HashMap<(GeometryHandleId, [u64; 4], [u64; 3]), GeometryHandleId>,
) -> Option<reify_ir::Value> {
    // flat_map must have exactly 2 args: (list_arg, lambda_arg).
    if args.len() != 2 {
        return None;
    }

    // args[0] must be a ValueRef to a list of Snapshots.
    let list_id = match &args[0].kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    let snapshots = match values.get(list_id) {
        Some(reify_ir::Value::List(snaps)) => snaps,
        _ => return None,
    };

    // args[1] must be a Lambda with exactly one parameter (the snapshot `s`).
    let (s_param_id, body) = match &args[1].kind {
        reify_ir::CompiledExprKind::Lambda {
            param_ids, body, ..
        } if param_ids.len() == 1 => (&param_ids[0], body.as_ref()),
        _ => return None,
    };

    // Lambda body must be ListLiteral([inner]) — a single-element list.
    let inner = match &body.kind {
        reify_ir::CompiledExprKind::ListLiteral(elems) if elems.len() == 1 => &elems[0],
        _ => return None,
    };

    // inner must be a binary kinematic helper call with 3 args.
    let (inner_fn, inner_args) = match &inner.kind {
        reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args.as_slice()),
        _ => return None,
    };
    let helper = match inner_fn.name.as_str() {
        "interferes_with" => KinematicHelper::InterferesWith,
        "min_clearance" => KinematicHelper::MinClearance,
        // Unary `interferes` and non-kinematic names (e.g. center_of_mass)
        // → fall through so the pure-eval value is preserved.
        _ => return None,
    };
    if inner_args.len() != 3 {
        return None;
    }

    // inner_args[0] must be ValueRef to the lambda parameter (the snapshot `s`).
    let arg0_ref = match &inner_args[0].kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    if arg0_ref != s_param_id {
        return None;
    }

    // inner_args[1] and [2] are the Int body ids (evaluate-then-accept, task ε:
    // an inline integer literal now works, and a defined-but-wrong value emits a
    // Warning rather than falling through silently).
    let id_a = resolve_int_value_ref(
        &inner_args[1],
        values,
        &inner_fn.name,
        "body_a",
        diagnostics,
    )?;
    let id_b = resolve_int_value_ref(
        &inner_args[2],
        values,
        &inner_fn.name,
        "body_b",
        diagnostics,
    )?;
    let body_id_args = Some((id_a, id_b));

    // For each snapshot in the list run the per-snapshot dispatch core and
    // collect results. Per-snapshot failures (None) become Value::Undef so
    // the list length is always equal to the snapshot count.
    let fn_name = inner_fn.name.as_str();
    let mut out: Vec<reify_ir::Value> = Vec::with_capacity(snapshots.len());
    for snap in snapshots {
        let result = eval_kinematic_on_snapshot(
            helper,
            fn_name,
            snap,
            body_id_args,
            named_steps,
            kernel,
            diagnostics,
            pose_cache,
        );
        out.push(result.unwrap_or(reify_ir::Value::Undef));
    }
    Some(reify_ir::Value::List(out))
}

#[derive(Clone, Copy)]
enum KinematicHelper {
    Interferes,
    InterferesWith,
    MinClearance,
}

impl KinematicHelper {
    fn arity(self) -> usize {
        match self {
            KinematicHelper::Interferes => 1,
            KinematicHelper::InterferesWith | KinematicHelper::MinClearance => 3,
        }
    }
}

/// Extract the `bodies` list from a Snapshot Map, validating
/// `kind="snapshot"`. Mirrors `reify_stdlib::snapshot::snapshot_bodies` —
/// duplicated here because the stdlib helper is module-private.
fn extract_snapshot_bodies(snap: &reify_ir::Value) -> Option<Vec<reify_ir::Value>> {
    let map = match snap {
        reify_ir::Value::Map(m) => m,
        _ => return None,
    };
    if map.get(&reify_ir::Value::String("kind".to_string()))
        != Some(&reify_ir::Value::String("snapshot".to_string()))
    {
        return None;
    }
    match map.get(&reify_ir::Value::String("bodies".to_string())) {
        Some(reify_ir::Value::List(b)) => Some(b.clone()),
        _ => None,
    }
}

fn handle_for_id(pairs: &[(i64, GeometryHandleId)], id: i64) -> Option<GeometryHandleId> {
    pairs.iter().find(|(i, _)| *i == id).map(|(_, h)| *h)
}

/// Build the `{ "a": Int, "b": Int }` pair Map returned by `interferes`.
/// Alphabetical key order matches `BTreeMap` iteration so that List
/// equality used in the smoke tests is stable across iterations.
fn make_pair_map(id_a: i64, id_b: i64) -> reify_ir::Value {
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        reify_ir::Value::String("a".to_string()),
        reify_ir::Value::Int(id_a),
    );
    m.insert(
        reify_ir::Value::String("b".to_string()),
        reify_ir::Value::Int(id_b),
    );
    reify_ir::Value::Map(m)
}

/// Issue a `GeometryQuery::Distance` against the kernel and reduce to a raw
/// SI metres f64. Returns `None` (and emits a Warning diagnostic) on kernel
/// error or when the kernel returns a non-numeric `Value` — caller maps
/// `None` to a defensive `Value::Undef`.
///
/// `pub(crate)` so `Engine::distance_between_placed` (engine_build.rs) can
/// reuse the same error-handling convention (T7 task 3905).
pub(crate) fn kernel_distance(
    kernel: &dyn reify_ir::GeometryKernel,
    from: GeometryHandleId,
    to: GeometryHandleId,
    diagnostics: &mut Vec<Diagnostic>,
    helper_name: &str,
) -> Option<f64> {
    let query = reify_ir::GeometryQuery::Distance { from, to };
    match kernel.query(&query) {
        Ok(reify_ir::Value::Real(d)) => Some(d),
        // Some kernels (e.g. test-support `MockGeometryKernel::with_distance_result`)
        // store the value as a length-dimensioned `Scalar` instead of a raw
        // `Real`. Read the SI value either way so the dispatch stays kernel-
        // agnostic; the dimension itself is unused (the helpers' return-side
        // dimension is fixed by the helper, not the kernel reply).
        Ok(reify_ir::Value::Scalar { si_value, .. }) => Some(si_value),
        Ok(other) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel Distance({:?}, {:?}) returned non-numeric value {:?}; treating as undefined",
                helper_name, from, to, other
            )));
            None
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel Distance({:?}, {:?}) failed: {}",
                helper_name, from, to, err
            )));
            None
        }
    }
}
