//! Selector resolution (selector-resolution-factoring α, task 8747): lowers a
//! constructed `SelectorValue` to the geometry sub-shape handles it selects.
//!
//! Composition and leaf resolution are orthogonal, so each has one home:
//! [`compose`] is the ONE `Union`/`Intersect`/`Difference` rule, and each
//! resolution mode supplies only a leaf closure. The kernel-free
//! carried-topology mode is [`resolve_against_face_normals`].
//!
//! This module imports downward from `topology_selectors` (the leaf
//! predicates and [`NormalCone`]) and from `topology_attribute_resolver` (the
//! role keywords and the attribute resolver a Named leaf uses); neither
//! imports it.

use std::collections::HashSet;

use reify_core::ty::SelectorKind;
use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::kernel_calls;
use reify_ir::value::{GeometryHandleRef, LeafQuery, SelectorNode, SelectorValue};
use reify_ir::{
    GeometryHandleId, GeometryKernel, KernelId, QueryError, Role, TopologyAttribute,
    TopologyAttributeTable,
};

use crate::topology_attribute_resolver::{
    AttributeQuery, AttributeResolution, resolve_unique_by_attribute, role_keyword,
    role_keyword_list,
};
use crate::topology_selectors::{
    NormalCone, edges_at_height, edges_by_length, edges_parallel_to, faces_by_area, faces_by_normal,
};

/// The kernel scope whose construction history a role keyword reads: BRep
/// history is recorded under the BRep kernel's scope, and
/// [`region_query_capability`] gates every other repr away from a role
/// keyword.
const ROLE_HISTORY_KERNEL: KernelId = KernelId::Occt;

/// The ONE set-composition rule over a [`SelectorNode`] tree, generic over
/// how a leaf resolves.
///
/// * `Leaf { target, query }` → `leaf(selector.kind, target, query)`.
/// * `Union` → set-union of the child results, first-seen order.
/// * `Intersect` → resolves EVERY child first, then keeps the ids present in
///   all of them, in the first child's order. An empty children list (which
///   `SelectorValue::intersect` rejects) is the empty selection, not a panic.
/// * `Difference(a, b)` → resolves `a`, then `b`, then keeps `a`'s ids absent
///   from `b`, in `a`'s order.
///
/// Every combinator dedups by [`GeometryHandleId`], so a sub-shape reached
/// under several children is emitted at most once (K3). The evaluation order
/// is fixed (children left to right, `Intersect` resolving all children before
/// filtering), so the leaf closure's side effects (pushed diagnostics) and the
/// first error returned do not depend on the composition.
///
/// # Errors
///
/// The first [`QueryError`] any leaf returns, in evaluation order.
pub(crate) fn compose<F>(
    selector: &SelectorValue,
    leaf: &mut F,
) -> Result<Vec<GeometryHandleId>, QueryError>
where
    F: FnMut(
        SelectorKind,
        &GeometryHandleRef,
        &LeafQuery,
    ) -> Result<Vec<GeometryHandleId>, QueryError>,
{
    match &selector.node {
        SelectorNode::Leaf { target, query } => leaf(selector.kind, target, query),
        SelectorNode::Union(children) => {
            let mut out: Vec<GeometryHandleId> = Vec::new();
            let mut seen: HashSet<GeometryHandleId> = HashSet::new();
            for child in children {
                for id in compose(child, leaf)? {
                    if seen.insert(id) {
                        out.push(id);
                    }
                }
            }
            Ok(out)
        }
        SelectorNode::Intersect(children) => {
            let mut resolved: Vec<Vec<GeometryHandleId>> = Vec::with_capacity(children.len());
            for child in children {
                resolved.push(compose(child, leaf)?);
            }
            let Some((first, rest)) = resolved.split_first() else {
                return Ok(Vec::new());
            };
            let rest_sets: Vec<HashSet<GeometryHandleId>> =
                rest.iter().map(|v| v.iter().copied().collect()).collect();
            let mut out: Vec<GeometryHandleId> = Vec::new();
            let mut seen: HashSet<GeometryHandleId> = HashSet::new();
            for &id in first {
                if seen.insert(id) && rest_sets.iter().all(|s| s.contains(&id)) {
                    out.push(id);
                }
            }
            Ok(out)
        }
        SelectorNode::Difference(a, b) => {
            let a_ids = compose(a, leaf)?;
            let b_set: HashSet<GeometryHandleId> = compose(b, leaf)?.into_iter().collect();
            let mut out: Vec<GeometryHandleId> = Vec::new();
            let mut seen: HashSet<GeometryHandleId> = HashSet::new();
            for id in a_ids {
                if !b_set.contains(&id) && seen.insert(id) {
                    out.push(id);
                }
            }
            Ok(out)
        }
    }
}

// ── Selector resolution executor (task 4118, γ) ────────────────────────────

/// Resolve a constructed [`SelectorValue`] to the concrete list of geometry
/// sub-shape handles it selects, in canonical first-seen
/// (`TopExp::MapShapes`) order with K3 dedup.
///
/// This is the **single** executor that lowers the kernel-free 4117 selector
/// substrate to handles; it is shared by the `ResolveSelector` coercion node
/// (the .ri-language `Selector → List<Geometry>` bridge) and by downstream
/// kernel consumers (e.g. the FEA path / task 4092).
///
/// Each `Leaf { target, query }` delegates its [`LeafQuery`] to the existing
/// predicate fn (verbatim reuse), passing `target.kernel_handle`:
/// `ByNormal`→[`faces_by_normal`], `ByArea`→[`faces_by_area`],
/// `ByLength`→[`edges_by_length`], `ByHeight`→[`edges_at_height`],
/// `ByParallel`→[`edges_parallel_to`]; `All` → `extract_faces` /
/// `extract_edges` per the selector's [`SelectorKind`]; `Named` → a role
/// keyword resolved through the attribute resolver (any other label selects
/// nothing).
///
/// Set composition is [`compose`].
///
/// # Errors
///
/// Propagates any [`QueryError`] from the underlying predicate fns or kernel
/// extraction (e.g. `InvalidHandle`, `QueryFailed`). Soft conditions (e.g. the
/// `W_TOPOLOGY_TAG_STALE` of a `Named` leaf that selects nothing) are pushed
/// onto `diagnostics` rather than returned as errors.
pub fn resolve<K: GeometryKernel + ?Sized>(
    selector: &SelectorValue,
    kernel: &mut K,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    // Back-compat wrapper (task 4536): the table-free entry point for callers
    // holding no realized table (tests, and external callers such as
    // `crates/reify-eval/tests/harness_topology_selector/selector_boundary_gate.rs`).
    // It has no in-crate realized caller: every realized consumer
    // (`resolve_selector_value_to_list`, `eval_selector_feature_datum`) calls
    // `resolve_with_attributes` with the body's table. Delegates with an empty
    // default attribute table, so a `ByRole` or provenance leaf resolves to
    // empty here, and a role-keyword `Named` leaf resolves to empty plus one
    // TopologyTagStale.
    resolve_with_attributes(
        selector,
        kernel,
        &TopologyAttributeTable::default(),
        diagnostics,
    )
}

/// Table-threaded twin of [`resolve`] (task 4536): carries a
/// [`TopologyAttributeTable`] through the composite recursion so a
/// [`LeafQuery::ByRole`] leaf can filter the realized body's recorded topology
/// attributes (e.g. the shell-extract `Role::MidSurfaceFace` synthetic faces,
/// which are NOT enumerable via `extract_faces`).
///
/// All non-`ByRole` behavior is identical to [`resolve`]; the table is simply
/// captured by the leaf closure handed to [`compose`] (the one
/// `Union`/`Intersect`/`Difference` rule), so a `ByRole` leaf nested inside a
/// 4119 set-composition still sees the table.
///
/// # Errors
///
/// Same as [`resolve`] — propagates any [`QueryError`] from the predicate fns
/// or kernel extraction. The `ByRole` arm itself is pure/total/kernel-free and
/// never errors (an empty match is a valid empty `Ok`).
pub fn resolve_with_attributes<K: GeometryKernel + ?Sized>(
    selector: &SelectorValue,
    kernel: &mut K,
    table: &TopologyAttributeTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    compose(selector, &mut |kind, target, query| {
        resolve_leaf(kind, target, query, kernel, table, diagnostics)
    })
}

/// Resolve a single [`SelectorNode::Leaf`] by delegating to the matching
/// predicate fn (verbatim reuse) or the kind's bulk extractor.
///
/// `target.kernel_handle` is the realized parent solid's ephemeral kernel
/// handle — the same `GeometryHandleId` the predicate fns expect as their
/// `handle` argument.
fn resolve_leaf<K: GeometryKernel + ?Sized>(
    kind: SelectorKind,
    target: &GeometryHandleRef,
    query: &LeafQuery,
    kernel: &mut K,
    table: &TopologyAttributeTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    let Some(handle) = target.kernel_handle else {
        return Err(reify_ir::QueryError::QueryFailed(
            "resolve_leaf: symbolic (unrealized) handle cannot be queried \
             — kernel handle is absent"
                .into(),
        ));
    };
    match query {
        LeafQuery::ByNormal { dir, tol_rad } => faces_by_normal(kernel, handle, *dir, *tol_rad),
        LeafQuery::ByArea { min_m2, max_m2 } => faces_by_area(kernel, handle, *min_m2, *max_m2),
        LeafQuery::ByLength { min_m, max_m } => edges_by_length(kernel, handle, *min_m, *max_m),
        LeafQuery::ByHeight { z_m, tol_m } => edges_at_height(kernel, handle, *z_m, *tol_m),
        LeafQuery::ByParallel { axis, tol_rad } => {
            edges_parallel_to(kernel, handle, *axis, *tol_rad)
        }
        LeafQuery::BoundaryOfFacesByNormal { dir, tol_rad } => {
            crate::selector_vocabulary_v2::edges_bounding_faces_by_normal(
                kernel, handle, *dir, *tol_rad,
            )
        }
        LeafQuery::ByConvexity { convexity, tol_rad } => {
            crate::selector_vocabulary_v2::edges_by_convexity(kernel, handle, *convexity, *tol_rad)
        }
        LeafQuery::All => extract_sub_shapes(kind, handle, kernel),
        LeafQuery::Named(label) => {
            resolve_named_leaf(kind, handle, label, kernel, table, diagnostics)
        }
        LeafQuery::ByRole(role) => {
            // Task 4536: pure, total, kernel-free filter over the recorded
            // topology attributes. The synthetic mid-surface sub-shapes
            // (`Role::MidSurfaceFace`) are NOT enumerable via
            // `extract_faces`/`extract_edges`, so resolution reads the
            // `TopologyAttributeTable` directly (no kernel query). Results are
            // ordered canonically by `(local_index, id)` so the output is
            // independent of the HashMap-backed table's unspecified
            // iteration/insertion order (exactly the collect-and-sort
            // discipline `iter()`'s doc-comment prescribes). An empty match is
            // a valid empty `Ok`; the empty→`Value::Undef` + diagnostic
            // decision lives one layer up in `resolve_selector_to_list`,
            // keeping this arm uniform with the other pure leaf arms.
            //
            // SCOPE / single-shell-per-design limitation (design decision #4):
            // this matches by ROLE only. `target` (the parent body handle) is
            // intentionally UNUSED here, and the threaded `table` is
            // BUILD-GLOBAL — the Engine resets `topology_attribute_table` once
            // per build, NOT once per body. So in a design with two
            // shell-extracted bodies that both record `MidSurfaceFace`,
            // `mid_surface(body_a)` returns the UNION of both bodies'
            // mid-surface faces, and `mid_surface(non_shell_body)` does NOT
            // resolve to empty if some OTHER body contributed entries.
            // Correlating `attr.feature_id` to the target body needs the
            // persistent-naming-v2 body→feature map (2570/2302), explicitly NOT
            // pulled forward by this task (a `LeafQuery::Named` role keyword
            // instead resolves per candidate through the attribute resolver,
            // scoped to the target body's sub-shapes). The empty→Undef contract
            // one layer up therefore holds per-DESIGN ("no body carries this
            // role"), NOT per-BODY.
            //
            // Non-threaded reader (interim single-kernel Occt, #4351): this
            // ByRole leaf is not part of the resolver/ad-hoc-selector scope
            // threading this task adds (step-6) — every handle recorded
            // today is Occt-scoped, so collapsing `table.iter()`'s
            // `KernelHandle` key back to its bare `GeometryHandleId` here is
            // behavior-preserving. Mixed-kernel selector scoping is
            // downstream work (e.g. #5071).
            Ok(attribute_table_matches(table, |attr| attr.role == *role))
        }
        // Task 4831 (P3β): feature-provenance leaves. Same kernel-free
        // table-walk model as ByRole immediately above (SCOPE note applies
        // verbatim: `table` is build-global, `target` is intentionally
        // unused, and a `FeatureId` is globally unique so this is precise
        // without a body correlation). Gated to face-kind roles (D2:
        // Face-only) AND filtered by FeatureId equality / mod_history
        // membership rather than by Role. Reuses the MATCHING PREDICATE from
        // the pure candidate-list helpers
        // (`selector_vocabulary_v2::created_by_feature`/`split_by_feature`)
        // but not those functions themselves — they walk a caller-supplied
        // candidate list in candidate order and lack both the
        // `(local_index, id)` canonical sort and the Face-kind gate D2
        // requires, so inlining the table-walk here (rather than calling
        // them) is the faithful ByRole mirror.
        LeafQuery::CreatedByFeature(fid) => {
            // Non-threaded reader (interim single-kernel Occt, #4351) — see
            // rationale on `LeafQuery::ByRole` above.
            Ok(attribute_table_matches(table, |attr| {
                attr.feature_id == *fid && role_is_face(attr.role)
            }))
        }
        LeafQuery::SplitByFeature(fid) => {
            // Non-threaded reader (interim single-kernel Occt, #4351) — see
            // rationale on `LeafQuery::ByRole` above.
            Ok(attribute_table_matches(table, |attr| {
                role_is_face(attr.role)
                    && attr
                        .mod_history
                        .iter()
                        .any(|entry| entry.splitting_feature_id == *fid)
            }))
        }
        // ── Task 3523: selector_vocabulary_v2 leaf predicates ────────────────
        // ByPerpendicular is kind-agnostic (mirrors `All`): dispatch on the
        // selector's kind to the matching v2 helper (verbatim reuse).
        LeafQuery::ByPerpendicular { axis, tol_rad } => match kind {
            SelectorKind::Face => {
                crate::selector_vocabulary_v2::faces_perpendicular_to(kernel, handle, *axis, *tol_rad)
            }
            SelectorKind::Edge => {
                crate::selector_vocabulary_v2::edges_perpendicular_to(kernel, handle, *axis, *tol_rad)
            }
            SelectorKind::Body | SelectorKind::Vertex => Err(QueryError::QueryFailed(
                "ByPerpendicular is only defined for Face/Edge selectors".into(),
            )),
        },
        LeafQuery::BySurfaceKind(surface_kind) => {
            crate::selector_vocabulary_v2::faces_by_surface_kind(kernel, handle, *surface_kind)
        }
        LeafQuery::ByCurveKind(curve_kind) => {
            crate::selector_vocabulary_v2::edges_by_curve_kind(kernel, handle, *curve_kind)
        }
        // Extremal leaves are kind-agnostic: extract the parent's sub-shapes of
        // the selector's kind, then delegate to the candidate-slice v2 helper.
        // axis_index (0/1/2) → Axis and max:bool → ExtremalSense are the reify-ir
        // ↔ reify-eval encoding bridges (reify-ir cannot name Axis/ExtremalSense).
        LeafQuery::ByExtremalBbox { axis_index, max, tol_m } => {
            let axis = extremal_axis_from_index(*axis_index)?;
            let sense = extremal_sense_from_max(*max);
            let candidates = extract_by_kind(kind, handle, kernel)?;
            crate::selector_vocabulary_v2::extremal_by_bbox(kernel, &candidates, axis, sense, *tol_m)
        }
        LeafQuery::ByExtremalCentroid { axis_index, max, tol_m } => {
            let axis = extremal_axis_from_index(*axis_index)?;
            let sense = extremal_sense_from_max(*max);
            let candidates = extract_by_kind(kind, handle, kernel)?;
            crate::selector_vocabulary_v2::extremal_by_centroid(
                kernel,
                &candidates,
                axis,
                sense,
                *tol_m,
            )
        }
    }
}

/// Enumerate every sub-shape of `kind` under `handle`: the `All` leaf.
///
/// # Errors
///
/// `QueryFailed` for `Body`, which has no sub-shape extraction primitive;
/// otherwise whatever the kind's extractor returns.
fn extract_sub_shapes<K: GeometryKernel + ?Sized>(
    kind: SelectorKind,
    handle: GeometryHandleId,
    kernel: &mut K,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    match kind {
        SelectorKind::Face => kernel_calls::extract_faces(kernel, handle),
        SelectorKind::Edge => kernel_calls::extract_edges(kernel, handle),
        SelectorKind::Body => Err(QueryError::QueryFailed(
            "resolve: Body-kind sub-shape enumeration is unsupported (no body \
             sub-shape extraction primitive)"
                .into(),
        )),
        // Vertex: reuse extract_vertices (task 4368, reverses D2 deferral).
        // Mirrors Face=>extract_faces / Edge=>extract_edges; a kernel that
        // serves no TopologyExtraction gets kernel_calls' absent-capability
        // Err, and the OCCT impl enumerates vertices via
        // TopExp::MapShapes(Subshape::Vertex).
        SelectorKind::Vertex => kernel_calls::extract_vertices(kernel, handle),
    }
}

/// The `(Role, local_index)` a `Named(label)` leaf of `kind` resolves by:
/// `Some` only for a role keyword on a Face selector.
///
/// Role keywords name faces only. Every seeder records an edge as
/// `Role::NewEdge` and a vertex as a corner role, never a Cap or Side role,
/// and a body has no sub-shape role, so a role keyword on an Edge, Vertex or
/// Body leaf could never match. This one predicate decides both whether the
/// leaf reads construction history ([`resolve_named_leaf`]) and whether the
/// repr gate treats it as BRep-only ([`region_query_capability`]), so the
/// two cannot disagree.
fn face_role_keyword(kind: SelectorKind, label: &str) -> Option<(Role, u32)> {
    match kind {
        SelectorKind::Face => role_keyword(label),
        SelectorKind::Edge | SelectorKind::Vertex | SelectorKind::Body => None,
    }
}

/// Resolve a `Named(label)` leaf by construction role.
///
/// A role keyword (a row of `role_keyword`'s table) on a Face leaf
/// enumerates the faces under `handle` and resolves the one recorded under
/// that role through [`resolve_unique_by_attribute`] — the same resolver
/// `@face("top")` uses, so both select the same face. Outcomes:
///
/// - `Resolved(id)` → `[id]`.
/// - `FallbackToComputed` (no candidate carries construction history) → `[]`
///   plus one `TopologyTagStale` warning.
/// - `Unresolved` / `AmbiguousAfterSplit` → `[]`; the resolver already pushed
///   its one warning.
///
/// Every other leaf resolves kernel-free to `[]` plus one `TopologyTagStale`
/// warning, whose text names the cause:
///
/// - a role keyword on an Edge, Vertex or Body leaf: role keywords name
///   faces only (see [`face_role_keyword`]);
/// - any other label: it is not a role keyword, and string names select no
///   region.
fn resolve_named_leaf<K: GeometryKernel + ?Sized>(
    kind: SelectorKind,
    handle: GeometryHandleId,
    label: &str,
    kernel: &mut K,
    table: &TopologyAttributeTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    let Some(role_and_index) = face_role_keyword(kind, label) else {
        let message = if role_keyword(label).is_some() {
            format!(
                "named selector {label:?}: role keywords name faces only, and no edge, \
                 vertex or body records a construction role; selector resolved to empty"
            )
        } else {
            format!(
                "named selector {label:?} is not a role keyword ({keywords}); string names \
                 do not select regions — bind a selector with `let` instead; selector \
                 resolved to empty",
                keywords = role_keyword_list(),
            )
        };
        diagnostics.push(Diagnostic::warning(message).with_code(DiagnosticCode::TopologyTagStale));
        return Ok(Vec::new());
    };
    let candidates = kernel_calls::extract_faces(kernel, handle)?;
    let query = AttributeQuery {
        role_and_index: Some(role_and_index),
        feature_id: None,
    };
    match resolve_unique_by_attribute(
        table,
        &candidates,
        &query,
        None,
        ROLE_HISTORY_KERNEL,
        diagnostics,
    ) {
        AttributeResolution::Resolved(id) => Ok(vec![id]),
        AttributeResolution::FallbackToComputed => {
            diagnostics.push(
                Diagnostic::warning(format!(
                    "named selector {label:?}: the body records no construction history \
                     for this role keyword; selector resolved to empty"
                ))
                .with_code(DiagnosticCode::TopologyTagStale),
            );
            Ok(Vec::new())
        }
        AttributeResolution::Unresolved | AttributeResolution::AmbiguousAfterSplit { .. } => {
            Ok(Vec::new())
        }
    }
}

/// The ONE walk over a [`TopologyAttributeTable`] for the kernel-free
/// attribute leaves (`ByRole`, `CreatedByFeature`, `SplitByFeature`): the ids
/// of every entry whose attribute satisfies `pred`, ordered canonically by
/// `(local_index, id)` so the output is independent of the HashMap-backed
/// table's unspecified iteration/insertion order (the collect-and-sort
/// discipline `TopologyAttributeTable::iter()`'s doc-comment prescribes).
///
/// Non-threaded reader (interim single-kernel Occt, #4351): every handle
/// recorded today is Occt-scoped, so collapsing `iter()`'s `KernelHandle` key
/// back to its bare `GeometryHandleId` is behavior-preserving.
fn attribute_table_matches(
    table: &TopologyAttributeTable,
    pred: impl Fn(&TopologyAttribute) -> bool,
) -> Vec<GeometryHandleId> {
    let mut matches: Vec<(u32, GeometryHandleId)> = table
        .iter()
        .filter(|(_, attr)| pred(attr))
        .map(|(kernel_handle, attr)| (attr.local_index, kernel_handle.id))
        .collect();
    matches.sort_unstable();
    matches.into_iter().map(|(_, id)| id).collect()
}

/// Classify a [`Role`] as face-kind (`true`) or edge/vertex-kind (`false`)
/// for the [`LeafQuery::CreatedByFeature`]/[`LeafQuery::SplitByFeature`] Face
/// gate (task 4831, P3β / PRD §3 D2).
///
/// Deliberately WILDCARD-FREE: every `Role` variant is listed explicitly, so
/// adding a future `Role` variant is a compile error here until it is
/// classified — the same discipline `Role::content_hash_bytes` uses for the
/// same enum. Lives in reify-eval (not as a `Role` method in reify-ir) per
/// the architect's design decision: role→face classification is a
/// resolve-time selector concern, not an intrinsic `Role` property.
///
/// `pub` (not `pub(crate)`): the `topology_attribute_local_features_e2e`
/// integration test reuses this exact classifier for its provenance
/// assertions rather than hand-maintaining a duplicate match, so a future
/// `Role` variant only needs to be classified in this one place.
pub fn role_is_face(role: Role) -> bool {
    match role {
        Role::Cap(_)
        | Role::Side
        | Role::RevolvedFace
        | Role::AxisFace
        | Role::SweptFace
        | Role::LoftedFace
        | Role::MidSurfaceFace
        | Role::LocalFeatureFace => true,
        Role::NewEdge
        | Role::MidSurfaceEdge
        | Role::CornerVertex { .. }
        | Role::CapCornerVertex { .. } => false,
    }
}

/// Map a `LeafQuery::ByExtremal*` `axis_index` (0/1/2) back to the eval-side
/// [`crate::selector_vocabulary_v2::Axis`].  reify-ir stores the axis kind-
/// neutrally (it cannot depend on reify-eval); this is the inverse bridge.
/// (task 3523)
fn extremal_axis_from_index(
    axis_index: u8,
) -> Result<crate::selector_vocabulary_v2::Axis, QueryError> {
    use crate::selector_vocabulary_v2::Axis;
    match axis_index {
        0 => Ok(Axis::X),
        1 => Ok(Axis::Y),
        2 => Ok(Axis::Z),
        other => Err(QueryError::QueryFailed(format!(
            "ByExtremal: invalid axis_index {other} (expected 0/1/2 for X/Y/Z)"
        ))),
    }
}

/// Map a `LeafQuery::ByExtremal*` `max` flag to [`crate::selector_vocabulary_v2::ExtremalSense`].
fn extremal_sense_from_max(max: bool) -> crate::selector_vocabulary_v2::ExtremalSense {
    use crate::selector_vocabulary_v2::ExtremalSense;
    if max {
        ExtremalSense::Max
    } else {
        ExtremalSense::Min
    }
}

/// Extract the parent handle's sub-shapes of `kind` (Face → `extract_faces`,
/// Edge → `extract_edges`) for use as the candidate slice of a kind-agnostic
/// extremal leaf.  Body/Vertex are unsupported for the Face-kind extremal ctors
/// registered by task 3523. (task 3523)
fn extract_by_kind<K: GeometryKernel + ?Sized>(
    kind: SelectorKind,
    handle: GeometryHandleId,
    kernel: &mut K,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    match kind {
        SelectorKind::Face => kernel_calls::extract_faces(kernel, handle),
        SelectorKind::Edge => kernel_calls::extract_edges(kernel, handle),
        SelectorKind::Body | SelectorKind::Vertex => Err(QueryError::QueryFailed(
            "ByExtremal candidate extraction is only defined for Face/Edge selectors".into(),
        )),
    }
}

// ── R3b: kernel-free carried-topology resolution mode (task 4122) ──────────

/// Resolve a [`SelectorValue`] against baked per-face normals WITHOUT a
/// geometry kernel — the eval-path "carried-topology resolution MODE" of the
/// 4118 selector executor. Callers pass `CarriedTopology::face_normals()`
/// (R3a, task 4654).
///
/// The `ByNormal` leaf applies the same [`NormalCone`] the kernel-bound
/// `topology_selectors::faces_by_normal` uses, over `face_normals` in slice
/// order, so PRD §7.2 two-way parity (eval-resolution ==
/// live-kernel-resolution node-set) holds by construction. Set composition is
/// the shared [`compose`].
///
/// Resolvable leaves: only [`LeafQuery::ByNormal`]. The carried topology bakes
/// per-face normals + a boundary association and NOTHING else, so every other
/// leaf (`ByArea`/`ByLength`/`Named`/`ByRole`/…) is an HONEST decline — it
/// returns [`QueryError::QueryFailed`] rather than a silently-empty result,
/// keeping the resolver bounded and truthful about what carried data can
/// answer. The decline text keeps its historical
/// `resolve_against_carried_topology:` prefix verbatim.
///
/// The selector's `target.kernel_handle` is irrelevant here: symbolic refs
/// (`kernel_handle: None`) are the norm on the eval path and no kernel deref
/// ever occurs.
///
/// # Errors
///
/// - [`QueryError::QueryFailed`] when a `ByNormal` `dir`/`tol_rad` is invalid
///   ([`NormalCone::new`]), or when a face normal is degenerate (near-zero
///   magnitude).
/// - [`QueryError::QueryFailed`] for any non-`ByNormal` leaf (honest decline).
//
// Resolution outcomes flow entirely through the `Result` return value — there is
// no soft-diagnostic side channel, because the carried-topology path currently
// HARD-declines every non-`ByNormal` leaf (`QueryError`) and so emits no
// `Diagnostic`. A `&mut Vec<Diagnostic>` parameter (the kernel-bound twin
// `resolve_with_attributes` carries one for `W_TOPOLOGY_TAG_STALE`-style soft
// conditions) is deliberately NOT plumbed here: it would be dead today (YAGNI).
// Reintroduce it as a single mechanical change if a carried-topology leaf ever
// grows a soft condition.
pub fn resolve_against_face_normals(
    selector: &SelectorValue,
    face_normals: &[(GeometryHandleId, [f64; 3])],
) -> Result<Vec<GeometryHandleId>, QueryError> {
    compose(selector, &mut |_kind, _target, query| match query {
        LeafQuery::ByNormal { dir, tol_rad } => {
            let cone = NormalCone::new("faces_by_normal", *dir, *tol_rad)?;
            let mut out: Vec<GeometryHandleId> = Vec::new();
            for (id, raw) in face_normals {
                if cone.normal_within(*id, *raw)? {
                    out.push(*id);
                }
            }
            Ok(out)
        }
        other => Err(QueryError::QueryFailed(format!(
            "resolve_against_carried_topology: leaf query {other:?} is not resolvable \
             against carried topology (only ByNormal is baked — carried topology \
             carries per-face normals + boundary only)"
        ))),
    })
}

// ── Per-leaf classification for the fail-closed gate (task #4812, #12409) ─────

/// Map one leaf of `kind` to the [`reify_ir::QueryCapability`] the
/// fail-closed gate needs (task #4812, P0β).
///
/// - A Face `Named(label)` with a role keyword ([`face_role_keyword`]) →
///   `Some(BRepOnly)`: it reads construction history, like `ByRole`.
/// - Any other `Named(_)` → `None` (un-gated): a non-keyword label, or a role
///   keyword on an Edge, Vertex or Body leaf, never reads geometry, so its
///   empty + `TopologyTagStale` outcome holds on every repr.
/// - `ByRole(_)`, `CreatedByFeature(_)`, `SplitByFeature(_)` → `Some(BRepOnly)`
///   (construction-history-dependent; fails closed on Mesh until task 4262 writes the
///   Manifold attribute table).
/// - All geometric-predicate/bulk variants → `Some(BRepAndMesh)` (resolves on BRep and Mesh,
///   fails closed on Sdf/Voxel/VolumeMesh).
///
/// The match is EXHAUSTIVE (no `_` wildcard) so a future `LeafQuery` variant is a
/// compile error.
pub(crate) fn region_query_capability(
    kind: SelectorKind,
    query: &LeafQuery,
) -> Option<reify_ir::QueryCapability> {
    use reify_ir::QueryCapability;

    match query {
        LeafQuery::Named(label) if face_role_keyword(kind, label).is_some() => {
            Some(QueryCapability::BRepOnly)
        }
        LeafQuery::Named(_) => None,
        LeafQuery::ByRole(_) => Some(QueryCapability::BRepOnly),
        // Task 4831 (P3β / PRD §3 D3 sub-case a): provenance leaves are
        // construction-history-dependent, same as ByRole — fail closed on
        // non-BRep reprs (Mesh/Sdf/Voxel/VolumeMesh).
        LeafQuery::CreatedByFeature(_) | LeafQuery::SplitByFeature(_) => {
            Some(QueryCapability::BRepOnly)
        }
        LeafQuery::All
        | LeafQuery::ByNormal { .. }
        | LeafQuery::ByArea { .. }
        | LeafQuery::ByLength { .. }
        | LeafQuery::ByHeight { .. }
        | LeafQuery::ByParallel { .. }
        | LeafQuery::BoundaryOfFacesByNormal { .. }
        | LeafQuery::ByConvexity { .. }
        | LeafQuery::ByPerpendicular { .. }
        | LeafQuery::BySurfaceKind(_)
        | LeafQuery::ByCurveKind(_)
        | LeafQuery::ByExtremalBbox { .. }
        | LeafQuery::ByExtremalCentroid { .. } => Some(QueryCapability::BRepAndMesh),
    }
}

/// A representative `.ri`-style helper name for one leaf, for gate diagnostic
/// messages (task #4812, P0β).
///
/// The name is user-visible diagnostic content: it tells the user which leaf
/// the repr gate refused, and the selector_resolve and realized_world gate
/// tests pin it.
pub(crate) fn leaf_display_name(kind: SelectorKind, query: &LeafQuery) -> String {
    let kind_str = match kind {
        SelectorKind::Face => "faces",
        SelectorKind::Edge => "edges",
        SelectorKind::Vertex => "vertices",
        SelectorKind::Body => "bodies",
    };

    match query {
        LeafQuery::All => kind_str.to_string(),
        LeafQuery::ByNormal { .. } => format!("{kind_str}_by_normal"),
        LeafQuery::ByArea { .. } => format!("{kind_str}_by_area"),
        LeafQuery::ByLength { .. } => format!("{kind_str}_by_length"),
        LeafQuery::ByHeight { .. } => format!("{kind_str}_at_height"),
        LeafQuery::ByParallel { .. } => format!("{kind_str}_parallel_to"),
        LeafQuery::BoundaryOfFacesByNormal { dir, .. } => {
            crate::selector_vocabulary_v2::boundary_of_faces_selector_name(*dir).to_string()
        }
        LeafQuery::ByConvexity { convexity, .. } => match convexity {
            reify_ir::value::EdgeConvexity::Convex => "convex_edges".to_string(),
            reify_ir::value::EdgeConvexity::Concave => "concave_edges".to_string(),
        },
        LeafQuery::ByPerpendicular { .. } => format!("{kind_str}_perpendicular_to"),
        LeafQuery::BySurfaceKind(_) => format!("{kind_str}_by_surface_kind"),
        LeafQuery::ByCurveKind(_) => format!("{kind_str}_by_curve_kind"),
        LeafQuery::ByExtremalBbox { .. } => format!("{kind_str}_extremal_bbox"),
        LeafQuery::ByExtremalCentroid { .. } => format!("{kind_str}_extremal_centroid"),
        LeafQuery::ByRole(role) => format!("{kind_str}_by_role({role:?})"),
        // The ctor the user wrote: `face("top")`, `edge("top")`, ….
        LeafQuery::Named(label) => {
            let ctor = match kind {
                SelectorKind::Face => "face",
                SelectorKind::Edge => "edge",
                SelectorKind::Vertex => "vertex",
                SelectorKind::Body => "solid_body",
            };
            format!("{ctor}({label:?})")
        }
        // Task 4831 (P3β): fixed display names, not FeatureId-parametric.
        // Deliberate asymmetry: the resolve-time empty→Undef warning in
        // `geometry_ops::resolve_selector_to_list` DOES embed the concrete
        // `FeatureId` in its message, because that warning fires once for a
        // specific query and the id is the whole diagnostic payload; this
        // gate-diagnostic name instead identifies the *query shape* (like
        // every other arm above) for the P0β capability gate, which is
        // per-repr rather than per-feature.
        LeafQuery::CreatedByFeature(_) => format!("{kind_str}_created_by_feature"),
        LeafQuery::SplitByFeature(_) => format!("{kind_str}_split_by_feature"),
    }
}

#[cfg(test)]
mod tests;
