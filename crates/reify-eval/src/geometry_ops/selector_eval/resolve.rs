//! The `ResolveSelector` coercion, `try_eval_resolve_selector`, and the
//! selector-to-list and index helpers it resolves through.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::KernelHandle;

use super::live::{reconstruct_selector_value, try_eval_topology_selector};

/// Kernel-bearing evaluation of the compiler-inserted `ResolveSelector`
/// coercion node and `IndexAccess` over a selector (task 4118 γ, step-6).
///
/// `ResolveSelector { selector }` → reconstruct the inner `Value::Selector`
/// (PREFERRED: inline from a nested selector `FunctionCall`, sidestepping
/// value-cell ordering; else a `ValueRef` to an already-patched selector cell),
/// call the single `selector_resolve::resolve` executor, and wrap the
/// canonical-order handle ids as a `Value::List` of `Value::GeometryHandle`
/// sub-handles via `make_sub_handle`.
///
/// `IndexAccess { object: ResolveSelector{..} | <selector FunctionCall>, index }`
/// → resolve the selector to its list then return the indexed element (the
/// `faces(s)[i]` curvature shape).
///
/// Returns `None` for any other expr shape (the geometry_ops `None`-means-skip
/// contract: the cell is left for a sibling pass / the pure eval path).
pub(crate) fn try_eval_resolve_selector(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    table: &reify_ir::TopologyAttributeTable,
    realized_reprs: &HashMap<reify_core::identity::RealizationNodeId, reify_ir::ReprKind>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match &expr.kind {
        reify_ir::CompiledExprKind::ResolveSelector { selector } => {
            resolve_selector_to_list(selector, named_steps, values, kernel, table, realized_reprs, diagnostics)
        }
        reify_ir::CompiledExprKind::IndexAccess { object, index } => {
            // Only handle IndexAccess whose object is a selector / ResolveSelector;
            // ordinary collection indexing is owned by the pure eval_expr path.
            let inner_selector = match &object.kind {
                reify_ir::CompiledExprKind::ResolveSelector { selector } => selector.as_ref(),
                reify_ir::CompiledExprKind::FunctionCall { .. } => object.as_ref(),
                _ => return None,
            };
            match resolve_selector_to_list(
                inner_selector,
                named_steps,
                values,
                kernel,
                table,
                realized_reprs,
                diagnostics,
            )? {
                reify_ir::Value::List(elems) => {
                    let idx = resolve_index_usize(index, values)?;
                    Some(crate::realized_world::index_selected_element(
                        elems,
                        idx,
                        diagnostics,
                    ))
                }
                // resolve_selector_to_list downgraded to Undef (kernel error) —
                // propagate so the cell is visibly degraded rather than skipped.
                other => Some(other),
            }
        }
        // `single(<selector>)` (task 4118 γ): the single()/list-helper coercion
        // site (compiler step-10) wraps the selector argument in a
        // `ResolveSelector`, so a `single(faces_by_normal(...))` cell compiles to
        // `FunctionCall { "single", [ResolveSelector{..}] }`. The pure eval path
        // cannot resolve the inner `ResolveSelector` (no kernel), so resolve it
        // HERE and unwrap the unique element — yielding the `Geometry` handle that
        // `single`'s `single(List<Geometry>) → Geometry` contract promises. This
        // is the runtime half of the single()/list-helper coercion (the golden
        // `top = single(faces_by_normal(b, +Z, 1deg))` shape).
        //
        // LOCKSTEP with the compiler: the set of coercing list-helpers is named
        // by `reify_compiler::coerce::COERCING_LIST_HELPERS` (currently just
        // `single`). This arm is the runtime counterpart that constant's doc
        // requires — it is intentionally hard-pinned to `"single"` (not the whole
        // set) because the unwrap-the-unique-element logic below is `single`'s
        // specific `single(List<Geometry>) → Geometry` semantics. If a new
        // coercing helper is ever added to `COERCING_LIST_HELPERS`, it needs its
        // OWN arm here implementing that helper's semantics (e.g. `first` → index
        // 0), not a widening of this `== "single"` guard.
        reify_ir::CompiledExprKind::FunctionCall { function, args }
            if function.name == "single" && args.len() == 1 =>
        {
            let selector_expr = match &args[0].kind {
                reify_ir::CompiledExprKind::ResolveSelector { selector } => selector.as_ref(),
                // Defensive: a bare selector FunctionCall (un-coerced) — still ours.
                reify_ir::CompiledExprKind::FunctionCall { .. } => &args[0],
                // Any other arg shape (a real List, a ValueRef to a List, …) is
                // owned by the pure eval_expr path — skip.
                _ => return None,
            };
            match resolve_selector_to_list(
                selector_expr,
                named_steps,
                values,
                kernel,
                table,
                realized_reprs,
                diagnostics,
            ) {
                Some(reify_ir::Value::List(elems)) => Some(
                    crate::realized_world::unwrap_single_list(elems, diagnostics),
                ),
                // resolve_selector_to_list downgraded to Undef (kernel error) —
                // propagate so the cell is visibly degraded rather than skipped.
                Some(other) => Some(other),
                // resolve_selector_to_list returned None: the arg is not a
                // Value::Selector (relational selectors — shared_edges, siblings_of_face,
                // ancestor_faces_of_edge, adjacent_faces — evaluate to Value::List via
                // try_eval_topology_selector, NOT Value::Selector, so
                // reconstruct_selector_value returns None). Fallback: resolve the
                // selector_expr via the topology-selector path and unwrap the unique
                // element (task #4873 — the deferred EDGE half of #4857).
                None => match try_eval_topology_selector(
                    selector_expr,
                    named_steps,
                    values,
                    kernel,
                    diagnostics,
                ) {
                    Some(reify_ir::Value::List(elems)) => Some(
                        crate::realized_world::unwrap_single_list(elems, diagnostics),
                    ),
                    // Topology selector resolved to a non-List value or None —
                    // propagate unchanged (non-List) or fall through to pure eval (None).
                    other => other,
                },
            }
        }
        _ => None,
    }
}

/// Reconstruct the `Value::Selector` denoted by `selector_expr` and resolve it
/// to its sub-handle list via
/// [`resolve_selector_value_to_list`](crate::realized_world::resolve_selector_value_to_list).
/// Shared by the `ResolveSelector` and `IndexAccess`-over-selector arms of
/// [`try_eval_resolve_selector`].
///
/// Returns `None` when the inner expr is not a selector we can reconstruct (so
/// the caller skips the cell).
fn resolve_selector_to_list(
    selector_expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    table: &reify_ir::TopologyAttributeTable,
    realized_reprs: &HashMap<reify_core::identity::RealizationNodeId, reify_ir::ReprKind>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let sv = reconstruct_selector_value(selector_expr, named_steps, values, kernel, diagnostics)?;
    crate::realized_world::resolve_selector_value_to_list(
        &sv,
        kernel,
        table,
        realized_reprs,
        diagnostics,
    )
}

/// Resolve an `IndexAccess` index expr to a `usize`. Accepts an `Int` literal or
/// a `ValueRef` to an `Int` cell; returns `None` for anything else or a negative
/// index (the caller then leaves the cell untouched).
fn resolve_index_usize(
    index: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
) -> Option<usize> {
    let v = match &index.kind {
        reify_ir::CompiledExprKind::Literal(v) => v,
        reify_ir::CompiledExprKind::ValueRef(id) => values.get(id)?,
        _ => return None,
    };
    match v {
        reify_ir::Value::Int(i) if *i >= 0 => Some(*i as usize),
        _ => None,
    }
}
