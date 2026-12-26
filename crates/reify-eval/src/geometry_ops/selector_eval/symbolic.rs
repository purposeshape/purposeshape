//! The kernel-free eval-path dispatch for the selector constructors over a
//! symbolic target, and the post-walk pass that mints their cells.

use std::collections::HashSet;

use reify_core::Diagnostic;

use super::helper::TopologySelectorHelper;
use super::leaf::{
    build_leaf_selector, resolve_symbolic_selector_target, try_build_kernel_free_leaf_selector,
};
use crate::geometry_ops::args::positional::resolve_string_literal_arg;
use crate::realized_world::first_leaf_target;

/// Single source of truth for the kernel-free symbolic-eval selector-ctor
/// name→helper map. A `Some(helper)` result means the named ctor is wired into
/// the `eval()`/`eval_cached()` surface (via [`try_eval_symbolic_topology_selector`])
/// and is EXPECTED to mint a `Value::Selector` there without a kernel; `None`
/// means the name is kernel-bearing / unknown and resolves only on the
/// `build()` path.
///
/// Both the dispatcher ([`try_eval_symbolic_topology_selector`]) and clause-8's
/// "still in the α net" guard ([`is_symbolic_eval_wired_selector_ctor`]) read
/// this ONE map, so the EVAL_WIRED set can never drift between them — adding a
/// new kernel-free leaf ctor here automatically (a) lets it resolve on eval and
/// (b) keeps it OUT of the build-only exemption, with no second edit.
///
/// Module-private (not `pub(crate)`): both callers live in this module, and the
/// private `TopologySelectorHelper` return type must not leak past it
/// (`private_interfaces` lint, `-D warnings` in the gate).
fn symbolic_eval_helper_for_name(name: &str) -> Option<TopologySelectorHelper> {
    Some(match name {
        "faces" => TopologySelectorHelper::Faces,
        "edges" => TopologySelectorHelper::Edges,
        "mid_surface" => TopologySelectorHelper::MidSurface,
        // task 4368: 0-D All-leaf ctor — mirrors faces/edges with Vertex kind.
        "vertices" => TopologySelectorHelper::Vertices,
        "edges_by_length" => TopologySelectorHelper::EdgesByLength,
        "faces_by_area" => TopologySelectorHelper::FacesByArea,
        "faces_by_normal" => TopologySelectorHelper::FacesByNormal,
        "edges_parallel_to" => TopologySelectorHelper::EdgesParallelTo,
        "edges_at_height" => TopologySelectorHelper::EdgesAtHeight,
        // task 3523: selector_vocabulary_v2 leaf-predicate ctors (kernel-free).
        "faces_perpendicular_to" => TopologySelectorHelper::FacesPerpendicularTo,
        "edges_perpendicular_to" => TopologySelectorHelper::EdgesPerpendicularTo,
        "faces_by_surface_kind" => TopologySelectorHelper::FacesBySurfaceKind,
        "edges_by_curve_kind" => TopologySelectorHelper::EdgesByCurveKind,
        "extremal_by_bbox" => TopologySelectorHelper::ExtremalByBbox,
        "extremal_by_centroid" => TopologySelectorHelper::ExtremalByCentroid,
        // task 4831 (P3β): feature-provenance leaf ctors (kernel-free).
        "created_by_feature" => TopologySelectorHelper::CreatedByFeature,
        "split_by_feature" => TopologySelectorHelper::SplitByFeature,
        // task 5202: edge-class sugar (kernel-free).
        "top_edges" => TopologySelectorHelper::TopEdges,
        "bottom_edges" => TopologySelectorHelper::BottomEdges,
        "vertical_edges" => TopologySelectorHelper::VerticalEdges,
        "concave_edges" => TopologySelectorHelper::ConcaveEdges,
        "convex_edges" => TopologySelectorHelper::ConvexEdges,
        // task #5120 R2c: selector-composition algebra. Pure reconstruct over
        // already-minted Value::Selector operands (no kernel query) — see
        // reconstruct_selector_value_symbolic / eval_variadic_composition_symbolic.
        "union" => TopologySelectorHelper::Union,
        "intersect" => TopologySelectorHelper::Intersect,
        "difference" => TopologySelectorHelper::Difference,
        // task #5120 R2c: named-leaf ctors. Pure reconstruct (target resolved
        // symbolically, tag resolved kernel-free) — see
        // resolve_named_leaf_target_symbolic / eval_named_leaf_selector_ctor_symbolic.
        "face" => TopologySelectorHelper::Face,
        "edge" => TopologySelectorHelper::Edge,
        "solid_body" => TopologySelectorHelper::SolidBody,
        "vertex" => TopologySelectorHelper::Vertex,
        _ => return None,
    })
}

/// `true` iff `expr` is a `FunctionCall` to a selector constructor that the
/// kernel-free symbolic-eval pass ([`symbolic_eval_helper_for_name`] /
/// [`try_eval_symbolic_topology_selector`]) resolves — i.e. it is EXPECTED to
/// mint a `Value::Selector` on the `eval()`/`eval_cached()` surface.
///
/// Such a call is NOT build-only: clause 8 uses this as the guard that keeps
/// the α stale-Undef net TIGHT. A well-formed leaf ctor that is still `Undef`
/// post-eval with all deps resolved is a genuine bug (wrong arity, or a
/// scheduling miss where its target was not minted in time), which must remain
/// a violation rather than be silently exempted.
///
/// BY-NAME only: it does not check whether a *given* call's operands are
/// resolved yet, so a composition cell reading a still-build-only cross-cell
/// operand looks identical to the inline-nested-operand shape R2c targets.
/// That's not a net hole — clause 4 (the dependency-resolution exemption)
/// runs before clause 8 and independently exempts the cell the moment any
/// of its `reads` is unresolved. See
/// `seeded_composition_over_unresolved_cross_cell_operand_is_exempted_by_dependency_clause`
/// (`tests/no_stale_undef_invariant_gate.rs`).
pub(crate) fn is_symbolic_eval_wired_selector_ctor(expr: &reify_ir::CompiledExpr) -> bool {
    matches!(
        &expr.kind,
        reify_ir::CompiledExprKind::FunctionCall { function, .. }
            if symbolic_eval_helper_for_name(&function.name).is_some()
    )
}

/// `true` iff `expr` is a `FunctionCall` that *consumes* a geometry- or
/// selector-typed value — at least one argument of `Type::Geometry` /
/// `Type::Selector` / `Type::AnySelector`.
///
/// This is the STRUCTURAL rule at the heart of clause 8's build-only
/// classifier (task γ / #4954): a `FunctionCall` that consumes geometry/
/// selector but is NOT [`is_symbolic_eval_wired_selector_ctor`] can only
/// resolve against a realized kernel on the `build()`/`tessellate()` path.
/// Keyed on argument *types* (which the compiler has already resolved), it
/// CLOSES the open-ended geometry-consumer class the former clause-8 name
/// lists kept missing — GD&T `max_deviation`, `split`, `feature`, the
/// conformance queries, and any future geometry-arg consumer — with no
/// per-name upkeep.
///
/// The `face`/`edge`/`solid_body`/`vertex` named-leaf ctors and composition
/// `union`/`intersect`/`difference` also satisfy this predicate, but since
/// task #5120 R2c they are ALSO [`is_symbolic_eval_wired_selector_ctor`], so
/// clause 8's AND-rule no longer classifies them as build-only. Exception:
/// the overloaded solid-CSG `union`/`intersect`/`difference` booleans take
/// `Value::GeometryHandle` operands, not `Value::Selector`, so the symbolic
/// reconstruct returns `None` and those calls stay `Undef` until `build()` —
/// exempted by clause 7's `Type::Geometry` carve-out, not clause 8, as the
/// R2c tests assert.
///
/// It does NOT cover build-only queries that consume ABSTRACTED handles
/// rather than a geometry-typed arg — the kernel geometry-query family's
/// `angle` (over direction vectors) and the kinematic/dynamics queries (over
/// mechanism snapshots + body-ids). Those remain registry-keyed in
/// [`is_build_only_dispatch_call`]; they are a bounded, stable set, not the
/// growing class this structural rule exists to absorb.
///
/// Deliberately `FunctionCall`-only: geometry/selector-receiver `MethodCall`s
/// (the feature→datum projections) are governed by the narrow, receiver-type-
/// gated
/// [`is_feature_datum_projection_call`](crate::geometry_ops::query::is_feature_datum_projection_call),
/// so this rule does not broaden method-call exemptions beyond that documented
/// set.
pub(crate) fn consumes_geometry_or_selector(expr: &reify_ir::CompiledExpr) -> bool {
    fn is_geometry_or_selector(t: &reify_core::Type) -> bool {
        matches!(
            t,
            reify_core::Type::Geometry
                | reify_core::Type::Selector(_)
                | reify_core::Type::AnySelector
        )
    }
    match &expr.kind {
        reify_ir::CompiledExprKind::FunctionCall { args, .. } => {
            args.iter().any(|a| is_geometry_or_selector(&a.result_type))
        }
        _ => false,
    }
}

/// Kernel-FREE sibling of `live::reconstruct_selector_value` for the symbolic
/// eval-path composition arms (task #5120 R2c). Same PREFERRED/fallback
/// shape — inline reconstruction from a nested selector `FunctionCall` (via
/// the kernel-free [`try_eval_symbolic_topology_selector`], NOT the
/// kernel-bearing `live::try_eval_topology_selector`) or a `ValueRef` to an
/// already-patched `Value::Selector` cell — but with no kernel and no
/// `named_steps` in scope.
///
/// Returns `None` for any other expr shape OR a non-`Selector` resolved
/// value — this doubles as the OVERLOAD DISAMBIGUATION for the solid-CSG
/// booleans that share the `union`/`intersect`/`difference` names: a solid
/// boolean's operands are `Value::GeometryHandle`, not `Value::Selector`, so
/// this returns `None` and the caller's composition mint falls through
/// (leaving the cell `Undef`, `Type::Geometry`-exempt via clause 7).
fn reconstruct_selector_value_symbolic(
    arg: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::value::SelectorValue> {
    match &arg.kind {
        reify_ir::CompiledExprKind::FunctionCall { .. } => {
            match try_eval_symbolic_topology_selector(arg, values, diagnostics)? {
                reify_ir::Value::Selector(sv) => Some(sv),
                // FunctionCall resolved to a non-selector (e.g. Undef) —
                // not ours to wrap.
                _ => None,
            }
        }
        reify_ir::CompiledExprKind::ValueRef(id) => match values.get(id) {
            Some(reify_ir::Value::Selector(sv)) => Some(sv.clone()),
            // Cell not yet patched to a selector / not a selector — skip.
            _ => None,
        },
        _ => None,
    }
}

/// Kernel-FREE sibling of `live::eval_variadic_composition` for the symbolic
/// eval-path `union`/`intersect`/`difference` arms (task #5120 R2c; binary
/// `difference` is adapted onto this shared path via
/// [`selector_value_difference_pair`] rather than duplicating the
/// kind-closure diagnostic text in its own inline arm).
///
/// Contract: operands are reconstructed into a local `scratch` buffer and
/// only merged into the caller's `diagnostics` once every operand resolves.
/// This keeps a `None` return silent for the overload-disambiguation case (a
/// solid-CSG-boolean operand is a `Value::GeometryHandle`, not a
/// `Value::Selector`, so it never resolves) even when a NESTED selector
/// operand pushed its own diagnostic (e.g. a kind-closure warning) before
/// itself failing to resolve. Dropping that nested diagnostic on this eval
/// pass is not a hole in the no-stale-Undef net: the outer cell still stays
/// `Value::Undef` and is still reported by `invariants.rs`; `build()`'s
/// kernel-bearing, unbuffered `eval_variadic_composition` re-emits the
/// specific warning later.
///
/// Malformed nested compositions are also always caught first at COMPILE
/// time (`E_SELECTOR_KIND_MISMATCH`, `selector_composition_result_type` in
/// `units.rs`), so no real program depends on this eval-time buffering to
/// surface a dropped nested diagnostic. Do not drain `scratch`
/// unconditionally on the `None` path — pinned by
/// `try_eval_symbolic_topology_selector_union_none_fallthrough_no_diagnostic_leak`
/// and `..._drops_scratch_after_leading_success` (`geometry_ops/tests.rs`).
///
/// The per-call `scratch = Vec::new()` (mirrored in
/// [`resolve_named_leaf_target_symbolic`]) is deliberately not lazy — an
/// empty allocation is cheap, and lazy-init would complicate the
/// buffer-then-merge contract above for no measurable gain.
fn eval_variadic_composition_symbolic(
    op_name: &str,
    args: &[reify_ir::CompiledExpr],
    values: &reify_ir::ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
    constructor: fn(
        Vec<reify_ir::value::SelectorValue>,
    ) -> Result<reify_ir::value::SelectorValue, reify_ir::value::SelectorError>,
) -> Option<reify_ir::Value> {
    let mut scratch = Vec::new();
    let children: Vec<reify_ir::value::SelectorValue> = args
        .iter()
        .map(|arg| reconstruct_selector_value_symbolic(arg, values, &mut scratch))
        .collect::<Option<Vec<_>>>()?;
    diagnostics.append(&mut scratch);
    match constructor(children) {
        Ok(sv) => Some(reify_ir::Value::Selector(sv)),
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{op_name}: selector kind-closure violation ({err:?}); cell left at Undef"
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

/// Adapts [`reify_ir::value::SelectorValue::difference`]'s binary signature
/// to the `Vec`-based constructor shape [`eval_variadic_composition_symbolic`]
/// expects, so `difference` shares that collect+construct+warning path
/// instead of duplicating it inline (task #5120 R2c). Only ever invoked with
/// exactly 2 elements — guaranteed by the `== 2` arity gate in
/// [`try_eval_symbolic_topology_selector`] before this is reached.
fn selector_value_difference_pair(
    children: Vec<reify_ir::value::SelectorValue>,
) -> Result<reify_ir::value::SelectorValue, reify_ir::value::SelectorError> {
    debug_assert_eq!(
        children.len(),
        2,
        "difference arity is gated to exactly 2 upstream"
    );
    let mut children = children.into_iter();
    let a = children
        .next()
        .expect("difference: exactly 2 operands (arity-gated)");
    let b = children
        .next()
        .expect("difference: exactly 2 operands (arity-gated)");
    reify_ir::value::SelectorValue::difference(a, b)
}

/// Kernel-FREE sibling of `live::resolve_named_leaf_target` for the symbolic
/// eval-path named-leaf ctors (task #5120 R2c). Primary path: the R2b
/// [`resolve_symbolic_selector_target`] (accepts `kernel_handle=None`).
/// Fallback: [`reconstruct_selector_value_symbolic`] + [`first_leaf_target`]
/// (the 4583 chained-first-arg form, e.g. `face(mid_surface(body),"r")`),
/// rooting the Named leaf at the input selector's parent-geometry target.
///
/// Mirrors [`eval_variadic_composition_symbolic`]'s scratch-buffer-then-merge
/// contract (see its doc comment): the fallback reconstruction is buffered
/// into a local `scratch` and only appended to `diagnostics` once a target
/// actually resolves, so a `None` return (`first_leaf_target` coming up
/// empty) can't leak a diagnostic.
///
/// Untested by design: `first_leaf_target` only returns `None` for an empty
/// `Union`/`Intersect` node, and `SelectorValue`'s validating constructors
/// (`union`/`intersect` reject empty children; the cached `hash` field is
/// private with no `Deserialize` impl) make that impossible to construct
/// through the public API. The buffering is kept for symmetry with the
/// composition path and as a guard should that invariant ever change.
fn resolve_named_leaf_target_symbolic(
    arg: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::value::GeometryHandleRef> {
    if let Some(ghr) = resolve_symbolic_selector_target(arg, values) {
        return Some(ghr);
    }
    let mut scratch = Vec::new();
    let sv = reconstruct_selector_value_symbolic(arg, values, &mut scratch)?;
    let target = first_leaf_target(&sv).cloned();
    if target.is_some() {
        diagnostics.append(&mut scratch);
    }
    target
}

/// Kernel-FREE sibling of `live::eval_named_leaf_selector_ctor` for the symbolic
/// eval-path (task #5120 R2c). Same two-arg shape (target, name) but resolves
/// the target via [`resolve_named_leaf_target_symbolic`] (symbolic-accepting,
/// itself scratch-buffered on its fallback path — see its doc comment) and
/// threads no kernel/named_steps.
///
/// Review amendment: target and name resolution are buffered into a shared
/// local `scratch` and merged into the caller's `diagnostics` only once BOTH
/// resolve — mirroring [`eval_variadic_composition_symbolic`]'s
/// scratch-then-merge-on-success-only contract. Previously each call wrote
/// straight into the caller's `diagnostics`: if the target resolved via the
/// fallback path (committing whatever it had buffered) but
/// `resolve_string_literal_arg` then failed on the name arg, the trailing
/// `?` returned `None` after that call had already pushed its own
/// ArgRejection diagnostic directly into the caller's `diagnostics` — a leak
/// that `build()`'s unbuffered, kernel-bearing `eval_named_leaf_selector_ctor`
/// would later duplicate when it re-resolves the same still-`Undef` cell.
fn eval_named_leaf_selector_ctor_symbolic(
    kind: reify_core::ty::SelectorKind,
    args: &[reify_ir::CompiledExpr],
    values: &reify_ir::ValueMap,
    function_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let mut scratch = Vec::new();
    let target = resolve_named_leaf_target_symbolic(&args[0], values, &mut scratch)?;
    let name = resolve_string_literal_arg(&args[1], values, function_name, "name", &mut scratch)?;
    diagnostics.append(&mut scratch);
    build_leaf_selector(
        kind,
        target,
        reify_ir::value::LeafQuery::Named(name),
        function_name,
        diagnostics,
    )
}

/// Kernel-FREE eval-path dispatch for the leaf, composition, and named-leaf
/// selector constructors over a SYMBOLIC target (R2b, task #4653; composition
/// + named-leaf added by R2c, task #5120).
///
/// Maps the function name to a [`TopologySelectorHelper`] via
/// [`symbolic_eval_helper_for_name`], runs the per-helper arity check
/// (`helper.expected_arity()`, mirroring `live::try_eval_topology_selector`'s
/// gate), then
/// dispatches: `union`/`intersect`/`difference` recurse through THIS
/// kernel-free dispatcher (via [`eval_variadic_composition_symbolic`] /
/// [`reconstruct_selector_value_symbolic`]) so an inline nested-leaf operand
/// (`union(faces_by_normal(b,up,tol), ...)`) resolves within the single mint
/// pass; `face`/`edge`/`solid_body`/`vertex` dispatch to
/// [`eval_named_leaf_selector_ctor_symbolic`]; every other (leaf) ctor falls
/// through to the shared [`try_build_kernel_free_leaf_selector`], unchanged
/// from R2b. Returns `None` for every kernel-bearing ctor and for any
/// non-`FunctionCall` expr shape — the cell stays at `Value::Undef` (R1a /
/// deferred to R3).
pub(crate) fn try_eval_symbolic_topology_selector(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // Must be a FunctionCall — anything else is not a selector constructor.
    let (function, args) = match &expr.kind {
        reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args),
        _ => return None,
    };

    // Kernel-free ctor name→helper (single source of truth). All other
    // helpers (kernel-bearing, named-leaf, unknown) → None.
    let helper = symbolic_eval_helper_for_name(&function.name)?;

    // Per-helper arity check (same contract as try_eval_topology_selector).
    if !helper.expected_arity().contains(&args.len()) {
        return None;
    }

    match helper {
        TopologySelectorHelper::Union => eval_variadic_composition_symbolic(
            "union",
            args,
            values,
            diagnostics,
            reify_ir::value::SelectorValue::union,
        ),
        TopologySelectorHelper::Intersect => eval_variadic_composition_symbolic(
            "intersect",
            args,
            values,
            diagnostics,
            reify_ir::value::SelectorValue::intersect,
        ),
        TopologySelectorHelper::Difference => eval_variadic_composition_symbolic(
            "difference",
            args,
            values,
            diagnostics,
            selector_value_difference_pair,
        ),
        TopologySelectorHelper::Face => eval_named_leaf_selector_ctor_symbolic(
            reify_core::ty::SelectorKind::Face,
            args,
            values,
            &function.name,
            diagnostics,
        ),
        TopologySelectorHelper::Edge => eval_named_leaf_selector_ctor_symbolic(
            reify_core::ty::SelectorKind::Edge,
            args,
            values,
            &function.name,
            diagnostics,
        ),
        TopologySelectorHelper::SolidBody => eval_named_leaf_selector_ctor_symbolic(
            reify_core::ty::SelectorKind::Body,
            args,
            values,
            &function.name,
            diagnostics,
        ),
        TopologySelectorHelper::Vertex => eval_named_leaf_selector_ctor_symbolic(
            reify_core::ty::SelectorKind::Vertex,
            args,
            values,
            &function.name,
            diagnostics,
        ),
        _ => try_build_kernel_free_leaf_selector(helper, args, values, &function.name, diagnostics),
    }
}


/// Kernel-free pass that mints `Value::Selector` cells for topology-selector
/// expressions over symbolic `GeometryHandle` targets (task #4653 R2b step-6).
///
/// Called immediately AFTER [`Engine::mint_symbolic_geometry_handles_into_values`]
/// at every eval-path entry point (eval / eval_cached / engine_edit) so the
/// symbolic body handle is already present in `values` when the selector cell
/// resolves its target via [`try_eval_symbolic_topology_selector`].
///
/// Walks every `template.value_cells` in `module.templates`.  For each cell
/// whose `default_expr` is a recognised kernel-free leaf selector constructor
/// (`faces`, `edges`, `mid_surface`, `vertices`, `faces_by_normal`,
/// `faces_by_area`, `edges_by_length`, `edges_parallel_to`, `edges_at_height`)
/// and whose current value is `Undef` or absent, dispatches
/// [`try_eval_symbolic_topology_selector`] and writes the returned
/// `Value::Selector` into `values`.
///
/// Cells already holding a non-`Undef` value (e.g. realized by the build
/// path), or whose expr is a kernel-bearing / unrecognised constructor, are
/// left untouched (`try_eval_symbolic_topology_selector` returns `None`).
///
/// **Collect-then-write** avoids a split-borrow conflict: the immutable
/// `&values` consumed by `try_eval_symbolic_topology_selector` is released
/// before the `&mut values` write-back.  This mirrors
/// `mint_symbolic_geometry_handles_into_values`.
///
/// **Single-pass sufficiency**: topology selectors do not chain through value
/// cells (build-path invariant, `engine_build.rs` `post_process_topology_selectors`),
/// so no entry in this loop depends on another selector cell being patched
/// first — one pass suffices.
///
/// **Return value (R3f, task #4946)**: the set of `ValueCellId`s this call
/// actually flipped Undef → non-Undef — i.e. every entry in `entries`, since
/// the collect loop above already skips cells holding a non-Undef value.
/// Callers feed this into [`crate::Engine::re_eval_consumers_of_in_walk_mints`]
/// (or its `_from_graph` sibling) so a same-pass consumer that read one of
/// these cells BEFORE this post-walk mint ran gets re-checked — closing the
/// gap for selector targets (e.g. a geometry LET) that have no value cell of
/// their own and so never resolve via the in-walk mint retry.
pub(crate) fn mint_symbolic_topology_selectors_into_values(
    module: &reify_compiler::CompiledModule,
    values: &mut reify_ir::ValueMap,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashSet<reify_core::identity::ValueCellId> {
    use reify_core::identity::ValueCellId;
    use reify_ir::Value;

    // Phase 1: collect (read pass — holds only `&values`).
    let mut entries: Vec<(ValueCellId, Value)> = Vec::new();
    for template in &module.templates {
        for cell in &template.value_cells {
            let Some(default_expr) = &cell.default_expr else {
                continue;
            };
            // Skip cells already holding a non-Undef value (e.g. realized by
            // the build path or an earlier sibling pass).
            match values.get(&cell.id) {
                Some(v) if !matches!(v, Value::Undef) => continue,
                _ => {}
            }
            if let Some(value) =
                try_eval_symbolic_topology_selector(default_expr, values, diagnostics)
            {
                entries.push((cell.id.clone(), value));
            }
        }
    }
    // Phase 2: write-back (requires `&mut values`; &values borrow already dropped).
    let mut flipped = HashSet::with_capacity(entries.len());
    for (cell_id, value) in entries {
        flipped.insert(cell_id.clone());
        values.insert(cell_id, value);
    }
    flipped
}
