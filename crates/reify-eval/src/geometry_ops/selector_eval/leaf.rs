//! The kernel-free leaf selector constructors and the target resolvers they
//! share with the symbolic and live dispatch.

use reify_core::Diagnostic;

use super::helper::TopologySelectorHelper;
use crate::geometry_ops::args::positional::{
    resolve_angle_scalar_arg, resolve_axis_index_arg, resolve_direction_arg,
    resolve_edge_curve_kind_arg, resolve_extremal_sense_arg, resolve_face_surface_kind_arg,
    resolve_length_scalar_arg, resolve_range_dim_arg
};

/// Resolve a selector constructor's parent-solid argument (`arg[0]`) to a
/// [`reify_ir::value::GeometryHandleRef`] target, accepting **both** symbolic
/// (`kernel_handle=None`, eval path) and realized (`kernel_handle=Some`, build path)
/// handles (task 4118 γ, widened by R2b task #4653).
///
/// Falls through to `None` (cell stays at `Value::Undef`) for any non-`ValueRef`
/// expr, a missing cell, or a cell that holds a non-`GeometryHandle` value
/// (PRD invariant #2: never partially-construct a selector target).
///
/// **Used exclusively by [`try_build_kernel_free_leaf_selector`]** so that the
/// widening (accepting `None`) cannot leak into build-path callers that require a
/// realized handle.  All other call sites use the realized-only
/// [`resolve_selector_target`], which wraps this function and additionally requires
/// `kernel_handle.is_some()`.
pub(in crate::geometry_ops) fn resolve_symbolic_selector_target(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
) -> Option<reify_ir::value::GeometryHandleRef> {
    let cell_id = match &expr.kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    let value = values.get(cell_id)?;
    value.as_geometry_handle_ref()
}

/// Realized-only variant of [`resolve_symbolic_selector_target`]: requires
/// `kernel_handle.is_some()` and returns `None` for a symbolic handle
/// (`kernel_handle=None`).
///
/// Used by `datum_projection::try_eval_feature_datum_projection`, the build-path named-leaf ctor
/// `live::eval_named_leaf_selector_ctor`, and the two non-kernel-free build-path
/// topology-selector helpers (`AdjacentFaces`/`SharedEdges`) — all of which need
/// a live kernel handle to proceed.  Preserves the pre-R2b contract for every
/// call site except the new kernel-free leaf path.
pub(in crate::geometry_ops) fn resolve_selector_target(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
) -> Option<reify_ir::value::GeometryHandleRef> {
    let ghr = resolve_symbolic_selector_target(expr, values)?;
    ghr.kernel_handle?;
    Some(ghr)
}

/// Resolve a `Feature`-typed argument expr to its [`reify_ir::FeatureId`]
/// (task 4831, P3β). Mirrors [`resolve_symbolic_selector_target`]: only a
/// `ValueRef` to a cell holding `Value::Feature(fid)` resolves; any other
/// expr shape, a missing cell, or a cell holding a non-`Feature` value
/// returns `None` (PRD invariant #2: never partially-construct a selector).
///
/// Used exclusively by [`try_build_kernel_free_leaf_selector`]'s
/// `CreatedByFeature`/`SplitByFeature` arms to resolve the `f : Feature`
/// argument — the sibling of `resolve_symbolic_selector_target`'s `solid`
/// argument resolution.
fn resolve_feature_arg(
    expr: &reify_ir::CompiledExpr,
    values: &reify_ir::ValueMap,
) -> Option<reify_ir::FeatureId> {
    let cell_id = match &expr.kind {
        reify_ir::CompiledExprKind::ValueRef(id) => id,
        _ => return None,
    };
    match values.get(cell_id)? {
        reify_ir::Value::Feature(fid) => Some(fid.clone()),
        _ => None,
    }
}

/// Shared kernel-free leaf selector constructor, called by BOTH the eval-path
/// `symbolic::try_eval_symbolic_topology_selector` and the build-path
/// `live::try_eval_topology_selector` for the 9 kernel-free leaf constructors
/// (task #4653 R2b, suggestion 2 — eliminates drift risk between the two paths).
///
/// Uses [`resolve_symbolic_selector_target`] (accepts `kernel_handle=None`) so
/// that eval-path symbolic targets flow through unchanged, while build-path targets
/// (always realized, `Some`) are handled identically to before.  Arity is assumed
/// valid — callers must check `helper.expected_arity()` before dispatching.
///
/// Returns `None` for every `TopologySelectorHelper` variant that is NOT one of
/// the 9 kernel-free leaf ctors (e.g. `ClosestPoint`, `AdjacentFaces`,
/// composition `Union`/`Intersect`/`Difference`, named-leaf `Face`/`Edge`).
pub(in crate::geometry_ops) fn try_build_kernel_free_leaf_selector(
    helper: TopologySelectorHelper,
    args: &[reify_ir::CompiledExpr],
    values: &reify_ir::ValueMap,
    function_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match helper {
        // ── arity-1 All-leaf ctors ──────────────────────────────────────────
        TopologySelectorHelper::Edges => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::All,
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::Faces => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::All,
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::MidSurface => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByRole(reify_ir::Role::MidSurfaceFace),
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::Vertices => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Vertex,
                target,
                reify_ir::value::LeafQuery::All,
                function_name,
                diagnostics,
            )
        }
        // ── arity-2 predicate-leaf ctors ───────────────────────────────────
        TopologySelectorHelper::EdgesByLength => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let (min_m, max_m) = resolve_range_dim_arg(
                &args[1],
                values,
                reify_core::DimensionVector::LENGTH,
                function_name,
                "length_range",
                diagnostics,
            )?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::ByLength { min_m, max_m },
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::FacesByArea => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let (min_m2, max_m2) = resolve_range_dim_arg(
                &args[1],
                values,
                reify_core::DimensionVector::AREA,
                function_name,
                "area_range",
                diagnostics,
            )?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByArea { min_m2, max_m2 },
                function_name,
                diagnostics,
            )
        }
        // ── arity-3 predicate-leaf ctors ───────────────────────────────────
        TopologySelectorHelper::FacesByNormal => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let dir =
                resolve_direction_arg(&args[1], values, function_name, "dir", diagnostics)?;
            let tol_rad =
                resolve_angle_scalar_arg(&args[2], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByNormal {
                    dir: dir.components(),
                    tol_rad,
                },
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::EdgesParallelTo => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let axis =
                resolve_direction_arg(&args[1], values, function_name, "axis", diagnostics)?;
            let tol_rad =
                resolve_angle_scalar_arg(&args[2], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::ByParallel {
                    axis: axis.components(),
                    tol_rad,
                },
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::EdgesAtHeight => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let z_m =
                resolve_length_scalar_arg(&args[1], values, function_name, "z", diagnostics)?;
            let tol_m =
                resolve_length_scalar_arg(&args[2], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::ByHeight { z_m, tol_m },
                function_name,
                diagnostics,
            )
        }
        // ── Task 3523: selector_vocabulary_v2 leaf-predicate ctors ──────────
        // arity-3 perpendicular ctors (solid, dir, tol) — reuse the faces_by_normal
        // arg-parse path verbatim; ByPerpendicular is kind-agnostic so the kind is
        // fixed by the constructor name (Face vs Edge).
        TopologySelectorHelper::FacesPerpendicularTo => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let axis =
                resolve_direction_arg(&args[1], values, function_name, "axis", diagnostics)?;
            let tol_rad =
                resolve_angle_scalar_arg(&args[2], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByPerpendicular {
                    axis: axis.components(),
                    tol_rad,
                },
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::EdgesPerpendicularTo => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let axis =
                resolve_direction_arg(&args[1], values, function_name, "axis", diagnostics)?;
            let tol_rad =
                resolve_angle_scalar_arg(&args[2], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::ByPerpendicular {
                    axis: axis.components(),
                    tol_rad,
                },
                function_name,
                diagnostics,
            )
        }
        // arity-2 surface/curve-kind ctors (solid, name) — string literal → enum.
        TopologySelectorHelper::FacesBySurfaceKind => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let kind =
                resolve_face_surface_kind_arg(&args[1], values, function_name, diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::BySurfaceKind(kind),
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::EdgesByCurveKind => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let kind =
                resolve_edge_curve_kind_arg(&args[1], values, function_name, diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Edge,
                target,
                reify_ir::value::LeafQuery::ByCurveKind(kind),
                function_name,
                diagnostics,
            )
        }
        // arity-4 extremal ctors (solid, axis, sense, tol) — registered Face-kind.
        TopologySelectorHelper::ExtremalByBbox => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let axis_index =
                resolve_axis_index_arg(&args[1], values, function_name, diagnostics)?;
            let max =
                resolve_extremal_sense_arg(&args[2], values, function_name, diagnostics)?;
            let tol_m =
                resolve_length_scalar_arg(&args[3], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByExtremalBbox { axis_index, max, tol_m },
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::ExtremalByCentroid => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let axis_index =
                resolve_axis_index_arg(&args[1], values, function_name, diagnostics)?;
            let max =
                resolve_extremal_sense_arg(&args[2], values, function_name, diagnostics)?;
            let tol_m =
                resolve_length_scalar_arg(&args[3], values, function_name, "tol", diagnostics)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::ByExtremalCentroid { axis_index, max, tol_m },
                function_name,
                diagnostics,
            )
        }
        // ── arity-2 provenance leaf ctors (task 4831, P3β) ──────────────────
        // args[0]: parent solid (resolve_symbolic_selector_target, as above).
        // args[1]: the feature f : Feature (resolve_feature_arg — the sibling
        // arg resolver for a Value::Feature(fid) ValueRef).
        TopologySelectorHelper::CreatedByFeature => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let fid = resolve_feature_arg(&args[1], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::CreatedByFeature(fid),
                function_name,
                diagnostics,
            )
        }
        TopologySelectorHelper::SplitByFeature => {
            let target = resolve_symbolic_selector_target(&args[0], values)?;
            let fid = resolve_feature_arg(&args[1], values)?;
            build_leaf_selector(
                reify_core::ty::SelectorKind::Face,
                target,
                reify_ir::value::LeafQuery::SplitByFeature(fid),
                function_name,
                diagnostics,
            )
        }
        // ── task 5202: edge-class sugar, `NAME(solid[, tol])` ───────────────
        TopologySelectorHelper::TopEdges => {
            build_edge_class_leaf(args, values, function_name, diagnostics, |tol_rad| {
                reify_ir::value::LeafQuery::BoundaryOfFacesByNormal {
                    dir: [0.0, 0.0, 1.0],
                    tol_rad,
                }
            })
        }
        TopologySelectorHelper::BottomEdges => {
            build_edge_class_leaf(args, values, function_name, diagnostics, |tol_rad| {
                reify_ir::value::LeafQuery::BoundaryOfFacesByNormal {
                    dir: [0.0, 0.0, -1.0],
                    tol_rad,
                }
            })
        }
        TopologySelectorHelper::VerticalEdges => {
            build_edge_class_leaf(args, values, function_name, diagnostics, |tol_rad| {
                reify_ir::value::LeafQuery::ByParallel {
                    axis: [0.0, 0.0, 1.0],
                    tol_rad,
                }
            })
        }
        TopologySelectorHelper::ConcaveEdges => {
            build_edge_class_leaf(args, values, function_name, diagnostics, |tol_rad| {
                reify_ir::value::LeafQuery::ByConvexity {
                    convexity: reify_ir::value::EdgeConvexity::Concave,
                    tol_rad,
                }
            })
        }
        TopologySelectorHelper::ConvexEdges => {
            build_edge_class_leaf(args, values, function_name, diagnostics, |tol_rad| {
                reify_ir::value::LeafQuery::ByConvexity {
                    convexity: reify_ir::value::EdgeConvexity::Convex,
                    tol_rad,
                }
            })
        }
        // Non-kernel-free helpers (kernel-bearing, composition, named-leaf):
        // return None so the cell stays at Value::Undef.
        _ => None,
    }
}

/// The `tol` an edge-class sugar ctor uses when the call omits it: 1°.
const EDGE_CLASS_DEFAULT_TOL_RAD: f64 = std::f64::consts::PI / 180.0;

/// Mint an edge-class sugar leaf (task 5202): `args[0]` is the solid and the
/// optional `args[1]` the Angle `tol` (default [`EDGE_CLASS_DEFAULT_TOL_RAD`]);
/// `query_for_tol` fixes the class.
fn build_edge_class_leaf(
    args: &[reify_ir::CompiledExpr],
    values: &reify_ir::ValueMap,
    function_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
    query_for_tol: impl FnOnce(f64) -> reify_ir::value::LeafQuery,
) -> Option<reify_ir::Value> {
    let target = resolve_symbolic_selector_target(&args[0], values)?;
    let tol_rad = match args.get(1) {
        Some(tol) => resolve_angle_scalar_arg(tol, values, function_name, "tol", diagnostics)?,
        None => EDGE_CLASS_DEFAULT_TOL_RAD,
    };
    build_leaf_selector(
        reify_core::ty::SelectorKind::Edge,
        target,
        query_for_tol(tol_rad),
        function_name,
        diagnostics,
    )
}

/// Package a kernel-FREE leaf `Value::Selector` (task 4118 γ): the 7
/// predicate/all selector constructors evaluate to a typed
/// `Value::Selector(kind)` pairing the parent solid handle (`target`) with a
/// `LeafQuery` describing the predicate. NO kernel query is issued here — the
/// `Selector → List<Geometry>` resolution is deferred to the compiler-inserted
/// `ResolveSelector` coercion node, executed by `selector_resolve::resolve`
/// (K2/BT7: zero kernel queries during construction).
///
/// `kind` and `query.required_kind()` are statically matched at every call site
/// below, so the K1 kind-closure check in `SelectorValue::leaf` never fails in
/// practice; the defensive `Err` arm emits a Warning and leaves the cell at
/// `Undef` rather than silently dropping it.
pub(in crate::geometry_ops) fn build_leaf_selector(
    kind: reify_core::ty::SelectorKind,
    target: reify_ir::value::GeometryHandleRef,
    query: reify_ir::value::LeafQuery,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    match reify_ir::value::SelectorValue::leaf(kind, target, query) {
        Ok(sv) => Some(reify_ir::Value::Selector(sv)),
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{helper_name}: selector kind-closure violation ({err:?}); cell left at Undef"
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

#[cfg(test)]
mod tests;
