//! The kernel-bearing topology-selector dispatch, `try_eval_topology_selector`,
//! with the composition, named-leaf and `flat_map` helpers it recurses through.

use std::collections::HashMap;

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, KernelHandle, kernel_calls};

use super::helper::TopologySelectorHelper;
use super::leaf::{build_leaf_selector, resolve_selector_target, try_build_kernel_free_leaf_selector};
use super::subhandles::{dispatch_filtered_subhandles, dispatch_shared_edges};
use crate::geometry_ops::args::named::decode_plane;
use crate::geometry_ops::args::positional::{
    resolve_density_arg, resolve_direction_arg, resolve_geometry_handle_arg,
    resolve_length_scalar_arg, resolve_parent_geometry_handle_arg, resolve_point3_length_arg,
    resolve_string_literal_arg
};
use crate::geometry_ops::kinematic::kernel_distance;
use crate::geometry_ops::query::{
    dispatch_curvature, dispatch_edge_length, dispatch_inertia_tensor,
    dispatch_normal_direction, dispatch_perimeter, dispatch_point3_length_reply,
    dispatch_point_on_shape, dispatch_surface_angle
};
use crate::realized_world::first_leaf_target;

/// Reconstruct a `SelectorValue` from a single compiled arg expression.
///
/// PREFERRED path: inline reconstruction from a nested selector FunctionCall
/// (no value-cell ordering dependency) via a recursive `try_eval_topology_selector`
/// call.  Fallback: a `ValueRef` pointing to an already-patched `Value::Selector`
/// cell in the `values` map.
///
/// Returns `None` for any other expr shape (the cell is not yet hydrated or does
/// not represent a selector) — the composition arm then returns `None`, leaving
/// the cell at `Value::Undef` for a subsequent pass.
///
/// Factored from the step-1 inline reconstruction in `resolve_selector_to_list`
/// (task 4119 δ, step-6) so the composition arms in `try_eval_topology_selector`
/// can reuse the same logic.
pub(in crate::geometry_ops) fn reconstruct_selector_value(
    arg: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::value::SelectorValue> {
    match &arg.kind {
        reify_ir::CompiledExprKind::FunctionCall { .. } => {
            match try_eval_topology_selector(arg, named_steps, values, kernel, diagnostics)? {
                reify_ir::Value::Selector(sv) => Some(sv),
                // FunctionCall resolved to a non-selector (e.g. adjacent_faces
                // → List, or Undef) — not ours to wrap.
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

/// Build a variadic selector composition (`union` or `intersect`) from a slice of
/// compiled args by reconstructing each child `SelectorValue` then calling the
/// provided constructor.  Parameterised by `constructor` so Union and Intersect
/// share the same collect+construct+error path and only differ in the fn they pass.
///
/// Returns `None` if any child cannot be reconstructed (cell stays Undef).
/// Returns `Some(Value::Undef)` + a Warning on `SelectorError` (defensive backstop
/// — compile-time `E_SELECTOR_KIND_MISMATCH` should have fired first).
fn eval_variadic_composition(
    op_name: &str,
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
    constructor: fn(
        Vec<reify_ir::value::SelectorValue>,
    ) -> Result<reify_ir::value::SelectorValue, reify_ir::value::SelectorError>,
) -> Option<reify_ir::Value> {
    let children: Vec<reify_ir::value::SelectorValue> = args
        .iter()
        .map(|arg| reconstruct_selector_value(arg, named_steps, values, kernel, diagnostics))
        .collect::<Option<Vec<_>>>()?;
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

/// Resolve the target [`reify_ir::value::GeometryHandleRef`] for the named-leaf
/// selector ctors (`face`, `edge`, `solid_body`, `vertex`), accepting EITHER a
/// realized `Value::GeometryHandle` OR a hydrated `Value::Selector` first arg
/// (task #4583).
///
/// - **Primary path**: [`resolve_selector_target`] — realized
///   `Value::GeometryHandle` cell; the pre-4583 path, kept primary.
/// - **Fallback path**: when `resolve_selector_target` returns `None`, attempt
///   [`reconstruct_selector_value`] + [`first_leaf_target`]`.cloned()` to extract
///   the input selector's parent-geometry target. This lets
///   `face(mid_surface(body), "region_0")` root its Named leaf at `body`'s GHR.
///
/// A multi-leaf union/intersect first arg narrows to [`first_leaf_target`] — a
/// documented v1 limitation; the single-leaf `mid_surface` consumer is the
/// in-scope case. Preserves the typed `Value::Selector` model with zero kernel
/// queries at construction (K2/BT7): the fallback never eagerly resolves handles.
///
/// Does NOT widen the shared [`resolve_selector_target`] (which feature-datum
/// projection + `AdjacentFaces`/`SharedEdges` require to return a realized handle).
fn resolve_named_leaf_target(
    arg: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::value::GeometryHandleRef> {
    // Primary: realized Value::GeometryHandle (pre-4583 path, kept primary).
    if let Some(ghr) = resolve_selector_target(arg, values) {
        return Some(ghr);
    }
    // Fallback: hydrated Value::Selector — extract the parent-geometry target
    // via first_leaf_target (left-most leaf walk), keeping the result a GHR
    // rather than an eager handle list (K2/BT7; preserves typed Selector model).
    let sv = reconstruct_selector_value(arg, named_steps, values, kernel, diagnostics)?;
    first_leaf_target(&sv).cloned()
}

/// Build a named-leaf selector (`face`, `edge`, `solid_body`, or `vertex`) from two
/// compiled args: `args[0]` is the geometry target (resolved via
/// [`resolve_named_leaf_target`], which accepts either a realized
/// `Value::GeometryHandle` or a hydrated `Value::Selector` — task #4583) and
/// `args[1]` is the tag string (extracted via [`resolve_string_literal_arg`]).
/// Parameterised by `kind` so all four named-leaf ctors share the same path.
fn eval_named_leaf_selector_ctor(
    kind: reify_core::ty::SelectorKind,
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    function_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let target =
        resolve_named_leaf_target(&args[0], named_steps, values, kernel, diagnostics)?;
    // Evaluate-then-accept (task ε): the named-leaf ctor threads the real
    // `values`, so the tag arg now resolves a `ValueRef → String` cell
    // (`face(body, label_var)`) in addition to an inline string literal; a
    // defined-but-wrong tag emits a Warning instead of falling through silently.
    let name = resolve_string_literal_arg(&args[1], values, function_name, "name", diagnostics)?;
    build_leaf_selector(
        kind,
        target,
        reify_ir::value::LeafQuery::Named(name),
        function_name,
        diagnostics,
    )
}

/// Kernel-aware `flat_map(list, |x| body)` over relational topology selectors,
/// e.g. `flat_map(adjacent_faces(b, top), |f| shared_edges(top, f))`: binds each
/// list element to the lambda param and concatenates the `List`s the body
/// yields through [`try_eval_topology_selector`].
///
/// `None` means "not mine; keep the pure-eval value". It is returned unless the
/// list arg is a `ValueRef` to a `List` or a call this function resolves to a
/// `List`, the lambda has one param and a `FunctionCall` body, and every
/// element's body resolves to a `List`. A `Selector`-valued list arg such as
/// `faces(b)` is not supported. `Some(Undef)` only propagates a kernel failure
/// the nested helper already reported. The diagnostics the walk's nested
/// helpers report are kept only with a `Some`: a declined cell leaves none.
///
/// A `ValueRef` list arg reads another selector cell's resolved `List`, so its
/// result depends on that cell being hydrated first: UnifiedDag's HydrateCell
/// walk guarantees it; the whole-template post-process sees it only when that
/// cell is declared first (see `Engine::post_process_topology_selectors`).
///
/// It is reached from inside `try_eval_topology_selector` so both hydration
/// ladders, a nested `flat_map` and the `single(...)` fallback share one entry.
fn try_eval_topology_flat_map(
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let mut walk_diagnostics = Vec::new();
    let walked = walk_topology_flat_map(args, named_steps, values, kernel, &mut walk_diagnostics)?;
    diagnostics.append(&mut walk_diagnostics);
    Some(walked)
}

/// The walk behind [`try_eval_topology_flat_map`]. It reports into
/// `diagnostics` even on the paths that return `None`.
fn walk_topology_flat_map(
    args: &[reify_ir::CompiledExpr],
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let [list_arg, lambda_arg] = args else {
        return None;
    };
    let (param_id, body) = match &lambda_arg.kind {
        reify_ir::CompiledExprKind::Lambda {
            param_ids, body, ..
        } if param_ids.len() == 1 => (&param_ids[0], body.as_ref()),
        _ => return None,
    };
    if !matches!(body.kind, reify_ir::CompiledExprKind::FunctionCall { .. }) {
        return None;
    }
    let items = match &list_arg.kind {
        reify_ir::CompiledExprKind::ValueRef(id) => match values.get(id)? {
            reify_ir::Value::List(items) => items.clone(),
            _ => return None,
        },
        reify_ir::CompiledExprKind::FunctionCall { .. } => {
            match try_eval_topology_selector(list_arg, named_steps, values, kernel, diagnostics)? {
                reify_ir::Value::List(items) => items,
                reify_ir::Value::Undef => return Some(reify_ir::Value::Undef),
                _ => return None,
            }
        }
        _ => return None,
    };
    let mut scope = values.clone();
    let mut out = Vec::new();
    for item in items {
        scope.insert(param_id.clone(), item);
        match try_eval_topology_selector(body, named_steps, &scope, kernel, diagnostics)? {
            reify_ir::Value::List(sub) => out.extend(sub),
            reify_ir::Value::Undef => return Some(reify_ir::Value::Undef),
            _ => return None,
        }
    }
    Some(reify_ir::Value::List(out))
}

// ── Topology-selector dispatch (tasks 2324, 2699) ────────────────────────────
//
// `try_eval_topology_selector` is the kernel-aware eval-time dispatch for the
// topology-selector helper family (PRD `docs/prds/topology-selectors.md`
// §3.9). Sibling to `try_eval_conformance_query` and
// `try_eval_kinematic_query` — same arg-shape / fall-through contract.
//
// ── Which names get eval dispatch here (task 2324) ──────────────────────────
//
// The per-name `match` at step (2) below is the SOURCE OF TRUTH for which
// helpers get a kernel-routed `Value` payload — NOT the compile-time recogniser
// `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` in `reify_compiler::units` (which is the
// broader classification list).
//
// Currently dispatched:
//   `closest_point(point, geometry)` → `GeometryQuery::ClosestPointOnShape`
//   `is_on(point, geometry)`         → `GeometryQuery::PointOnShape`
//   `angle_between_surfaces(a, b)`   → `GeometryQuery::SurfaceAngle`
//   `angle(a, b)`                    → pure-math acos (task 3614, KGQ-ε)
//   `contains(solid, point)`         → `GeometryQuery::Contains` (task 3611, KGQ-β)
//   `geo_equiv(left, right, tol)`   → `GeometryQuery::GeoEquiv`  (task 3613, KGQ-δ)
//
// ── Which names are compile-time typed but NOT eval-dispatched (task 2699) ──
//
// Task 2699 added 11 names to `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` and
// `topology_selector_result_type`, wiring their compile-time cell types.
// They fall through the `_ => return None` arm at step (2) below, so the
// cell stays at the `Value::Undef` set by the regular eval path.
// `value_type_kind_matches` accepts `Value::Undef` for any type
// (`reify_eval::lib:196`), so the cell typechecks until task 2691 wires
// the actual dispatch arms here:
//   `edges` / `faces`                       → List<Geometry>  (task 2691)
//   `edges_by_length` / `faces_by_area`     → List<Geometry>  (task 2691)
//   `faces_by_normal` / `edges_parallel_to` → List<Geometry>  (task 2691)
//   `edges_at_height`                       → List<Geometry>  (task 2691)
//   `adjacent_faces` / `shared_edges`       → List<Geometry>  (task 2691)
//   `center_of_mass`                        → Point3<Length>  (task 2691)
//   `moment_of_inertia`                     → Tensor<2,3,MI>  (task 2691)
//
// Arg-shape contract (applies to all dispatched names):
//   - Both args must be `ValueRef`s — literal / inline-call shapes fall
//     through to `None` so the cell stays at its compiled default
//     (`Value::Undef`). Pinned by the
//     `try_eval_topology_selector_*_literal_args_falls_through_to_none`
//     unit tests.
//   - For `closest_point` / `is_on`: args[0] must resolve in `values` to a
//     `Value::Point` of three Length-dimensioned scalars; args[1] must
//     resolve in `named_steps` to a `GeometryHandleId` (let-bound geometry).
//   - For `angle_between_surfaces`: both args must resolve in `named_steps`
//     to a `GeometryHandleId`.
//
// Returns:
//   `Some(Value::Point(vec![length, length, length]))` for `closest_point`
//                          (parsed from the kernel's JSON-Point3 reply).
//   `Some(Value::Bool(_))` for `is_on`.
//   `Some(Value::Scalar { dimension: ANGLE, .. })` for
//                          `angle_between_surfaces` and `angle`.
//   `Some(Value::Undef)`   on a kernel error or a malformed kernel reply
//                          (defensive downgrade with a Warning diagnostic);
//                          also for `angle` with zero-length / non-finite
//                          input (Warning emitted, no kernel call).
//   `None`                 when the expression is not a recognised
//                          topology-selector helper, or the arg shape is
//                          unsupported. Callers fall through to the cell's
//                          compiled default.
pub(crate) fn try_eval_topology_selector(
    expr: &reify_ir::CompiledExpr,
    named_steps: &HashMap<String, KernelHandle>,
    values: &reify_ir::ValueMap,
    kernel: &mut dyn reify_ir::GeometryKernel,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    // (1) Must be a FunctionCall — anything else is unsupported.
    let (function, args) = match &expr.kind {
        reify_ir::CompiledExprKind::FunctionCall { function, args } => (function, args),
        _ => return None,
    };

    // (1b) `flat_map` is a generic combinator, checked before the helper-name
    // match (which would reject it); it claims the cell only when its lambda
    // body resolves through this function.
    if function.name == "flat_map" {
        return try_eval_topology_flat_map(args, named_steps, values, kernel, diagnostics);
    }

    // (2) Must be one of the recognised helper names.
    let helper = match function.name.as_str() {
        "closest_point" => TopologySelectorHelper::ClosestPoint,
        "is_on" => TopologySelectorHelper::IsOn,
        "angle_between_surfaces" => TopologySelectorHelper::AngleBetweenSurfaces,
        "edges" => TopologySelectorHelper::Edges,
        "faces" => TopologySelectorHelper::Faces,
        // task 4536 — role-addressed mid-surface leaf ctor
        "mid_surface" => TopologySelectorHelper::MidSurface,
        "center_of_mass" => TopologySelectorHelper::CenterOfMass,
        "moment_of_inertia" => TopologySelectorHelper::MomentOfInertia,
        "edges_by_length" => TopologySelectorHelper::EdgesByLength,
        "faces_by_area" => TopologySelectorHelper::FacesByArea,
        "faces_by_normal" => TopologySelectorHelper::FacesByNormal,
        "edges_parallel_to" => TopologySelectorHelper::EdgesParallelTo,
        "edges_at_height" => TopologySelectorHelper::EdgesAtHeight,
        "adjacent_faces" => TopologySelectorHelper::AdjacentFaces,
        "shared_edges" => TopologySelectorHelper::SharedEdges,
        // task #4759 — relational-walk v2 selectors
        "siblings_of_face" => TopologySelectorHelper::SiblingsOfFace,
        "ancestor_faces_of_edge" => TopologySelectorHelper::AncestorFacesOfEdge,
        "angle" => TopologySelectorHelper::Angle,
        "contains" => TopologySelectorHelper::Contains,
        "geo_equiv" => TopologySelectorHelper::GeoEquiv,
        "normal" => TopologySelectorHelper::Normal,
        "curvature" => TopologySelectorHelper::Curvature,
        "length" => TopologySelectorHelper::Length,
        "perimeter" => TopologySelectorHelper::Perimeter,
        "distance" => TopologySelectorHelper::Distance,
        "intersects" => TopologySelectorHelper::Intersects,
        "split" => TopologySelectorHelper::Split,
        // task 4119 δ — selector-composition algebra
        "union" => TopologySelectorHelper::Union,
        "intersect" => TopologySelectorHelper::Intersect,
        "difference" => TopologySelectorHelper::Difference,
        // task 4119 δ — Named-leaf constructors (PRD §11.1)
        "face" => TopologySelectorHelper::Face,
        "edge" => TopologySelectorHelper::Edge,
        "solid_body" => TopologySelectorHelper::SolidBody,
        // task 4368 — 0-D vertex selector ctors
        "vertices" => TopologySelectorHelper::Vertices,
        "vertex" => TopologySelectorHelper::Vertex,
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
        _ => return None,
    };

    // (3) Per-helper arity check (`expected_arity` holds each helper's contract).
    if !helper.expected_arity().contains(&args.len()) {
        return None;
    }

    match helper {
        TopologySelectorHelper::ClosestPoint | TopologySelectorHelper::IsOn => {
            // args[0]: point ValueRef → values map → Value::Point of three Length scalars.
            let point =
                resolve_point3_length_arg(&args[0], values, &function.name, "point", diagnostics)?;
            // args[1]: geometry ValueRef → named_steps map → GeometryHandleId.
            let handle = resolve_geometry_handle_arg(&args[1], named_steps)?;

            match helper {
                TopologySelectorHelper::ClosestPoint => {
                    let query = reify_ir::GeometryQuery::ClosestPointOnShape {
                        handle,
                        px: point[0],
                        py: point[1],
                        pz: point[2],
                    };
                    dispatch_point3_length_reply(kernel, &query, &function.name, diagnostics)
                }
                TopologySelectorHelper::IsOn => {
                    // Use `reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` (= OCCT's
                    // `Precision::Confusion()`, ~1e-7) as the default tolerance for the
                    // v0.1 2-arg `is_on(point, geometry)` form.  The constant is the
                    // single source of truth shared between this dispatcher and
                    // `OcctKernel::point_on_shape`
                    // (`crates/reify-kernel-occt/src/lib.rs`).  A future explicit-
                    // tolerance overload `is_on(point, geometry, tol)` will plumb the
                    // user-supplied tolerance through here.
                    let query = reify_ir::GeometryQuery::PointOnShape {
                        handle,
                        px: point[0],
                        py: point[1],
                        pz: point[2],
                        tolerance: reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
                    };
                    dispatch_point_on_shape(kernel, &query, &function.name, diagnostics)
                }
                // Enumerate the complement explicitly (rather than `_`) so that
                // adding a new `TopologySelectorHelper` variant and grouping it
                // into the outer `ClosestPoint | IsOn` or-pattern forces the
                // compiler to error here instead of silently funnelling into
                // `unreachable!()`.
                TopologySelectorHelper::AngleBetweenSurfaces
                | TopologySelectorHelper::Edges
                | TopologySelectorHelper::Faces
                | TopologySelectorHelper::MidSurface
                | TopologySelectorHelper::CenterOfMass
                | TopologySelectorHelper::MomentOfInertia
                | TopologySelectorHelper::EdgesByLength
                | TopologySelectorHelper::FacesByArea
                | TopologySelectorHelper::FacesByNormal
                | TopologySelectorHelper::EdgesParallelTo
                | TopologySelectorHelper::EdgesAtHeight
                | TopologySelectorHelper::AdjacentFaces
                | TopologySelectorHelper::SharedEdges
                // task #4759 — relational-walk v2 selectors
                | TopologySelectorHelper::SiblingsOfFace
                | TopologySelectorHelper::AncestorFacesOfEdge
                | TopologySelectorHelper::Angle
                | TopologySelectorHelper::Contains
                | TopologySelectorHelper::GeoEquiv
                | TopologySelectorHelper::Normal
                | TopologySelectorHelper::Curvature
                | TopologySelectorHelper::Length
                | TopologySelectorHelper::Perimeter
                | TopologySelectorHelper::Distance
                | TopologySelectorHelper::Intersects
                | TopologySelectorHelper::Split
                // task 4119 δ — composition + Named-leaf ctors
                | TopologySelectorHelper::Union
                | TopologySelectorHelper::Intersect
                | TopologySelectorHelper::Difference
                | TopologySelectorHelper::Face
                | TopologySelectorHelper::Edge
                | TopologySelectorHelper::SolidBody
                // task 4368 — 0-D vertex selector ctors
                | TopologySelectorHelper::Vertices
                | TopologySelectorHelper::Vertex
                // task 3523 — selector_vocabulary_v2 leaf-predicate ctors
                | TopologySelectorHelper::FacesPerpendicularTo
                | TopologySelectorHelper::EdgesPerpendicularTo
                | TopologySelectorHelper::FacesBySurfaceKind
                | TopologySelectorHelper::EdgesByCurveKind
                | TopologySelectorHelper::ExtremalByBbox
                | TopologySelectorHelper::ExtremalByCentroid
                // task 4831 (P3β) — provenance leaf ctors
                | TopologySelectorHelper::CreatedByFeature
                | TopologySelectorHelper::SplitByFeature
                // task 5202 — edge-class sugar
                | TopologySelectorHelper::TopEdges
                | TopologySelectorHelper::BottomEdges
                | TopologySelectorHelper::VerticalEdges
                | TopologySelectorHelper::ConcaveEdges
                | TopologySelectorHelper::ConvexEdges => {
                    unreachable!("ClosestPoint/IsOn outer match guarantees this")
                }
            }
        }
        TopologySelectorHelper::AngleBetweenSurfaces => {
            // Both args: geometry ValueRefs → named_steps map → GeometryHandleId.
            let face_a = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let face_b = resolve_geometry_handle_arg(&args[1], named_steps)?;
            let query = reify_ir::GeometryQuery::SurfaceAngle { face_a, face_b };
            dispatch_surface_angle(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::Contains => {
            // args[0]: solid geometry ValueRef → named_steps map → GeometryHandleId.
            // args[1]: point ValueRef → values map → Value::Point of three Length scalars.
            // Arg order is solid-then-point (mirror of is_on: point-then-geometry).
            let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let point =
                resolve_point3_length_arg(&args[1], values, &function.name, "point", diagnostics)?;
            // Use `reify_ir::DEFAULT_CONTAINS_TOLERANCE_M` (= OCCT's
            // `Precision::Confusion()`, ~1e-7) as the default tolerance for the
            // v0.1 2-arg `contains(solid, point)` form, matching the is_on
            // precedent per §5.2. A future explicit-tolerance
            // `contains(solid, point, tol)` overload will plumb the
            // user-supplied tolerance through here.
            let query = reify_ir::GeometryQuery::Contains {
                handle,
                px: point[0],
                py: point[1],
                pz: point[2],
                tolerance: reify_ir::DEFAULT_CONTAINS_TOLERANCE_M,
            };
            // Reuse the Bool-unwrap helper from `is_on`: dispatches
            // `kernel.query(&query)` and unwraps `Value::Bool`, downgrading
            // non-Bool / Err replies to `Some(Value::Undef)` + Warning per §4.
            dispatch_point_on_shape(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::GeoEquiv => {
            // geo_equiv(left, right, tol) → Bool (task 3613, KGQ-δ, PRD §5.1).
            // True iff BOTH topology equivalence (canonical TopExp::MapShapes
            // per-kind counts match) AND sampled-vertex tolerance (N=8 uniform
            // parameter points per face/edge; |p_a - p_b| < tol) hold.
            //
            // FUTURE: geo_equiv_strict(a, b, tol) — symmetric Hausdorff distance
            // variant deferred to v0.4 (PRD §5.1, Open Question §10).
            //
            // args[0]: left geometry ValueRef → named_steps → GeometryHandleId.
            // args[1]: right geometry ValueRef → named_steps → GeometryHandleId.
            // args[2]: tolerance ValueRef → values → Value::length(m) → SI metres.
            let left = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let right = resolve_geometry_handle_arg(&args[1], named_steps)?;
            let tolerance = resolve_length_scalar_arg(
                &args[2],
                values,
                &function.name,
                "tolerance",
                diagnostics,
            )?;
            let query = reify_ir::GeometryQuery::GeoEquiv {
                left,
                right,
                tolerance,
            };
            // Reuse the Bool-unwrap helper: dispatches kernel.query(&query) and
            // unwraps Value::Bool, downgrading non-Bool / Err replies to
            // Some(Value::Undef) + Warning (function.name = "geo_equiv").
            dispatch_point_on_shape(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::Angle => {
            // `angle(Direction, Direction) -> Angle`, pure math with no kernel
            // call.
            let a = resolve_direction_arg(&args[0], values, &function.name, "a", diagnostics)?;
            let b = resolve_direction_arg(&args[1], values, &function.name, "b", diagnostics)?;
            Some(reify_ir::Value::angle(reify_stdlib::angle_between(a, b)))
        }
        TopologySelectorHelper::Normal => {
            // `normal(surface, point) -> Direction` (task 3615, KGQ-ζ; θ-b).
            // Arg order mirrors `contains`: Surface=args[0], Point3<Length>=args[1].
            // args[0]: surface geometry ValueRef → named_steps → GeometryHandleId.
            // args[1]: point ValueRef → values → Value::Point of three Length scalars → [f64;3] SI metres.
            let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let point =
                resolve_point3_length_arg(&args[1], values, &function.name, "point", diagnostics)?;
            let query = reify_ir::GeometryQuery::FaceNormalAt {
                handle,
                px: point[0],
                py: point[1],
                pz: point[2],
            };
            dispatch_normal_direction(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::Curvature => {
            // `curvature(shape, point) -> Scalar<Curvature>|Matrix<2,2,Curvature>` (task 3621, KGQ-μ).
            // Arg order: Shape=args[0], Point3<Length>=args[1].
            // args[0]: geometry ValueRef → named_steps → GeometryHandleId.
            // args[1]: point ValueRef → values → [f64;3] SI metres (px, py, pz).
            let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let point =
                resolve_point3_length_arg(&args[1], values, &function.name, "point", diagnostics)?;
            dispatch_curvature(kernel, handle, point, &function.name, diagnostics)
        }
        TopologySelectorHelper::Length => {
            // `length(curve) -> Scalar<Length>` (task 3622, KGQ-ν).
            // arg[0]: edge sub-handle ValueRef → values → kernel_handle.
            // Falls through (None) when arg is not a hydrated Value::GeometryHandle
            // (PRD invariant #2).
            let (_, _, kernel_handle) = resolve_parent_geometry_handle_arg(&args[0], values)?;
            dispatch_edge_length(kernel, kernel_handle, &function.name, diagnostics)
        }
        TopologySelectorHelper::Perimeter => {
            // `perimeter(surface) -> Scalar<Length>` (task 3622, KGQ-ν).
            // arg[0]: face sub-handle ValueRef → values → kernel_handle.
            // Falls through (None) when arg is not a hydrated Value::GeometryHandle
            // (PRD invariant #2).
            let (_, _, face_kh) = resolve_parent_geometry_handle_arg(&args[0], values)?;
            dispatch_perimeter(kernel, face_kh, &function.name, diagnostics)
        }
        TopologySelectorHelper::Distance => {
            // `distance(a, b) -> Scalar<Length>` (task 3610, KGQ-α, PRD §9).
            //
            // Resolve each arg as Shape (named_steps) else Point (values).
            // Non-ValueRef args → None on that resolution, fall-through to None.
            //
            // 2×2 dispatch matrix:
            //   (Shape, Point) / (Point, Shape) → ClosestPointOnShape + Euclidean
            //   (Shape, Shape)                  → GeometryQuery::Distance{from,to}
            //   (Point, Point)                  → pure Euclidean, no kernel call
            //
            // Kernel-error-downgrade contract (invariant #3): on Err or malformed
            // ClosestPointOnShape reply, `dispatch_point3_length_reply` returns
            // `Some(Value::Undef)` with exactly one Warning diagnostic (not None),
            // so the cell is visibly degraded rather than silently preserved.

            // Extract the SI-metre f64 from a length-typed Value component.
            // Returns None for non-numeric variants (dead-code guard: in practice
            // dispatch_point3_length_reply always yields Value::Scalar{LENGTH}
            // components; returning None rather than NAN makes misbehaviour
            // visible so the caller can downgrade to Undef + Warning).
            let extract_si = |v: &reify_ir::Value| -> Option<f64> {
                match v {
                    reify_ir::Value::Scalar { si_value, .. } => Some(*si_value),
                    reify_ir::Value::Real(r) => Some(*r),
                    _ => None,
                }
            };

            let arg0_shape = resolve_geometry_handle_arg(&args[0], named_steps);
            // The point resolver is the SECOND probe (shape first, else point):
            // when it is reached the arg is already known not to be a resolvable
            // shape, so a defined-but-wrong value is genuinely neither shape nor
            // point — per PRD §7.3 "never silent" it emits one Warning naming
            // `distance` / the positional arg / Point<Length>. A shape arg never
            // reaches the point probe (arg0_shape is Some → probe skipped), so
            // the common Shape×Shape / Shape×Point forms stay diagnostic-free; an
            // Undef arg still degrades quietly.
            let arg0_point = if arg0_shape.is_none() {
                resolve_point3_length_arg(&args[0], values, &function.name, "a", diagnostics)
            } else {
                None
            };
            let arg1_shape = resolve_geometry_handle_arg(&args[1], named_steps);
            let arg1_point = if arg1_shape.is_none() {
                resolve_point3_length_arg(&args[1], values, &function.name, "b", diagnostics)
            } else {
                None
            };

            // Normalise Shape×Point and Point×Shape to a single (handle, point)
            // pair — both cases are symmetric and share one ClosestPointOnShape
            // block, eliminating the 40-line duplication that was a maintenance
            // hazard (reviewer note: each arm was byte-for-byte identical).
            let shape_point_pair = match (arg0_shape, arg0_point, arg1_shape, arg1_point) {
                (Some(h), None, None, Some(p)) | (None, Some(p), Some(h), None) => Some((h, p)),
                _ => None,
            };

            if let Some((handle, point)) = shape_point_pair {
                // Shape × Point / Point × Shape: issue ClosestPointOnShape on the
                // shape then compute Euclidean distance from the query point.
                //
                // `dispatch_point3_length_reply` handles Err/malformed with
                // Some(Value::Undef) + one Warning (invariant #3). On success it
                // returns Some(Value::Point([length, length, length])).
                let query = reify_ir::GeometryQuery::ClosestPointOnShape {
                    handle,
                    px: point[0],
                    py: point[1],
                    pz: point[2],
                };
                match dispatch_point3_length_reply(kernel, &query, &function.name, diagnostics) {
                    Some(reify_ir::Value::Point(comps)) if comps.len() == 3 => {
                        let cx = extract_si(&comps[0]);
                        let cy = extract_si(&comps[1]);
                        let cz = extract_si(&comps[2]);
                        match (cx, cy, cz) {
                            (Some(cx), Some(cy), Some(cz)) => {
                                Some(reify_ir::Value::length(reify_stdlib::euclidean_distance(
                                    point,
                                    [cx, cy, cz],
                                )))
                            }
                            // Non-numeric component — unexpected but guarded;
                            // downgrade visibly rather than silently emitting NaN
                            // (invariant #3, reviewer note on robustness).
                            _ => {
                                diagnostics.push(Diagnostic::warning(format!(
                                    "{}: ClosestPointOnShape reply contained a \
                                     non-numeric component; treating distance as undefined",
                                    &function.name
                                )));
                                Some(reify_ir::Value::Undef)
                            }
                        }
                    }
                    // Undef reply (error already warned by dispatch helper) →
                    // propagate.
                    Some(reify_ir::Value::Undef) => Some(reify_ir::Value::Undef),
                    // None from dispatch_point3_length_reply (shouldn't happen) → None.
                    _ => None,
                }
            } else {
                match (arg0_shape, arg0_point, arg1_shape, arg1_point) {
                    (Some(from), None, Some(to), None) => {
                        // Shape × Shape: issue GeometryQuery::Distance{from,to} via
                        // kernel_distance. Returns None on Err/non-numeric (already
                        // warned); map None → Some(Value::Undef) per invariant #3.
                        // Exactly one kernel query (invariant #4).
                        match kernel_distance(kernel, from, to, diagnostics, &function.name) {
                            Some(d) => Some(reify_ir::Value::length(d)),
                            None => Some(reify_ir::Value::Undef),
                        }
                    }
                    (None, Some(pa), None, Some(pb)) => {
                        // Point × Point: the kernel-free form reify-stdlib also
                        // evaluates on eval(); no kernel call (invariant #4).
                        Some(reify_ir::Value::length(reify_stdlib::euclidean_distance(pa, pb)))
                    }
                    // Non-ValueRef / unresolvable args — fall through to None
                    // (invariants #1/#2).
                    _ => None,
                }
            }
        }
        TopologySelectorHelper::Intersects => {
            // `intersects(a, b) -> Bool` (task 3612, KGQ-γ, PRD §9).
            //
            // Routes through GeometryQuery::Distance{from,to} via kernel_distance,
            // classifying d <= 0.0 → Bool(true) (shapes touching or overlapping)
            // and d > 0.0 → Bool(false) (shapes apart).
            //
            // This reproduces the shipped shapes_intersect adapter semantics
            // (`OcctKernel::shapes_intersect`: "Ok(true) iff min BREP distance
            // ≤ 0.0") and the kinematic interferes_with precedent
            // (`KinematicHelper::InterferesWith`'s `Some(d) => Bool(d <= 0.0)` arm).
            //
            // NOTE: d=0.0 (touching / face-coincident) → Bool(true) here.  The
            // Manifold-side queries::intersects returns false for the same case
            // (CSG boolean yields empty mesh for zero shared volume) — a known
            // parity divergence to be resolved by KGQ-ο (Phase 5).
            //
            // Both args must be Shape ValueRefs. Non-ValueRef/non-geometry args
            // return None from resolve_geometry_handle_arg → fall through to None
            // (invariants #1/#2). Kernel Err/non-numeric already emitted one
            // Warning and returns None → mapped to Some(Undef) (invariant #3).
            // Exactly one kernel query (invariant #4).
            let from = resolve_geometry_handle_arg(&args[0], named_steps)?;
            let to = resolve_geometry_handle_arg(&args[1], named_steps)?;
            match kernel_distance(kernel, from, to, diagnostics, &function.name) {
                Some(d) => Some(reify_ir::Value::Bool(d <= 0.0)),
                None => Some(reify_ir::Value::Undef),
            }
        }
        TopologySelectorHelper::Split => {
            // `split(solid, plane) -> List<Geometry>` (task 4190, PRD ζ).
            //
            // args[0]: solid ValueRef → values map → full parent GeometryHandle.
            //   Resolved via `resolve_parent_geometry_handle_arg` so we get the
            //   parent's realization_ref + upstream_values_hash for sub-handle
            //   construction (PRD §4).  Falls through to None when the arg cell
            //   is not yet a hydrated Value::GeometryHandle (PRD invariant #2:
            //   never partially construct a sub-handle).
            // args[1]: plane ValueRef → values map → Value::Plane.
            //   Decoded via `decode_plane` → (plane_origin, plane_normal [f64;3]).
            //   Falls through to None when args[1] is not a Value::Plane (wrong
            //   variant, unresolved, Undef, etc.) — same fall-through contract.
            // Dispatch: `kernel_calls::execute_split(kernel, &GeometryOp::Split{..})`.
            //   On Ok(ids): build Value::List via make_sub_handle(SubKind::Solid).
            //   On Err: emit Warning diagnostic, return Some(Value::Undef).
            let (parent_rr, parent_hash, parent_kernel_handle) =
                resolve_parent_geometry_handle_arg(&args[0], values)?;

            // Resolve and decode the plane arg.
            let plane_cell_id = match &args[1].kind {
                reify_ir::CompiledExprKind::ValueRef(id) => id,
                _ => return None,
            };
            let plane_val = values.get(plane_cell_id)?;
            // The `Err(_) => return None` fall-through is UNCHANGED: a
            // non-decodable plane leaves the selector cell Undef. What changed is
            // that a BARE origin is no longer one of the silent cases — the gate
            // has already pushed its `Severity::Error` +
            // `DimensionedArgRejected` diagnostic by the time we get here, so
            // `reify eval` exits 1 through INV-SF-2's pure severity fold rather
            // than producing an unexplained empty split.
            let (plane_origin, plane_normal) = match decode_plane(plane_val, "split", diagnostics) {
                Ok(pair) => pair,
                Err(_) => return None,
            };

            let op = reify_ir::GeometryOp::Split {
                target: parent_kernel_handle,
                plane_origin,
                plane_normal,
            };
            match kernel_calls::execute_split(kernel, &op) {
                Ok(piece_ids) => {
                    let elements = piece_ids
                        .into_iter()
                        .enumerate()
                        .map(|(i, piece_kernel_id)| {
                            crate::topology_selectors::make_sub_handle(
                                &parent_rr,
                                &parent_hash,
                                crate::topology_selectors::SubKind::Solid,
                                i as u32,
                                piece_kernel_id,
                            )
                        })
                        .collect();
                    Some(reify_ir::Value::List(elements))
                }
                Err(err) => {
                    diagnostics.push(Diagnostic::warning(format!(
                        "{}({:?}): kernel error: {}",
                        function.name, parent_kernel_handle, err
                    )));
                    Some(reify_ir::Value::Undef)
                }
            }
        }
        // Task 4118 (γ): `edges(solid)` / `faces(solid)` and the other 7
        // kernel-free leaf ctors delegate to the shared helper, which uses
        // `resolve_symbolic_selector_target` (accepts both symbolic and realized
        // handles).  In the build path all targets are realized (Some), so the
        // behaviour is identical to the previous per-arm `resolve_selector_target`
        // calls.  See `try_build_kernel_free_leaf_selector` for the full list.
        TopologySelectorHelper::Edges
        | TopologySelectorHelper::Faces
        | TopologySelectorHelper::MidSurface
        | TopologySelectorHelper::EdgesByLength
        | TopologySelectorHelper::FacesByArea
        | TopologySelectorHelper::FacesByNormal
        | TopologySelectorHelper::EdgesParallelTo
        | TopologySelectorHelper::EdgesAtHeight
        | TopologySelectorHelper::Vertices
        // task 3523: the 6 v2 leaf ctors are likewise kernel-free at construction.
        | TopologySelectorHelper::FacesPerpendicularTo
        | TopologySelectorHelper::EdgesPerpendicularTo
        | TopologySelectorHelper::FacesBySurfaceKind
        | TopologySelectorHelper::EdgesByCurveKind
        | TopologySelectorHelper::ExtremalByBbox
        | TopologySelectorHelper::ExtremalByCentroid
        // task 4831 (P3β): the two feature-provenance leaf ctors are likewise
        // kernel-free at construction — same shared-helper delegation.
        | TopologySelectorHelper::CreatedByFeature
        | TopologySelectorHelper::SplitByFeature
        // task 5202: the edge-class sugar ctors, likewise kernel-free.
        | TopologySelectorHelper::TopEdges
        | TopologySelectorHelper::BottomEdges
        | TopologySelectorHelper::VerticalEdges
        | TopologySelectorHelper::ConcaveEdges
        | TopologySelectorHelper::ConvexEdges => {
            try_build_kernel_free_leaf_selector(helper, args, values, &function.name, diagnostics)
        }
        TopologySelectorHelper::CenterOfMass => {
            // args[0]: geometry ValueRef → named_steps map → GeometryHandleId.
            let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
            // args[1]: density ValueRef → values map → Value::Scalar{MASS_DENSITY}.
            // Uses resolve_density_arg (same as MomentOfInertia) — Contract A
            // (task 4486 γ): only a dimensioned Density is accepted; bare Real
            // and dimensionless Scalar now emit a Severity::Warning.
            let density = resolve_density_arg(&args[1], values, &function.name, diagnostics)?;
            let query = reify_ir::GeometryQuery::CenterOfMass { handle, density };
            dispatch_point3_length_reply(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::MomentOfInertia => {
            // args[0]: geometry ValueRef → named_steps map → GeometryHandleId.
            let handle = resolve_geometry_handle_arg(&args[0], named_steps)?;
            // args[1]: density ValueRef → values map → Value::Scalar{MASS_DENSITY}.
            // Uses resolve_density_arg — Contract A (task 4486 γ): only a
            // dimensioned Density is accepted; bare Real and dimensionless
            // Scalar now emit a Severity::Warning.
            let density = resolve_density_arg(&args[1], values, &function.name, diagnostics)?;
            let query = reify_ir::GeometryQuery::InertiaTensor { handle, density };
            dispatch_inertia_tensor(kernel, &query, &function.name, diagnostics)
        }
        TopologySelectorHelper::AdjacentFaces => {
            // args[0]: parent solid ValueRef → values map → full Value::GeometryHandle.
            // Must resolve from `values` (not `named_steps`) so we get the parent's
            // realization_ref + upstream_values_hash for sub-handle construction (PRD §4).
            // Falls through to None when the arg cell is not a hydrated Value::GeometryHandle
            // (PRD invariant #2: never partially construct a sub-handle).
            let (parent_rr, parent_hash, parent_kh) =
                resolve_parent_geometry_handle_arg(&args[0], values)?;
            // args[1]: face sub-handle ValueRef → values map → kernel_handle only.
            // Real face sub-handles (e.g. from faces(b) / single(faces_by_normal(...)))
            // live in `values` as Value::GeometryHandle, not in named_steps (design §4).
            let (_, _, face_kh) = resolve_parent_geometry_handle_arg(&args[1], values)?;
            // `adjacent_to_face` recovers the 0-based face index via
            // `extract_faces(parent)`, dispatches `GeometryQuery::AdjacentFaces`,
            // and maps the reply indices back to face handles.
            // Result saved before dispatch to avoid a double-mutable-borrow on kernel.
            // Output: List<Value::GeometryHandle> sub-handles per PRD §4 (KGQ-κ).
            let filter_result =
                crate::selector_vocabulary_v2::adjacent_to_face(kernel, parent_kh, face_kh);
            dispatch_filtered_subhandles(
                kernel,
                parent_kh,
                crate::topology_selectors::SubKind::Face,
                &parent_rr,
                &parent_hash,
                filter_result,
                &function.name,
                diagnostics,
            )
        }
        TopologySelectorHelper::SharedEdges => {
            // args[0]: face_a ValueRef → values map → kernel_handle only.
            // Face sub-handles live in `values` as Value::GeometryHandle.
            // Falls through to None when not hydrated (PRD invariant #2).
            let (_, _, face_a) = resolve_parent_geometry_handle_arg(&args[0], values)?;
            // args[1]: face_b ValueRef → values map → kernel_handle only.
            let (_, _, face_b) = resolve_parent_geometry_handle_arg(&args[1], values)?;
            dispatch_shared_edges(kernel, face_a, face_b, &function.name, diagnostics, values)
        }
        // ── task #4759: relational-walk v2 selectors ─────────────────────────
        TopologySelectorHelper::SiblingsOfFace => {
            // args[0]: parent solid ValueRef → values map → full Value::GeometryHandle.
            // Must resolve from `values` (not `named_steps`) to obtain the parent's
            // realization_ref + upstream_values_hash for sub-handle construction.
            // Falls through to None when the arg cell is not a hydrated Value::GeometryHandle
            // (PRD invariant #2: never partially construct a sub-handle).
            let (parent_rr, parent_hash, parent_kh) =
                resolve_parent_geometry_handle_arg(&args[0], values)?;
            // args[1]: face sub-handle ValueRef → values map → kernel_handle only.
            let (_, _, face_kh) = resolve_parent_geometry_handle_arg(&args[1], values)?;
            // `siblings_of_face` = extract_faces(parent) minus face; pure composition,
            // zero kernel queries beyond extract_faces.
            let filter_result =
                crate::selector_vocabulary_v2::siblings_of_face(kernel, parent_kh, face_kh);
            dispatch_filtered_subhandles(
                kernel,
                parent_kh,
                crate::topology_selectors::SubKind::Face,
                &parent_rr,
                &parent_hash,
                filter_result,
                &function.name,
                diagnostics,
            )
        }
        TopologySelectorHelper::AncestorFacesOfEdge => {
            // args[0]: parent solid ValueRef → values map → full Value::GeometryHandle.
            let (parent_rr, parent_hash, parent_kh) =
                resolve_parent_geometry_handle_arg(&args[0], values)?;
            // args[1]: edge sub-handle ValueRef → values map → kernel_handle only.
            let (_, _, edge_kh) = resolve_parent_geometry_handle_arg(&args[1], values)?;
            // `ancestor_faces_of_edge` → GeometryQuery::AncestorFacesOfEdge;
            // for a closed manifold solid, every edge bounds exactly 2 faces.
            let filter_result =
                crate::selector_vocabulary_v2::ancestor_faces_of_edge(kernel, parent_kh, edge_kh);
            dispatch_filtered_subhandles(
                kernel,
                parent_kh,
                crate::topology_selectors::SubKind::Face,
                &parent_rr,
                &parent_hash,
                filter_result,
                &function.name,
                diagnostics,
            )
        }
        // ── task 4119 δ: selector-composition algebra ────────────────────────
        // union(a, b, …) / intersect(a, b, …) / difference(a, b) build a
        // kernel-FREE composite `Value::Selector(kind)` whose tree is
        // Union/Intersect/Difference of the child SelectorValues.  Child
        // selectors are reconstructed via `reconstruct_selector_value` (either
        // an inline nested selector FunctionCall or a ValueRef to an already-
        // patched selector cell).  The K1 kind-closure check is delegated to
        // the `SelectorValue::{union,intersect,difference}` constructors; on
        // `SelectorError::KindMismatch` (defensive backstop — compile-time
        // E_SELECTOR_KIND_MISMATCH should have fired first) a Warning is emitted
        // and `Some(Value::Undef)` is returned, mirroring `build_leaf_selector`.
        // Zero kernel queries at construction time (K2/BT7).
        TopologySelectorHelper::Union => eval_variadic_composition(
            "union",
            args,
            named_steps,
            values,
            kernel,
            diagnostics,
            reify_ir::value::SelectorValue::union,
        ),
        TopologySelectorHelper::Intersect => eval_variadic_composition(
            "intersect",
            args,
            named_steps,
            values,
            kernel,
            diagnostics,
            reify_ir::value::SelectorValue::intersect,
        ),
        TopologySelectorHelper::Difference => {
            // args[0] and args[1] guaranteed by the == 2 arity gate.
            let a = reconstruct_selector_value(&args[0], named_steps, values, kernel, diagnostics)?;
            let b = reconstruct_selector_value(&args[1], named_steps, values, kernel, diagnostics)?;
            match reify_ir::value::SelectorValue::difference(a, b) {
                Ok(sv) => Some(reify_ir::Value::Selector(sv)),
                Err(err) => {
                    diagnostics.push(Diagnostic::warning(format!(
                        "difference: selector kind-closure violation ({err:?}); cell left at Undef"
                    )));
                    Some(reify_ir::Value::Undef)
                }
            }
        }
        // ── task 4119 δ: Named-leaf constructors ─────────────────────────────
        // face(geometry, name) / edge(geometry, name) / solid_body(geometry, name)
        // resolve the parent GeometryHandleRef from args[0] (via
        // resolve_named_leaf_target, which accepts EITHER a realized
        // Value::GeometryHandle OR a hydrated Value::Selector — task #4583) and
        // the name string from args[1] (via resolve_string_literal_arg).  Both must
        // succeed; either falling through yields None (cell left at Undef — PRD
        // invariant #2). Zero kernel queries at construction time (K2/BT7). A
        // Face Named leaf resolves a role keyword (`role_keyword`'s table)
        // through construction history; any other Named leaf, including a role
        // keyword on an Edge or Body leaf, resolves to [] plus
        // W_TOPOLOGY_TAG_STALE (`selector_resolve`'s Named arm).
        TopologySelectorHelper::Face => eval_named_leaf_selector_ctor(
            reify_core::ty::SelectorKind::Face,
            args,
            named_steps,
            values,
            kernel,
            &function.name,
            diagnostics,
        ),
        TopologySelectorHelper::Edge => eval_named_leaf_selector_ctor(
            reify_core::ty::SelectorKind::Edge,
            args,
            named_steps,
            values,
            kernel,
            &function.name,
            diagnostics,
        ),
        TopologySelectorHelper::SolidBody => eval_named_leaf_selector_ctor(
            reify_core::ty::SelectorKind::Body,
            args,
            named_steps,
            values,
            kernel,
            &function.name,
            diagnostics,
        ),
        // task 4368: 0-D vertex selector ctors — `Vertices` (arity-1 All-leaf)
        // is handled by the or-pattern above; `Vertex` (arity-2 Named-leaf) stays here.
        TopologySelectorHelper::Vertex => eval_named_leaf_selector_ctor(
            reify_core::ty::SelectorKind::Vertex,
            args,
            named_steps,
            values,
            kernel,
            &function.name,
            diagnostics,
        ),
    }
}
