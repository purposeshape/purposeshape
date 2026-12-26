//! The kernel-aware `@face`/`@edge` ad-hoc selector dispatch, `try_eval_ad_hoc_selector`.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, KernelHandle, kernel_calls};

use crate::geometry_ops::args::positional::resolve_string_literal_arg;
use crate::geometry_ops::pose::{FrameSubShapeKind, construct_frame_from_kernel};

// ─────────────────────────────────────────────────────────────────────────────
// Ad-hoc selector eval dispatch (task 3463)
//
// Layer 2 of the two-layer @face/@edge evaluation split.  Layer 1 (pure-expr
// @point) lives in `reify-expr/src/lib.rs`.  Here we wire the kernel-aware
// @face/@edge path, mirroring `try_eval_topology_selector` in structure.
//
// Why `pub` (not `pub(crate)`): integration tests in `tests/` are separate
// crates and cannot see `pub(crate)`.  The function is also re-exported from
// `lib.rs` for the same reason, following the `resolve_unique_by_attribute`
// precedent.
// ─────────────────────────────────────────────────────────────────────────────

/// Dispatch a `CompiledExprKind::AdHocSelector` expression through the engine
/// attribute table and geometry kernel, returning the resolved `Value::Frame`
/// (or `Some(Value::Undef)` on a diagnostic failure, or `None` if the
/// expression is not an `AdHocSelector` or the arg shapes are unsupported).
///
/// Called by `Engine::post_process_ad_hoc_selectors` after `eval_expr` has set
/// Face/Edge cells to `Value::Undef`.  Layer-1 (`@point`) was already resolved
/// by `eval_expr` directly, so `Point` arms here return `None` immediately.
///
/// # Arg-shape contract
/// - `expr.kind` must be `AdHocSelector` — anything else yields `None`.
/// - `base` must be a `Literal(Value::String(name))` — other shapes yield `None`
///   (cell stays at Undef).
/// - `args[0]` must be a `Literal(Value::String(label))` — same fall-through.
/// - `name` must exist in `named_steps` — miss yields `None`.
///
/// # Returns
/// - `Some(Value::Frame { origin, basis })` on success.
/// - `Some(Value::Undef)` on any diagnostic failure (resolver emits its own
///   `TopologyAttributeStale` Warning; kernel errors get a new Warning here).
/// - `None` for non-AdHocSelector, Point-kind, or unsupported arg shapes.
pub fn try_eval_ad_hoc_selector(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    kernel: &mut dyn reify_ir::GeometryKernel,
    table: &reify_ir::TopologyAttributeTable,
    selector_span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // (1) Must be an AdHocSelector — anything else is not applicable.
    let (base, selector_kind, args) = match &expr.kind {
        reify_ir::CompiledExprKind::AdHocSelector {
            base,
            selector_kind,
            args,
        } => (base.as_ref(), selector_kind, args),
        _ => return None,
    };

    // (2) Convert to the narrowed FrameSubShapeKind — Point maps to None and
    //     `?` early-returns here, keeping Point out of all downstream matches.
    //     Layer-1 (eval_expr) already resolved @point from literal coordinates.
    let frame_sub_shape_kind = FrameSubShapeKind::from_selector_kind(selector_kind)?;

    // (3+4) Extract the base name and the face/edge label via evaluate-then-accept
    //       (task ε). `try_eval_ad_hoc_selector` carries no `ValueMap` — its callers
    //       (`post_process_ad_hoc_selectors` in engine_build.rs + the ad_hoc_selector
    //       smoke tests) are outside task ε's module scope — so base/label evaluate
    //       against a LOCAL empty context. Ad-hoc base/label compile to string
    //       literals (reify_compiler expr.rs AdHocSelector), which evaluate
    //       identically against any context; a stray ValueRef degrades to quiet
    //       Undef exactly as before (no regression), while a defined-but-wrong value
    //       now emits a Warning. See resolve_string_literal_arg's doc-comment.
    let ad_hoc_values = reify_ir::ValueMap::new();
    let builtin = match &frame_sub_shape_kind {
        FrameSubShapeKind::Face => "@face",
        FrameSubShapeKind::Edge => "@edge",
    };
    let name = resolve_string_literal_arg(base, &ad_hoc_values, builtin, "base", diagnostics)?;

    let label = match args.first() {
        Some(a) => resolve_string_literal_arg(a, &ad_hoc_values, builtin, "label", diagnostics)?,
        None => return None,
    };

    // (5) Look up the base name in named_steps → KernelHandle, capturing both
    //     the GeometryHandleId and its producing kernel (#4351 step-6): the
    //     resolver must scope its lookups to that same kernel, or a
    //     cross-kernel build's attribute reads miss.
    let (handle, scope_kernel) = match named_steps.get(name.as_str()) {
        Some(kh) => (kh.id, kh.kernel),
        None => return None,
    };

    // (6) Extract sub-shape handles from the kernel.
    //     Exhaustive over Face/Edge — no Point arm needed (filtered above).
    let candidates: Vec<GeometryHandleId> = match frame_sub_shape_kind {
        FrameSubShapeKind::Face => match kernel_calls::extract_faces(kernel, handle) {
            Ok(faces) => faces,
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "@face(\"{label}\"): extract_faces({handle:?}) failed: {err}"
                )));
                return Some(reify_ir::Value::Undef);
            }
        },
        FrameSubShapeKind::Edge => match kernel_calls::extract_edges(kernel, handle) {
            Ok(edges) => edges,
            Err(err) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "@edge(\"{label}\"): extract_edges({handle:?}) failed: {err}"
                )));
                return Some(reify_ir::Value::Undef);
            }
        },
    };

    // (7) Build the AttributeQuery from the role keyword. A label that is not
    //     a role keyword yields no role/index, and the resolver reports it as
    //     an unresolved query.
    let query = crate::topology_attribute_resolver::AttributeQuery {
        role_and_index: crate::topology_attribute_resolver::role_keyword(&label),
        feature_id: None,
    };

    // (8) Resolve via the attribute table, scoped to the producing kernel.
    let resolution = crate::topology_attribute_resolver::resolve_unique_by_attribute(
        table,
        &candidates,
        &query,
        Some(selector_span),
        scope_kernel,
        diagnostics,
    );

    // (9) On Resolved: query kernel for Frame; on any other outcome: Some(Undef).
    //     The resolver already pushed its TopologyAttributeStale / AmbiguousAfterSplit
    //     Warning, so we only need to patch the cell value here.
    match resolution {
        crate::topology_attribute_resolver::AttributeResolution::Resolved(target_id) => {
            construct_frame_from_kernel(target_id, frame_sub_shape_kind, kernel, diagnostics)
        }
        _ => Some(reify_ir::Value::Undef),
    }
}
