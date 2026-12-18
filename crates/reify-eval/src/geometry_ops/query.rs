//! Kernel-aware geometry queries (selector-resolution-factoring β, task 8748).
//!
//! The eval-time dispatch for the whole-handle queries (`volume`, `area`,
//! `centroid`, `bounding_box`, `max_deviation`), the conformance queries
//! (`is_watertight`, …), the `feature(geometry)` accessor, the capability
//! gate that routes a query to a kernel, and the reply decoders the
//! topology-selector dispatch reuses.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::datum_projection::{FeatureDatumMember, ReceiverKind};
use reify_ir::kernel_calls;
use reify_ir::{GeometryHandleId, KernelHandle, KernelId, ValueMap};

use crate::op_env::OpEnv;
use crate::realized_world::{CapabilityRoute, route_capability};

use super::args::positional::{resolve_geometry_handle_arg, resolve_parent_geometry_handle_arg};

#[allow(dead_code)]
// G-allow: no production caller yet (unit tests in geometry_ops/query/tests.rs only; the region path calls route_capability directly); wiring it into try_eval_geometry_query per PRD §5.4, or deleting it, is owned by #8192
pub(super) fn gate_query_capability(
    query: &reify_ir::GeometryQuery,
    produced_repr: reify_ir::ReprKind,
    query_display_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> CapabilityRoute {
    route_capability(query.capability_kind(), produced_repr, query_display_name, diagnostics)
}

// ── Conformance-query dispatch (task 2320) ──────────────────────────────────
//
// `try_eval_conformance_query` is the kernel-aware eval-time dispatch for the
// stdlib helpers `is_watertight`, `is_manifold`, and `is_orientable`.
//
// Architecture: the helpers cannot be evaluated by the pure-value
// `eval_expr` / `eval_builtin` path because (a) `Type::Geometry` has no
// corresponding `Value` variant, and (b) the kernel — and therefore
// `GeometryHandleId`s — only exists behind `Engine.geometry_kernel`. The
// kernel-aware dispatch must live in the build / check pipeline where the
// engine has both the kernel and the realisation's per-name
// `GeometryHandleId` map (`named_steps`). This free function is invoked
// from `engine_build.rs` after `execute_realization_ops` has populated
// `named_steps` for a template, and patches the resulting `Value::Bool(_)`
// into the per-cell `ValueMap`.
//
// Helper-name → marker-trait pairing for the user-assertion escape hatch:
//   `is_watertight` ↔ `"Watertight"`
//   `is_manifold`   ↔ `"Manifold"`
//   `is_orientable` ↔ `"Orientable"`
// Note the asymmetry: `is_watertight` short-circuits **only** on
// `"Watertight"` — declaring `Closed` or `Manifold` (which `Watertight`
// refines per `geometry_traits.ri`) is not sufficient. Trait-DAG
// propagation is intentionally not done here; the simple name-equivalence
// rule mirrors task 2321's per-bound `W_TRAIT_USER_ASSERTED` warning.
//
// Returns:
//   `Some(Value::Bool(_))` when the dispatch produces a definite answer
//                          (kernel reply OR user-assertion override).
//   `Some(Value::Undef)`   when the kernel returned a non-`Bool` (defensive
//                          downgrade with a Warning diagnostic).
//   `None`                 when the expression is not a recognised
//                          conformance-query helper, or the arg shape is
//                          unsupported (literal, non-`ValueRef`,
//                          unresolvable cell-member name).  Callers fall
//                          through to the cell's compiled default.
pub(crate) fn try_eval_conformance_query(
    expr: &reify_ir::CompiledExpr,
    template_trait_bounds: &[String],
    named_steps: &HashMap<String, KernelHandle>,
    kernel: &dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // Early-return ordering audit (task 2320 step-8): the kernel is the last
    // step. Each guard below either short-circuits via `return None` (for
    // unsupported shapes) or short-circuits via `return Some(Bool(true))`
    // (for the user-assertion escape hatch). Pinned by the
    // `try_eval_conformance_query_*_returns_none_no_kernel_call` and
    // `try_eval_conformance_query_user_assertion_*` tests.
    //
    //   1. CompiledExprKind::FunctionCall          (cheapest — pattern match)
    //   2. recognised helper name                  (string compare)
    //   3. user-assertion escape hatch             (Vec::any string compare)
    //   4. single-arg ValueRef shape               (pattern match)
    //   5. named_steps cell-member lookup          (HashMap::get)
    //   6. kernel.query(...)                       (the actual round-trip)

    // (1) Must be a FunctionCall — anything else is unsupported.
    let (function, args) = match &expr.kind {
        reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args),
        _ => return None,
    };

    // (2) Must be one of the three recognised helper names. The pairing
    // with the matching marker trait is fixed.
    let marker_trait = match function.name.as_str() {
        "is_watertight" => "Watertight",
        "is_manifold" => "Manifold",
        "is_orientable" => "Orientable",
        // θ conformance predicates (task #4171)
        "is_closed" => "Closed",
        "is_connected" => "Connected",
        "is_bounded" => "Bounded",
        _ => return None,
    };

    // (3) Escape hatch: if the enclosing structure declared the matching
    // marker trait, skip the kernel query entirely and return Bool(true).
    // This is intentionally checked *before* arg-shape resolution so the
    // user-assertion semantic holds even when the arg is otherwise
    // unresolvable.
    if template_trait_bounds.iter().any(|t| t == marker_trait) {
        return Some(reify_ir::Value::Bool(true));
    }

    // (4) Arg shape: we only resolve `is_watertight(<entity>.<member>)`
    // where `<member>` is a let-bound geometry name in `named_steps`.
    // Anything else (literals, nested expressions, cross-template idents)
    // falls through to `None` so the cell stays at its compiled default
    // (`Value::Undef`) — verified by the integration test
    // `is_watertight_with_literal_int_arg_falls_through_to_undef` in
    // `tests/conformance_runtime.rs` (task 2320 step-13/14).
    if args.len() != 1 {
        return None;
    }
    let cell_id = match &args[0].kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        // Defensive fall-through (task 2320 step-14): literals, nested
        // expressions, and any non-`ValueRef` shape bail to `None` *before*
        // any `named_steps` lookup or `kernel.query(...)` round-trip — so
        // ill-formed conformance-query call sites degrade gracefully rather
        // than panicking the build.
        _ => return None,
    };

    // (5) Resolve the cell-member name to a kernel handle. Absent →
    // `None` (and the kernel is never consulted).
    let handle = match named_steps.get(&cell_id.member) {
        Some(kh) => kh.id,
        None => return None,
    };

    // (6) All guards passed: build the matching kernel query and dispatch.
    let query = match function.name.as_str() {
        "is_watertight" => reify_ir::GeometryQuery::IsWatertight(handle),
        "is_manifold" => reify_ir::GeometryQuery::IsManifold(handle),
        "is_orientable" => reify_ir::GeometryQuery::IsOrientable(handle),
        // θ conformance predicates (task #4171)
        "is_closed" => reify_ir::GeometryQuery::IsClosed(handle),
        "is_connected" => reify_ir::GeometryQuery::IsConnected(handle),
        "is_bounded" => reify_ir::GeometryQuery::IsBounded(handle),
        // Unreachable — the earlier match already filtered to these six names.
        _ => return None,
    };

    match kernel.query(&query) {
        Ok(reify_ir::Value::Bool(b)) => Some(reify_ir::Value::Bool(b)),
        Ok(other) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}({}) kernel returned non-Bool value {:?}; treating as undefined",
                function.name, cell_id.member, other
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}({}) kernel query failed: {}",
                function.name, cell_id.member, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

// ── Whole-handle geometry-query dispatch (task 3608, GHR-ζ) ─────────────────
//
// `try_eval_geometry_query` is the kernel-aware eval-time dispatch for the
// stdlib whole-handle geometry queries `volume` / `area` / `centroid` /
// `bounding_box` on a `Value::GeometryHandle` (PRD
// `docs/prds/v0_3/geometry-handle-runtime.md` §8 Phase 6). Sibling to
// `try_eval_conformance_query` / `try_eval_topology_selector`, dispatched from
// `Engine::post_process_geometry_queries`.

/// Tessellation deflection forwarded to `GeometryQuery::MaxDeviation.tolerance`
/// when the `max_deviation(actual, nominal)` callable is evaluated.
///
/// Mirrors `Engine::DEFAULT_TESSELLATION_TOLERANCE` (in engine_build.rs,
/// = 0.0001 m). Kept local to confine ζ's eval footprint to the geometry_ops
/// module (the const itself now lives in geometry_ops/query.rs) and
/// avoid locking the hot engine_build.rs for a const reference (ζ / C4, task
/// 4479). The test `max_deviation_tessellation_tolerance_pins_engine_default_value`
/// pins this value and documents the update procedure (see the test comment).
const MAX_DEVIATION_TESSELLATION_TOLERANCE_M: f64 = 0.0001;

//
// `length` / `perimeter` are deliberately NOT handled here: they are already
// delivered via the edge/face topology-selector path (`dispatch_edge_length` /
// `dispatch_perimeter`), and `GeometryQuery` has no whole-handle
// Length/Perimeter variant — routing them here would double-dispatch.
//
// Kernel reply contract (reify-kernel-occt's `query::query`): Volume /
// SurfaceArea return `Value::Real` (SI m³ / m²); Centroid / BoundingBox return
// the canonical JSON `Value::String` wire format.
//
// Returns:
//   `Some(Value::Scalar { dimension: VOLUME/AREA, .. })` for volume / area,
//   `Some(Value::Point([length, length, length]))` for centroid,
//   `Some(Value::BoundingBox { min, max })` (two `Point3<Length>`) for bounding_box,
//   `Some(Value::Undef)` (with a Warning) when a handle arg resolves but the
//        kernel errors or replies with an unexpected type (PRD §4
//        defensive-downgrade contract),
//   `Some(_)` for the NESTED case — the folded value of the enclosing
//        expression (e.g. `Scalar<Mass>` for `mass = volume(g) * density`),
//   `None` when the expr neither IS, nor CONTAINS, a recognised whole-handle
//        geometry-query call (or, for the direct case, its single arg is
//        unresolvable) — the caller leaves the cell at its compiled default
//        (`Value::Undef`).
//
// Two shapes are handled (task 3608: step-2 = direct, step-10 = nested):
//   (a) DIRECT — the cell's `default_expr` IS a geometry-query call, e.g.
//       `centroid = centroid(geometry)`. Dispatched straight to the kernel.
//   (b) NESTED — the `default_expr` CONTAINS a geometry-query call inside a
//       larger expression, e.g. `mass = volume(geometry) * material.density`
//       (a `BinOp` whose left leaf is `volume(...)`). Every geometry-query
//       leaf is rewritten to a `Literal` of its dispatched Value, then the
//       enclosing expression is recomputed with the standard pure evaluator
//       (`reify_expr::eval_expr`): `Scalar<Volume> * Scalar<Density>`
//       recombines to `Scalar<Mass>` via the existing units arithmetic, and
//       `material.density` resolves against the already-evaluated `material`
//       StructureInstance cell in `values` (the eval pass that produced
//       `values` runs before this post-process — `Engine::build`). The
//       frozen Physical spec shape (GHR-α) computes `mass` this way, so the
//       nested fold is what produces the terminal user-observable.
//
// Cross-cell factoring: `try_eval_geometry_query` itself does NOT re-evaluate
// dependent cells. If the geometry-query call is NOT lexically in the cell's
// own `default_expr` — e.g.:
//       let v = volume(geometry)       // (a) DIRECT — folds to Scalar<Volume>
//       let m = v * material.density   // BinOp of ValueRef(v) — NO query leaf
// then `m`'s expr contains no geometry-query `FunctionCall`, so
// `expr_contains_geometry_query` is `false`, this pass returns `None` for `m`.
// This post-process inserts ONLY into geometry-query cells. However, the
// subsequent `post_process_derived_lets` pass in `engine_build.rs` (task 4229)
// performs a fixpoint re-eval of Undef Let cells, which resolves cross-cell
// factoring: after `v` folds to `Scalar<Volume>`, `post_process_derived_lets`
// re-evaluates `m` and folds it to the correct value. This is pinned by
// `cross_cell_factored_dependent_folds_via_fixpoint`
// (tests/geometry_query_kernel_dispatch.rs).
//
// GHR-ζ does NOT route through `gate_query_capability` (task 3623): consistent
// with the existing selector-dispatch siblings, and all GHR-ζ fixtures realize
// as BRep so the gate would route `Occt` anyway. Wiring the gate is the KGQ
// dispatcher family's scope.
pub(crate) fn try_eval_geometry_query(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    env: &OpEnv<'_>,
    kernel: &dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // ── Case (ζ): DIRECT 2-arg — `max_deviation(actual, nominal)`. Kept
    //    SEPARATE from the 1-arg `is_geometry_query_call` invariant (ζ / C4,
    //    task 4479). Returns `None` (cell keeps compiled default Value::Undef)
    //    when either arg is unresolvable (non-ValueRef literal or missing
    //    named_steps entry). This is a **deliberate** design choice matching
    //    the 2-arg sibling convention (min_clearance, distance, contains) —
    //    literal-arg calls are rejected by the type checker before reaching
    //    eval, so a silent None here avoids spurious Warning diagnostics on
    //    type-unsafe call patterns the compiler already surfaces. If usability
    //    concerns outweigh sibling consistency in a future revision, change
    //    the `?` operators to explicit `else { emit Warning; return
    //    Some(Value::Undef); }` guards. Scope: direct-call only;
    //    nested-arithmetic fold is out of scope (matches the
    //    min_clearance/kinematic-sibling convention).
    if let reify_ir::CompiledExprKind::FunctionCall { function, args } = &expr.kind
        && function.name == "max_deviation"
        && args.len() == 2
    {
        let actual = resolve_geometry_handle_arg(&args[0], named_steps)?;
        let nominal = resolve_geometry_handle_arg(&args[1], named_steps)?;
        let query = reify_ir::GeometryQuery::MaxDeviation {
            actual,
            nominal,
            tolerance: MAX_DEVIATION_TESSELLATION_TOLERANCE_M,
        };
        return dispatch_scalar_query(
            kernel,
            query,
            reify_core::DimensionVector::LENGTH,
            "max_deviation",
            diagnostics,
        );
    }

    // ── Case (a): DIRECT — the expr itself is a whole-handle geometry-query
    //    call. Dispatch and return the typed Value. Returns `None` when the
    //    single arg is unresolvable, so the cell keeps its compiled default —
    //    preserving the pre-step-10 (direct-only) contract exactly.
    if is_geometry_query_call(expr) {
        let (function, args) = match &expr.kind {
            reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args),
            _ => unreachable!("is_geometry_query_call guarantees a FunctionCall node"),
        };
        return dispatch_geometry_query_call(
            function.name.as_str(),
            args,
            named_steps,
            kernel,
            diagnostics,
        );
    }

    // ── Case (b): NESTED — fold a geometry-query call buried inside a larger
    //    expression. Skip cells with no geometry-query call anywhere (they keep
    //    their compiled default / belong to another pass).
    if !expr_contains_geometry_query(expr) {
        return None;
    }
    // Rewrite each geometry-query leaf to a Literal of its dispatched Value, then
    // recompute the enclosing expression with the standard pure evaluator.
    let rewritten = rewrite_geometry_queries(expr, named_steps, kernel, diagnostics);
    Some(env.eval(&rewritten))
}

// ── feature(geometry) accessor dispatch (task 4830, P3α) ────────────────────
//
// `feature(geometry) : Feature` (PRD D1) is unlike volume/area/centroid: it
// issues NO kernel query, and it needs the `TopologyAttributeTable` for
// sub-shape resolution — neither of which `try_eval_geometry_query` above
// threads. It is therefore dispatched separately, from a DEDICATED
// post-process pass (`Engine::post_process_feature_accessor`), rather than
// folded into the generic geometry-query pass.

/// Project a resolved geometry handle to its owning `Value::Feature`.
///
/// Resolution order: `table.lookup(handle_id)` → `attr.feature_id` (sub-shape
/// mode — e.g. a fillet face resolves to the fillet feature); else
/// `FeatureId::from(&realization_ref)` (whole-body mode — the table seeds
/// only sub-shapes, so a whole-body handle falls through to its realization
/// feature, which per PRD D3 always resolves).
///
/// `resolved` is `None` when the accessor's argument did not resolve to a
/// realized `Value::GeometryHandle` (see `resolve_parent_geometry_handle_arg`);
/// the caller maps `None` → the cell's compiled default `Value::Undef`.
fn project_handle_to_feature(
    resolved: Option<(reify_core::identity::RealizationNodeId, GeometryHandleId)>,
    table: &reify_ir::TopologyAttributeTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    use reify_core::DiagnosticCode;

    let Some((realization_ref, handle_id)) = resolved else {
        // Fail-closed (OQ#2): the argument did not resolve to a realized
        // `Value::GeometryHandle`. Mirrors the diagnostic construction in
        // `realized_world::route_capability`, reusing P0 β's code rather than adding a
        // dedicated variant. The caller maps `None` → the cell's compiled
        // default `Value::Undef`.
        diagnostics.push(
            Diagnostic::error(
                "'feature' requires a realized geometry handle; \
                 the argument did not resolve to one"
                    .to_string(),
            )
            .with_code(DiagnosticCode::QueryNotSupportedOnRepr),
        );
        return None;
    };
    // Non-threaded reader (interim single-kernel Occt, #4351): this accessor
    // is not part of the resolver/ad-hoc-selector scope threading this task
    // adds (step-6) — every handle recorded today is Occt-scoped. Mixed-kernel
    // scoping for this accessor is downstream work.
    let feature_id = table
        .lookup(KernelHandle {
            kernel: KernelId::Occt,
            id: handle_id,
        })
        .map(|attr| attr.feature_id.clone())
        .unwrap_or_else(|| reify_ir::FeatureId::from(&realization_ref));
    Some(reify_ir::Value::Feature(feature_id))
}

/// Eval-time dispatch for the explicit projection `feature(geometry) :
/// Feature` (PRD D1, P3α). Recognises a 1-arg `feature(...)`
/// `CompiledExprKind::FunctionCall`, resolves the let-bound arg via
/// `resolve_parent_geometry_handle_arg`, and projects the resolved handle via
/// [`project_handle_to_feature`]. Returns `None` for any other expr shape —
/// the caller leaves the cell at its compiled default.
pub(crate) fn try_eval_feature_accessor(
    expr: &reify_ir::CompiledExpr,
    values: &ValueMap,
    table: &reify_ir::TopologyAttributeTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let reify_ir::CompiledExprKind::FunctionCall { function, args } = &expr.kind else {
        return None;
    };
    if function.name != "feature" || args.len() != 1 {
        return None;
    }
    let resolved = resolve_parent_geometry_handle_arg(&args[0], values)
        .map(|(realization_ref, _upstream_values_hash, handle_id)| (realization_ref, handle_id));
    project_handle_to_feature(resolved, table, diagnostics)
}

/// `true` iff `expr` is a recognised whole-handle geometry-query call —
/// `volume` / `area` / `centroid` / `bounding_box` with exactly one arg. The
/// single source of truth for the recognised-name set, used to gate the
/// direct-dispatch path and to locate fold leaves in the nested path.
/// `length` / `perimeter` are intentionally excluded (topology-selector path —
/// see the module note above `try_eval_geometry_query`).
pub(crate) fn is_geometry_query_call(expr: &reify_ir::CompiledExpr) -> bool {
    matches!(
        &expr.kind,
        reify_ir::CompiledExprKind::FunctionCall { function, args }
            if args.len() == 1
                && matches!(
                    function.name.as_str(),
                    "volume" | "area" | "centroid" | "bounding_box"
                )
    )
}

/// `true` iff `expr` is a top-level `FunctionCall` to a **geometry consumer**
/// — a builtin that requires a realized kernel to produce a result and therefore
/// cannot be resolved on the pure value-eval surface (kernel-less
/// `Engine::eval` / `eval_cached`).
///
/// ## Consumer vs constructor partition
///
/// **Consumers** (returns `true`):
/// - The `is_geometry_query_call` family: `volume`, `area`, `centroid`,
///   `bounding_box` (scalar/point queries that require a kernel handle).
/// - The kernel-bearing `TopologySelectorHelper` consumers enumerated in the
///   name map in `try_eval_topology_selector`: `adjacent_faces`, `normal`,
///   `closest_point`, `shared_edges`, `length`, `perimeter`, `curvature`,
///   `center_of_mass`, `moment_of_inertia`, `distance`, `contains`,
///   `intersects`, `geo_equiv`, `is_on`, `angle_between_surfaces`.
///
/// **Not consumers** (returns `false`):
/// - GEOMETRY_FUNCTION_NAMES constructors (`box`, `cylinder`, `sphere`, …).
/// - The 9 R2b kernel-free leaf selector ctors (`faces`, `edges`,
///   `mid_surface`, `vertices`, `faces_by_area`, `faces_by_normal`,
///   `edges_by_length`, `edges_parallel_to`, `edges_at_height`) — these mint
///   a symbolic `Value::Selector` without a kernel.
/// - Composition/named-leaf ctors: `union`, `intersect`, `difference`, `face`,
///   `edge`, `solid_body`, `vertex`, `mid_surface`.
/// - List/selection helpers: `single`.
/// - Non-`FunctionCall` expression nodes (`Literal`, `ValueRef`, …).
/// - Kernel-free forms of consumer names: `angle(a, b)` at arity 2 and
///   `distance(p, q)` over two `Point3<Length>` operands, unless an operand
///   needs a kernel (a consumer call, a feature→datum projection, or an ad-hoc
///   face/edge selector). reify-stdlib's `measure` module evaluates them on
///   every surface (task 7394).
///
/// ## Maintenance contract
///
/// When a new kernel-bearing helper is added to `TopologySelectorHelper`,
/// add its name here.  When a new kernel-free leaf ctor is added (like R2b's
/// 9 names), verify it is NOT listed here.  The consumer/constructor partition
/// is the single source of truth — the classifier tests in
/// `geometry_ops/tests.rs` and `geometry_ops/query/tests.rs` exercise the
/// boundary.
///
/// Called by `engine_eval::detect_unresolved_geometry_consumers` (task 4651
/// R1a) to locate typed-consumption sites that remain `Value::Undef` after
/// kernel-less eval.
pub(crate) fn is_geometry_consumer_call(expr: &reify_ir::CompiledExpr) -> bool {
    let reify_ir::CompiledExprKind::FunctionCall { function, args } = &expr.kind else {
        return false;
    };
    if is_kernel_free_measurement_call(function.name.as_str(), args) {
        return false;
    }
    matches!(
        function.name.as_str(),
        // ── is_geometry_query_call family (1-arg scalar/point queries) ─
        "volume" | "area" | "centroid" | "bounding_box"
        // ── kernel-bearing TopologySelectorHelper consumers ─────────────
        | "adjacent_faces"
        | "normal"
        | "closest_point"
        | "shared_edges"
        // task #4759 — relational-walk v2 selectors
        | "siblings_of_face"
        | "ancestor_faces_of_edge"
        | "length"
        | "perimeter"
        | "curvature"
        | "center_of_mass"
        | "moment_of_inertia"
        | "distance"
        | "contains"
        | "intersects"
        | "geo_equiv"
        | "is_on"
        | "angle_between_surfaces"
        // Its kernel-free arity-2 form is carved out above (task 7394).
        | "angle"
    )
}

/// `true` iff `name(args)` is a kernel-free measurement form, which
/// reify-stdlib's `measure` module evaluates: `angle` at arity 2, or
/// `distance` over two `Point3<Length>` operands
/// ([`reify_stdlib::is_length_point3_type`]), with no operand needing a kernel.
fn is_kernel_free_measurement_call(name: &str, args: &[reify_ir::CompiledExpr]) -> bool {
    let kernel_free_form = match (name, args) {
        ("angle", [_, _]) => true,
        ("distance", [a, b]) => {
            reify_stdlib::is_length_point3_type(&a.result_type)
                && reify_stdlib::is_length_point3_type(&b.result_type)
        }
        _ => false,
    };
    kernel_free_form && !args.iter().any(contains_kernel_bound_node)
}

/// `true` iff `expr` is a feature→datum projection `MethodCall` — a
/// `FeatureDatum` row of the datum-projection table (`reify_ir::datum_projection`)
/// on a feature receiver, which `geometry_ops::try_eval_feature_datum_projection`
/// resolves. These are, like [`is_geometry_consumer_call`]'s builtins,
/// resolvable ONLY via `engine_build.rs`'s
/// `post_process_feature_datum_projections` — the pure
/// `eval_datum_projection` (`reify-expr/src/lib.rs`) has no arm for a
/// `Value::GeometryHandle`/`Value::Selector` receiver, so a feature→datum
/// projection cell is `Value::Undef` after plain `eval()`/`eval_cached()` by
/// design (task γ / #4954 boundary row: giving the receiver a first-class
/// value cell means the checker's clause-4 "missing producer" exemption no
/// longer fires once that receiver is minted to a symbolic placeholder, so
/// this build()-only class needs its own clause-8 classifier entry — mirrors
/// `is_geometry_consumer_call`'s existing partition).
///
/// Gated on the RECEIVER's static type ([`ReceiverKind::of_type`]), NOT on
/// method name alone: `dir` is ALSO a pure datum→datum projection member
/// (`Axis.dir`), resolved entirely by `eval_datum_projection` at plain eval
/// time, so it must stay a plain (non-build-only) dependency when its receiver
/// is a datum, not a feature.
pub(crate) fn is_feature_datum_projection_call(expr: &reify_ir::CompiledExpr) -> bool {
    matches!(
        &expr.kind,
        reify_ir::CompiledExprKind::MethodCall { object, method, args }
            if args.is_empty()
                && ReceiverKind::of_type(&object.result_type) == Some(ReceiverKind::Feature)
                && FeatureDatumMember::from_name(method).is_some()
    )
}

/// `true` iff any node in `expr`'s tree resolves only against a realized
/// kernel: a geometry-consumer call (per [`is_geometry_consumer_call`]), a
/// feature→datum projection (`sel.dir`, per [`is_feature_datum_projection_call`]),
/// or an ad-hoc face/edge selector (`body @ face("top")`; `@point` is
/// evaluated kernel-free). Such an operand keeps a kernel-free measurement
/// form classified as a consumer; reify-stdlib's `measure` module evaluates
/// only the forms whose operands need no kernel.
fn contains_kernel_bound_node(expr: &reify_ir::CompiledExpr) -> bool {
    let mut found = false;
    expr.walk(&mut |node| {
        let ad_hoc_face_or_edge = matches!(
            &node.kind,
            reify_ir::CompiledExprKind::AdHocSelector { selector_kind, .. }
                if super::pose::FrameSubShapeKind::from_selector_kind(selector_kind).is_some()
        );
        if ad_hoc_face_or_edge
            || is_feature_datum_projection_call(node)
            || is_geometry_consumer_call(node)
        {
            found = true;
        }
    });
    found
}

/// `true` iff any node in `expr`'s tree is a geometry-query call (per
/// [`is_geometry_query_call`]). Drives the nested-fold gate: only expressions
/// that actually contain a query are rewritten + re-evaluated. Uses the
/// canonical `CompiledExpr::walk` traversal so new expr variants are covered
/// automatically.
fn expr_contains_geometry_query(expr: &reify_ir::CompiledExpr) -> bool {
    let mut found = false;
    expr.walk(&mut |node| {
        if is_geometry_query_call(node) {
            found = true;
        }
    });
    found
}

/// Dispatch a single recognised geometry-query call (its `function_name` + one
/// handle `args`) to the kernel and convert the reply to a typed Value. Shared
/// by the direct path (returned straight to the caller) and the nested-fold
/// rewrite (wrapped in a `Literal`).
///
/// Returns `None` when the single arg is unresolvable (literal, non-`ValueRef`,
/// missing `named_steps` entry) or the name is unrecognised; `Some(Value::Undef)`
/// (with a Warning) on a kernel error or unexpected reply type (PRD §4
/// defensive downgrade — see `dispatch_scalar_query` / `dispatch_bounding_box`).
fn dispatch_geometry_query_call(
    function_name: &str,
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    kernel: &dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // Exactly one handle arg, resolved via `named_steps` (hydrated + revalidated
    // by `post_process_geometry_handle_cells` before this pass). Unresolvable
    // (literal, non-`ValueRef`, missing entry) → `None`.
    if args.len() != 1 {
        return None;
    }
    let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
    match function_name {
        "volume" => dispatch_scalar_query(
            kernel,
            reify_ir::GeometryQuery::Volume(handle),
            reify_core::DimensionVector::VOLUME,
            "volume",
            diagnostics,
        ),
        "area" => dispatch_scalar_query(
            kernel,
            reify_ir::GeometryQuery::SurfaceArea(handle),
            reify_core::DimensionVector::AREA,
            "area",
            diagnostics,
        ),
        // Centroid returns the canonical JSON-Point3 (`{"x":_,"y":_,"z":_}`)
        // wire format; `dispatch_point3_length_reply` decodes it to a
        // `Point3<Length>` (shared with closest_point / center_of_mass), with the
        // same Warning + Undef defensive downgrade on kernel error / malformed reply.
        "centroid" => dispatch_point3_length_reply(
            kernel,
            &reify_ir::GeometryQuery::Centroid(handle),
            "centroid",
            diagnostics,
        ),
        // BoundingBox returns the 6-field JSON (`{"xmin":_,..,"zmax":_}`);
        // `dispatch_bounding_box` decodes it (reusing `parse_bbox_axis_extents`
        // per axis) into `Value::BoundingBox` of two `Point3<Length>` corners.
        "bounding_box" => dispatch_bounding_box(kernel, handle, diagnostics),
        // Unrecognised name — `is_geometry_query_call` gates the callers, so this
        // is unreachable in practice; return `None` defensively.
        _ => None,
    }
}

/// Rewrite every geometry-query leaf in `expr` to a `Literal` of its
/// kernel-dispatched Value, returning a fresh expression the standard pure
/// evaluator can fold. Used only by the nested case of
/// [`try_eval_geometry_query`].
///
/// A geometry-query leaf whose handle arg is unresolvable folds to
/// `Literal(Value::Undef)`, so the enclosing arithmetic propagates `Undef`
/// (strict Undef propagation in `eval_expr`).
///
/// Recursion descends through `BinOp` / `UnOp` — the arithmetic wrappers the
/// frozen Physical spec shape uses (`mass = volume(geometry) *
/// material.density`). Every other node kind is cloned unchanged: an off-path
/// subtree (no nested query, e.g. the `material.density` operand) is reproduced
/// exactly, and a query nested inside an un-handled wrapper kind stays unfolded
/// so `eval_expr` yields `Undef` — the same outcome as the cell's compiled
/// default (a conservative downgrade, never a wrong value). Extend this match
/// if a future trait nests a geometry query inside a richer wrapper.
///
/// CROSS-SCHEDULER REACH (task 4358 ε amendment): the non-query `FunctionCall`-
/// args recursion arm below is NOT UnifiedDag-only — this function is shared
/// geometry-fold code reached on BOTH scheduler paths. On `LegacyMultiPass` it
/// runs inside `post_process_geometry_queries` → `try_eval_geometry_query`
/// case (b) for every VALUE CELL whose `default_expr` is a non-query
/// `FunctionCall` wrapping a geometry-query leaf (e.g.
/// `let fits = fits_build_volume(bounding_box(part), bounding_box(envelope))`).
/// Before ε added this arm the outer call fell through the `_` arm un-folded, so
/// its inner leaves never folded and `eval_expr` (kernel-less) yielded `Undef`;
/// with the arm the leaves fold first and `eval_expr` computes a concrete value.
/// This is therefore a shared CORRECTNESS fix (Undef/error → real value), and the
/// one documented exception to ε's "LegacyMultiPass stays byte-identical" claim —
/// limited to that specific non-query-wrapper cell shape. Pinned on the legacy
/// path by `tests/unified_dag_geometry_executors.rs::
/// legacy_multipass_folds_nonquery_functioncall_value_cell`.
///
/// PERFORMANCE: every geometry-query leaf is dispatched independently, so an
/// expression repeating an identical call (e.g. `volume(g) + volume(g)`) issues
/// one kernel round-trip per occurrence, and the enclosing
/// `post_process_geometry_queries` re-runs this rewrite on every build path
/// (including cache-hit builds). For the frozen Physical spec shape each query
/// cell holds a single call, so this is one cheap round-trip and negligible. If
/// these expressions grow, memoize dispatch results per
/// `(function_name, GeometryHandleId)` within a single rewrite so repeated
/// leaves reuse one round-trip — deliberately NOT done here as it is
/// unobservable at the current single-query scope.
pub(crate) fn rewrite_geometry_queries(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    kernel: &dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::CompiledExpr {
    match &expr.kind {
        // Geometry-query leaf → Literal of its dispatched Value.
        reify_ir::CompiledExprKind::FunctionCall { function, args }
            if is_geometry_query_call(expr) =>
        {
            let value = dispatch_geometry_query_call(
                function.name.as_str(),
                args,
                named_steps,
                kernel,
                diagnostics,
            )
            .unwrap_or(reify_ir::Value::Undef);
            reify_ir::CompiledExpr::literal(value, expr.result_type.clone())
        }
        // Non-query outer FunctionCall (task 4358 ε): recurse into each argument
        // so inner geometry-query leaves fold, but leave the outer call's
        // identity (function + arity + result type) intact. The leaf arm above
        // (guarded by `is_geometry_query_call`) wins for recognised query calls;
        // this arm handles every OTHER FunctionCall — e.g. the constraint shape
        // `fits_build_volume(bounding_box(..), bounding_box(..))` — so its inner
        // query leaves resolve instead of being left un-folded (→ Undef) by the
        // `_` fallthrough. Reached on BOTH scheduler paths (it also folds legacy
        // non-query-wrapper VALUE cells via `post_process_geometry_queries`) — see
        // the CROSS-SCHEDULER REACH note in this function's doc comment.
        reify_ir::CompiledExprKind::FunctionCall { function, args } => {
            let rewritten_args: Vec<reify_ir::CompiledExpr> = args
                .iter()
                .map(|a| rewrite_geometry_queries(a, named_steps, kernel, diagnostics))
                .collect();
            // No public `function_call` constructor: rebuild manually with a
            // fresh content hash mirroring `compile_expr`'s combine order
            // (qualified_name + each arg hash), per expr.rs `map_value_refs`.
            let mut content_hash = reify_core::ContentHash::of(&[reify_ir::TAG_FUNCTION_CALL])
                .combine(reify_core::ContentHash::of_str(&function.qualified_name));
            for a in &rewritten_args {
                content_hash = content_hash.combine(a.content_hash);
            }
            reify_ir::CompiledExpr {
                kind: reify_ir::CompiledExprKind::FunctionCall {
                    function: function.clone(),
                    args: rewritten_args,
                },
                result_type: expr.result_type.clone(),
                content_hash,
            }
        }
        reify_ir::CompiledExprKind::BinOp { op, left, right } => reify_ir::CompiledExpr::binop(
            *op,
            rewrite_geometry_queries(left, named_steps, kernel, diagnostics),
            rewrite_geometry_queries(right, named_steps, kernel, diagnostics),
            expr.result_type.clone(),
        ),
        reify_ir::CompiledExprKind::UnOp { op, operand } => reify_ir::CompiledExpr::unop(
            *op,
            rewrite_geometry_queries(operand, named_steps, kernel, diagnostics),
            expr.result_type.clone(),
        ),
        // Off-path subtree or un-handled wrapper kind — clone unchanged (see the
        // function doc for why this is conservative, never wrong).
        _ => expr.clone(),
    }
}

/// Issue a scalar-returning kernel query (`Volume` / `SurfaceArea` /
/// `MaxDeviation`) and wrap the `Value::Real` (or, defensively,
/// `Value::Scalar`) reply through the `Value::from_real_scalar` chokepoint: a
/// dimensioned result becomes `Value::Scalar { si_value, dimension }`, while a
/// dimensionless result collapses to `Value::Real` (Invariant V — no code path
/// constructs a `Value::Scalar { dimension.is_dimensionless() }`).
///
/// Returns `Some(Value::Undef)` + one Warning on:
/// - a kernel error,
/// - an unexpected reply type (PRD §4 defensive downgrade),
/// - a **non-finite or negative** kernel value — a degenerate result (NaN /
///   ±Inf) or a negative measurement (impossible for volume / area /
///   deviation) propagating as a valid `Scalar` would silently corrupt
///   downstream arithmetic; surfacing it as Undef + Warning matches PRD §4.
///
/// Mirrors `dispatch_edge_length`.
fn dispatch_scalar_query(
    kernel: &dyn reify_ir::GeometryKernel,
    query: reify_ir::GeometryQuery,
    dimension: reify_core::DimensionVector,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(&query) {
        // Both reply shapes — a bare `Real` and the defensive `Scalar` — carry a
        // single magnitude that must be finite and non-negative to stand for a
        // volume / area / deviation. Validate them identically (a NaN / ±Inf /
        // negative magnitude in EITHER shape is downgraded to Undef + Warning),
        // then collapse through the `from_real_scalar` chokepoint (dimensionless
        // → Value::Real, dimensioned → Value::Scalar; Invariant V).
        Ok(reify_ir::Value::Real(v)) | Ok(reify_ir::Value::Scalar { si_value: v, .. })
            if v.is_finite() && v >= 0.0 =>
        {
            Some(reify_ir::Value::from_real_scalar(v, dimension))
        }
        Ok(reify_ir::Value::Real(v)) | Ok(reify_ir::Value::Scalar { si_value: v, .. }) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name}(...) kernel returned a non-finite or negative value ({v}); \
                 cell left at Undef",
            )));
            Some(reify_ir::Value::Undef)
        }
        Ok(unexpected) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name}(...) kernel reply has unexpected type (expected Real, \
                 got {unexpected:?}); cell left at Undef",
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name}(...) kernel query failed: {err}",
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Issue a `BoundingBox` query and decode the canonical 6-field JSON reply
/// (`{"xmin":_,"ymin":_,"zmin":_,"xmax":_,"ymax":_,"zmax":_}`) into
/// `Value::BoundingBox { min, max }` — two `Point3<Length>` corners. Reuses
/// `topology_selectors::parse_bbox_axis_extents` once per axis (the same parser
/// the extremal selectors use) rather than introducing a new 6-field decoder.
///
/// Returns `Some(Value::Undef)` + one Warning on a kernel error or malformed
/// reply (PRD §4 defensive downgrade), mirroring the volume/area/centroid arms.
/// The `?`-chain unifies the kernel `query` error and the per-axis parse error
/// (both `reify_ir::QueryError`) into the single `Err` arm.
fn dispatch_bounding_box(
    kernel: &dyn reify_ir::GeometryKernel,
    handle: GeometryHandleId,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    fn decode(
        kernel: &dyn reify_ir::GeometryKernel,
        handle: GeometryHandleId,
    ) -> Result<reify_ir::Value, reify_ir::QueryError> {
        let reply = kernel.query(&reify_ir::GeometryQuery::BoundingBox(handle))?;
        let (xmin, xmax) = crate::topology_selectors::parse_bbox_axis_extents(&reply, b'x')?;
        let (ymin, ymax) = crate::topology_selectors::parse_bbox_axis_extents(&reply, b'y')?;
        let (zmin, zmax) = crate::topology_selectors::parse_bbox_axis_extents(&reply, b'z')?;
        Ok(reify_ir::Value::BoundingBox {
            min: Box::new(reify_ir::Value::Point(vec![
                reify_ir::Value::length(xmin),
                reify_ir::Value::length(ymin),
                reify_ir::Value::length(zmin),
            ])),
            max: Box::new(reify_ir::Value::Point(vec![
                reify_ir::Value::length(xmax),
                reify_ir::Value::length(ymax),
                reify_ir::Value::length(zmax),
            ])),
        })
    }

    match decode(kernel, handle) {
        Ok(value) => Some(value),
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "bounding_box(...) kernel query/parse failed: {err}; cell left at Undef",
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Issue a query whose kernel reply is the canonical JSON-Point3
/// (`{"x":_,"y":_,"z":_}`) wire format and unwrap to a
/// `Value::Point(vec![length, length, length])`. Returns
/// `Some(Value::Undef)` (with a Warning diagnostic) on a kernel error or a
/// malformed reply. Shared by `closest_point` (`ClosestPointOnShape`),
/// `center_of_mass` (`CenterOfMass`), and the whole-handle `centroid`
/// (`Centroid`, task 3608) — all return the identical JSON-Point3 encoding per
/// the `GeometryQuery` doc, so a single decode path serves them.
///
/// Takes `&dyn` (not `&mut dyn`): `GeometryKernel::query` is `&self`, so an
/// immutable borrow suffices, and `&mut dyn` call sites reborrow to `&dyn`
/// automatically.
pub(super) fn dispatch_point3_length_reply(
    kernel: &dyn reify_ir::GeometryKernel,
    query: &reify_ir::GeometryQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(query) {
        Ok(value) => match crate::topology_selectors::parse_xyz_value(&value, helper_name) {
            Ok([x, y, z]) => Some(reify_ir::Value::Point(vec![
                reify_ir::Value::length(x),
                reify_ir::Value::length(y),
                reify_ir::Value::length(z),
            ])),
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{} kernel reply parse failed: {}",
                    helper_name, err
                )));
                Some(reify_ir::Value::Undef)
            }
        },
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Issue a `FaceNormalAt` query and mint the kernel's JSON-Point3 reply
/// (`{"x":_,"y":_,"z":_}`) into a unit `Value::Direction` through
/// `UnitVec3::from_vector`, which normalises a non-unit reply.
///
/// Models the same defensive-downgrade contract as `dispatch_point3_length_reply`:
/// each failure is one Warning plus `Some(Value::Undef)`.
/// - Kernel `Err` → "`normal` kernel query failed: …"
/// - Malformed reply (non-String or bad JSON) → "`normal` kernel reply parse failed: …"
/// - A zero or non-finite reply → "`normal` kernel reply is not a unit direction: …"
///
/// Powers `TopologySelectorHelper::Normal` (task 3615, KGQ-ζ; a Direction since
/// direction-typing θ-b).
pub(super) fn dispatch_normal_direction(
    kernel: &mut dyn reify_ir::GeometryKernel,
    query: &reify_ir::GeometryQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(query) {
        Ok(value) => match crate::topology_selectors::parse_xyz_value(&value, helper_name) {
            Ok(raw) => match reify_ir::UnitVec3::from_vector(raw) {
                Ok(unit) => Some(reify_ir::Value::Direction(unit)),
                Err(fault) => {
                    diagnostics.push(Diagnostic::warning(format!(
                        "{helper_name} kernel reply is not a unit direction: {fault}"
                    )));
                    Some(reify_ir::Value::Undef)
                }
            },
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{} kernel reply parse failed: {}",
                    helper_name, err
                )));
                Some(reify_ir::Value::Undef)
            }
        },
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Dispatch a `length(curve)` query for `TopologySelectorHelper::Length`
/// (task 3622, KGQ-ν).
///
/// Issues `GeometryQuery::EdgeLength(handle)` and wraps the reply as
/// `Value::length(metres)`. Returns `Some(Value::Undef)` + one Warning on
/// Err or an unexpected kernel reply type (PRD §4 defensive-downgrade contract).
pub(super) fn dispatch_edge_length(
    kernel: &mut dyn reify_ir::GeometryKernel,
    handle: reify_ir::GeometryHandleId,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(&reify_ir::GeometryQuery::EdgeLength(handle)) {
        Ok(reify_ir::Value::Real(l)) => Some(reify_ir::Value::length(l)),
        Ok(reify_ir::Value::Scalar { si_value, .. }) => Some(reify_ir::Value::length(si_value)),
        Ok(unexpected) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} kernel reply has unexpected type (expected Real, got {unexpected:?}); \
                 cell left at Undef",
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} kernel query failed: {err}",
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Dispatch a `perimeter(surface)` query for `TopologySelectorHelper::Perimeter`
/// (task 3622, KGQ-ν).
///
/// Composes `kernel.extract_edges(face_kh)` + per-edge `EdgeLength`. On any
/// extract error or per-edge non-Real reply, emits exactly one Warning and
/// returns `Some(Value::Undef)` (PRD §4 defensive-downgrade contract).
pub(super) fn dispatch_perimeter(
    kernel: &mut dyn reify_ir::GeometryKernel,
    face_kh: reify_ir::GeometryHandleId,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let edges = match kernel_calls::extract_edges(kernel, face_kh) {
        Ok(e) => e,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} extract_edges failed: {err}",
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    // Degenerate face: no boundary edges → silent 0.0 would mask a real kernel
    // problem; downgrade like the other failure modes instead.
    if edges.is_empty() {
        diagnostics.push(Diagnostic::warning(format!(
            "{helper_name} extract_edges returned no boundary edges for face \
             {face_kh:?}; degenerate geometry; cell left at Undef",
        )));
        return Some(reify_ir::Value::Undef);
    }
    let mut total_m = 0.0_f64;
    for edge_id in &edges {
        match kernel.query(&reify_ir::GeometryQuery::EdgeLength(*edge_id)) {
            Ok(reify_ir::Value::Real(l)) => total_m += l,
            Ok(reify_ir::Value::Scalar { si_value, .. }) => total_m += si_value,
            Ok(unexpected) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{helper_name} EdgeLength for edge {edge_id:?} has unexpected type \
                     (expected Real, got {unexpected:?}); cell left at Undef",
                )));
                return Some(reify_ir::Value::Undef);
            }
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{helper_name} EdgeLength for edge {edge_id:?} failed: {err}",
                )));
                return Some(reify_ir::Value::Undef);
            }
        }
    }
    Some(reify_ir::Value::length(total_m))
}

/// Dispatch a `curvature(shape, point)` query for `TopologySelectorHelper::Curvature`
/// (task 3621, KGQ-μ).
///
/// Strategy: try `SurfaceCurvatureAt{handle, u=px, v=py}` first. If the kernel
/// returns Ok, decode the `[[κ_max,0],[0,κ_min]]` nested-List wire value into a
/// `Value::Matrix` of `Value::Scalar{si_value, dimension: DimensionVector::CURVATURE}`
/// (rad·m⁻¹) cells. If the kernel returns Err, retry as
/// `CurveCurvatureAt{handle,px,py,pz}` and return
/// `Value::Scalar{si_value: κ, dimension: DimensionVector::CURVATURE}`. If both
/// fail, emit exactly one Warning naming `helper_name` and return
/// `Some(Value::Undef)`.
///
/// The kernel's raw κ is tagged here, and this is where the arc measure is
/// asserted: η = 1, so the value passes through unchanged.
///
/// The surface wire note: the kernel encodes the principal-curvature matrix as a
/// diagonal `[[kappa_max, 0.0], [0.0, kappa_min]]` (InertiaTensor wire convention)
/// so trace/2 = mean curvature H and det = Gaussian curvature K.
pub(super) fn dispatch_curvature(
    kernel: &mut dyn reify_ir::GeometryKernel,
    handle: reify_ir::GeometryHandleId,
    point: [f64; 3],
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // Try surface first: (px, py) → (u, v) per design decision §3.
    let surface_query = reify_ir::GeometryQuery::SurfaceCurvatureAt {
        handle,
        u: point[0],
        v: point[1],
    };
    if let Ok(value) = kernel.query(&surface_query) {
        return Some(parse_curvature_matrix_reply(
            &value,
            helper_name,
            diagnostics,
        ));
    }
    // Err(_): fall through to curve form

    // Retry as curve: full 3D world point.
    let curve_query = reify_ir::GeometryQuery::CurveCurvatureAt {
        handle,
        px: point[0],
        py: point[1],
        pz: point[2],
    };
    match kernel.query(&curve_query) {
        Ok(reify_ir::Value::Real(kappa)) => Some(reify_ir::Value::Scalar {
            si_value: kappa,
            dimension: reify_core::DimensionVector::CURVATURE,
        }),
        Ok(unexpected) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} kernel reply has unexpected type (expected Real for curve curvature, \
                 got {unexpected:?}); cell left at Undef",
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} kernel query failed: {err}",
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Decode the kernel's `[[κ_max, 0.0], [0.0, κ_min]]` nested-List reply into a
/// `Value::Matrix` of `Value::Scalar{si_value, dimension: DimensionVector::CURVATURE}`
/// (rad·m⁻¹) cells.
///
/// On any parse failure emits a Warning and returns `Value::Undef` (same
/// defensive-downgrade contract as `dispatch_normal_direction`).
fn parse_curvature_matrix_reply(
    value: &reify_ir::Value,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> reify_ir::Value {
    let rows = match value {
        reify_ir::Value::List(rows) if rows.len() == 2 => rows,
        other => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name} kernel reply parse failed: expected 2-row List, got {other:?}",
            )));
            return reify_ir::Value::Undef;
        }
    };
    let mut matrix_rows: Vec<Vec<reify_ir::Value>> = Vec::with_capacity(2);
    for (i, row) in rows.iter().enumerate() {
        let cells = match row {
            reify_ir::Value::List(cells) if cells.len() == 2 => cells,
            other => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{helper_name} kernel reply parse failed: row {i} is not a 2-element List, \
                     got {other:?}",
                )));
                return reify_ir::Value::Undef;
            }
        };
        let mut matrix_row: Vec<reify_ir::Value> = Vec::with_capacity(2);
        for (j, cell) in cells.iter().enumerate() {
            let si_value = match cell {
                reify_ir::Value::Real(v) => *v,
                other => {
                    diagnostics.push(Diagnostic::warning(format!(
                        "{helper_name} kernel reply parse failed: cell [{i}][{j}] is not Real, \
                         got {other:?}",
                    )));
                    return reify_ir::Value::Undef;
                }
            };
            matrix_row.push(reify_ir::Value::Scalar {
                si_value,
                dimension: reify_core::DimensionVector::CURVATURE,
            });
        }
        matrix_rows.push(matrix_row);
    }
    reify_ir::Value::Matrix(matrix_rows)
}

/// Issue an `InertiaTensor` query and re-wrap the kernel's row-of-row
/// `Value::List` reply into a nested `Value::Tensor(rows_of_tensors)` where
/// each element is a `Value::Scalar { si_value, dimension: MOMENT_OF_INERTIA }`.
///
/// The kernel returns raw dimensionless `Value::Real` cell values
/// (`[[m11,m12,m13],[m21,m22,m23],[m31,m32,m33]]`) because
/// `GeometryQuery::InertiaTensor` predates the dimensioned-Scalar wrap; the
/// eval-side owns the MomentOfInertia tagging so the result matches the
/// compile-time `Tensor<2,3,MomentOfInertia>` cell type from
/// `topology_selector_result_type`.
///
/// This tag is the INV-AD-1 MOI kernel crossing. A kernel integrates the mass
/// second moment ∫ρr²dV, which is kg·m²; the rotational inertia Reify names is
/// kg·m²/rad² (#5825). η² = 1 rad², so the crossing leaves every si_value
/// unchanged. Catalogued in docs/legibility/design-invariants.md ("Crossing
/// catalogue and identities").
///
/// Returns `Some(Value::Undef)` (with a Warning diagnostic) on a kernel
/// error or any malformed shape (non-List reply, non-List row, non-numeric
/// element). Same defensive-downgrade contract as
/// `dispatch_point3_length_reply`.
pub(super) fn dispatch_inertia_tensor(
    kernel: &mut dyn reify_ir::GeometryKernel,
    query: &reify_ir::GeometryQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let malformed = |diagnostics: &mut Vec<Diagnostic>, detail: String| {
        diagnostics.push(Diagnostic::warning(format!(
            "{} kernel reply malformed: {}",
            helper_name, detail
        )));
        Some(reify_ir::Value::Undef)
    };
    let reply = match kernel.query(query) {
        Ok(v) => v,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let rows = match &reply {
        reify_ir::Value::List(rows) => rows,
        other => {
            return malformed(
                diagnostics,
                format!("expected Value::List, got {:?}", other),
            );
        }
    };
    let mass_second_moment =
        reify_core::DimensionVector::MASS.mul(&reify_core::DimensionVector::AREA);
    let mut tensor_rows = Vec::with_capacity(rows.len());
    for row in rows {
        let cols = match row {
            reify_ir::Value::List(cols) => cols,
            other => {
                return malformed(
                    diagnostics,
                    format!("expected Value::List row, got {:?}", other),
                );
            }
        };
        let mut tensor_cols = Vec::with_capacity(cols.len());
        for col in cols {
            // The kernel emits dimensionless Value::Real; accept a
            // dimensionless Scalar, a kg·m² mass-second-moment Scalar (the
            // crossing input) or an already-rotational-inertia Scalar too, so
            // the dispatch stays kernel-implementation agnostic (mirrors
            // kernel_distance's Real|Scalar leniency).
            let si = match col {
                reify_ir::Value::Real(v) => *v,
                reify_ir::Value::Scalar {
                    si_value,
                    dimension,
                } if *dimension == reify_core::DimensionVector::DIMENSIONLESS
                    || *dimension == mass_second_moment
                    || *dimension == reify_core::DimensionVector::MOMENT_OF_INERTIA =>
                {
                    *si_value
                }
                other => {
                    return malformed(
                        diagnostics,
                        format!("expected numeric tensor element, got {:?}", other),
                    );
                }
            };
            tensor_cols.push(reify_ir::Value::Scalar {
                si_value: si,
                dimension: reify_core::DimensionVector::MOMENT_OF_INERTIA,
            });
        }
        tensor_rows.push(reify_ir::Value::Tensor(tensor_cols));
    }
    Some(reify_ir::Value::Tensor(tensor_rows))
}

/// Issue a `PointOnShape` query and unwrap to a `Value::Bool(_)`. Returns
/// `Some(Value::Undef)` (with a Warning diagnostic) on a kernel error or a
/// non-Bool reply.
pub(super) fn dispatch_point_on_shape(
    kernel: &mut dyn reify_ir::GeometryKernel,
    query: &reify_ir::GeometryQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(query) {
        Ok(reify_ir::Value::Bool(b)) => Some(reify_ir::Value::Bool(b)),
        Ok(other) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel returned non-Bool value {:?}; treating as undefined",
                helper_name, other
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Issue a `SurfaceAngle` query and unwrap to a `Value::angle(rad)`. Returns
/// `Some(Value::Undef)` (with a Warning diagnostic) on a kernel error or a
/// non-numeric reply.
pub(super) fn dispatch_surface_angle(
    kernel: &mut dyn reify_ir::GeometryKernel,
    query: &reify_ir::GeometryQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match kernel.query(query) {
        Ok(reify_ir::Value::Real(rad)) => Some(reify_ir::Value::angle(rad)),
        // Some mock kernels store the angle as an angle-dimensioned Scalar
        // — accept either form so the dispatch is kernel-implementation
        // agnostic (mirrors `kernel_distance`'s Real|Scalar leniency).
        // Bind `dimension` (not `..`) so a wrong-dimensioned Scalar (e.g.
        // LENGTH) is caught rather than silently reinterpreted as radians.
        // Mirrors `resolve_point3_length_arg`'s tightened LENGTH check
        // introduced in commit 8c464177db (task 2324): debug_assert FIRST,
        // then if-fall-through in release.
        //
        // DIMENSIONLESS is accepted alongside ANGLE as a deliberate
        // compatibility trade-off: some mock kernels return raw f64 values
        // without attaching a dimension tag (see
        // `MockGeometryKernel::with_surface_angle_result`). A production kernel
        // returning DIMENSIONLESS for an angle would itself violate the type
        // contract — this leniency is intentional test-support compatibility,
        // not because DIMENSIONLESS is a valid angle dimension in real kernels.
        Ok(reify_ir::Value::Scalar {
            si_value,
            dimension,
        }) => {
            debug_assert!(
                dimension == reify_core::DimensionVector::ANGLE
                    || dimension == reify_core::DimensionVector::DIMENSIONLESS,
                "dispatch_surface_angle: expected ANGLE- or DIMENSIONLESS-dimensioned Scalar, \
                 got dimension {:?} (si_value={}); kernel cell type is Type::angle() per \
                 compile-time wiring",
                dimension,
                si_value
            );
            if dimension != reify_core::DimensionVector::ANGLE
                && dimension != reify_core::DimensionVector::DIMENSIONLESS
            {
                diagnostics.push(Diagnostic::warning(format!(
                    "{} kernel returned wrong-dimensioned Scalar \
                     (dimension={}, si_value={}); treating as undefined",
                    helper_name, dimension, si_value
                )));
                return Some(reify_ir::Value::Undef);
            }
            Some(reify_ir::Value::angle(si_value))
        }
        Ok(other) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel returned non-numeric value {:?}; treating as undefined",
                helper_name, other
            )));
            Some(reify_ir::Value::Undef)
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

#[cfg(test)]
mod tests;
