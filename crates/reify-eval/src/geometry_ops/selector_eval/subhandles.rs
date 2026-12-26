//! The kernel-bearing sub-handle dispatchers: a kernel filter or relational
//! query's retained handles, re-keyed onto the parent's canonical sub-handles.

use reify_core::Diagnostic;
use reify_ir::{GeometryHandleId, kernel_calls};

use crate::geometry_ops::args::positional::resolve_owner_solid_handle;

/// Dispatch the `shared_edges(face_a, face_b)` selector per design-doc §4.3.
///
/// Pipeline:
///   1. Derive each face's parent solid via `selector_vocabulary_v2::owner_body_of`
///      (which issues `GeometryQuery::OwnerBody` and decodes the `Value::Int`
///      reply). On query error → warning + `Value::Undef`.
///   2. If the two parents differ → push a "different parent solids" warning
///      and return `Value::List(vec![])` (silent degrade — empty list is
///      structurally valid as a `List<Geometry>` cell while the warning
///      surfaces the user-actionable issue).
///   3. Recover each face's 0-based index in the parent via
///      `extract_faces(parent)` + `position`. On extract error OR a face not
///      appearing in `extract_faces` → warning + `Value::Undef`.
///   4. Dispatch `GeometryQuery::SharedEdges { shape, face_a, face_b }`. On
///      query error or non-`Value::List` reply → warning + `Value::Undef`.
///   5. Map the reply integer indices back to edge handles via
///      `extract_edges(parent)`. Skip indices that fall outside the edge
///      enumeration (defensive against a kernel bug rather than a hard
///      failure mode — see design-doc §4.3 for the rationale).
///   6. Recover the parent solid's `(realization_ref, upstream_values_hash)` via
///      `resolve_owner_solid_handle(values, parent_a)`. Falls through to `None`
///      when the parent solid is not hydrated in `values` (PRD invariant #2).
///   7. Return `Value::List(Vec<Value::GeometryHandle>)` edge sub-handles per PRD §4 (KGQ-κ).
pub(in crate::geometry_ops) fn dispatch_shared_edges(
    kernel: &mut dyn reify_ir::GeometryKernel,
    face_a: GeometryHandleId,
    face_b: GeometryHandleId,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
    values: &reify_ir::ValueMap,
) -> Option<reify_ir::Value> {
    // (1) Derive parents via OwnerBody.
    let parent_a = match crate::selector_vocabulary_v2::owner_body_of(kernel, face_a) {
        Ok(p) => p,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} OwnerBody({:?}) failed: {}",
                helper_name, face_a, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let parent_b = match crate::selector_vocabulary_v2::owner_body_of(kernel, face_b) {
        Ok(p) => p,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} OwnerBody({:?}) failed: {}",
                helper_name, face_b, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    // (2) Cross-solid guard rail: empty list + warning when faces span
    //     different parents (design-doc §4.3).
    if parent_a != parent_b {
        diagnostics.push(Diagnostic::warning(format!(
            "{}: faces have different parent solids ({:?} vs {:?}); returning empty list",
            helper_name, parent_a, parent_b
        )));
        return Some(reify_ir::Value::List(Vec::new()));
    }

    // (3) Recover 0-based face indices via extract_faces(parent).
    let faces = match kernel_calls::extract_faces(kernel, parent_a) {
        Ok(f) => f,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} extract_faces({:?}) failed: {}",
                helper_name, parent_a, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let idx_a = match faces.iter().position(|h| *h == face_a) {
        Some(i) => i,
        None => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}: face_a {:?} is not a child of parent {:?} (was extract_faces called?)",
                helper_name, face_a, parent_a
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let idx_b = match faces.iter().position(|h| *h == face_b) {
        Some(i) => i,
        None => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}: face_b {:?} is not a child of parent {:?} (was extract_faces called?)",
                helper_name, face_b, parent_a
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    // (4) Dispatch SharedEdges query.
    let reply = match kernel.query(&reify_ir::GeometryQuery::SharedEdges {
        shape: parent_a,
        face_a: idx_a,
        face_b: idx_b,
    }) {
        Ok(v) => v,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} SharedEdges query failed: {}",
                helper_name, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let int_indices = match reply {
        reify_ir::Value::List(items) => items,
        other => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}: expected Value::List from SharedEdges, got {:?}",
                helper_name, other
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    // (5) Map reply indices back to edge handles via extract_edges(parent).
    let edges = match kernel_calls::extract_edges(kernel, parent_a) {
        Ok(e) => e,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} extract_edges({:?}) failed: {}",
                helper_name, parent_a, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };
    let mut out: Vec<GeometryHandleId> = Vec::with_capacity(int_indices.len());
    for item in int_indices {
        let idx = match item {
            reify_ir::Value::Int(i) => i,
            other => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{}: expected Value::Int element in SharedEdges list, got {:?}",
                    helper_name, other
                )));
                return Some(reify_ir::Value::Undef);
            }
        };
        let usize_idx: usize = match idx.try_into() {
            Ok(u) => u,
            Err(_) => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{}: SharedEdges returned negative index {}",
                    helper_name, idx
                )));
                return Some(reify_ir::Value::Undef);
            }
        };
        // Defensive: silently skip out-of-range indices rather than failing
        // hard — surfaces a malformed kernel reply as a smaller-than-expected
        // list rather than total cell collapse.
        if let Some(h) = edges.get(usize_idx) {
            out.push(*h);
        }
    }

    // (6) Recover the parent solid's realization_ref + upstream_values_hash from
    //     `values`. Edge sub-handles must compose from the parent solid's hash
    //     (PRD §4 cache coherence), not from a face sub-handle hash.
    //     Falls through to None when the parent solid cell is absent (e.g. unnamed
    //     inline solid), per PRD invariant #2 (never partial-construct sub-handles).
    let (parent_rr, parent_hash) = resolve_owner_solid_handle(values, parent_a)?;

    // (7) Emit List<Value::GeometryHandle> edge sub-handles via dispatch_filtered_subhandles,
    //     which re-extracts extract_edges(parent) to map retained ids → TopExp indices and
    //     builds make_sub_handle entries per PRD §4 iii/iv.
    dispatch_filtered_subhandles(
        kernel,
        parent_a,
        crate::topology_selectors::SubKind::Edge,
        &parent_rr,
        &parent_hash,
        Ok(out),
        helper_name,
        diagnostics,
    )
}

/// Run a pre-computed filtered-selector result and emit a `Value::List` of
/// `Value::GeometryHandle` sub-handles whose `upstream_values_hash` encodes the
/// canonical TopExp index of each retained sub-shape (PRD §4 iii/iv).
///
/// After the filter returns the retained `Vec<GeometryHandleId>`, we
/// re-extract the canonical sub-shape list and map each retained id to its
/// 0-based position, so `faces_by_normal(box,+z,1°)[0]` hashes identically to
/// `faces(box)[k]` for the same physical face.  Relies on PRD §4 intra-session
/// handle persistence (extract_* yields stable ids within a session).
///
/// Defensively warns + skips any retained id absent from the canonical list
/// rather than crashing — surfaces a malformed kernel state as a
/// shorter-than-expected list rather than total cell collapse.
#[allow(clippy::too_many_arguments)]
pub(in crate::geometry_ops) fn dispatch_filtered_subhandles(
    kernel: &mut dyn reify_ir::GeometryKernel,
    parent_kernel_handle: GeometryHandleId,
    sub_kind: crate::topology_selectors::SubKind,
    parent_rr: &reify_core::identity::RealizationNodeId,
    parent_hash: &[u8; 32],
    filter_result: Result<Vec<GeometryHandleId>, reify_ir::QueryError>,
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let retained = match filter_result {
        Ok(ids) => ids,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{} kernel query failed: {}",
                helper_name, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    // Re-extract the canonical list to recover each retained id's TopExp index.
    // The filter helper already called extract_* once; this second call is safe
    // because PRD §4 intra-session handle persistence guarantees stable ids+order.
    let canonical = match sub_kind {
        crate::topology_selectors::SubKind::Edge => {
            kernel_calls::extract_edges(kernel, parent_kernel_handle)
        }
        crate::topology_selectors::SubKind::Face => {
            kernel_calls::extract_faces(kernel, parent_kernel_handle)
        }
        // SubKind::Vertex is unreachable here: Vertex selectors only carry
        // LeafQuery::All or LeafQuery::Named (K1 rejects every predicate query
        // — ByLength, ByArea, ByNormal, etc. — for Vertex kind via
        // required_kind()).  dispatch_filtered_subhandles is called ONLY from
        // predicate-filter dispatch arms (edges_by_length, faces_by_normal,
        // etc.); the All/Named resolution path for vertices goes through
        // dispatch_extract_subshapes instead.
        crate::topology_selectors::SubKind::Vertex => {
            unreachable!(
                "dispatch_filtered_subhandles called with SubKind::Vertex — \
                 Vertex selectors carry only All/Named leaves (no predicate \
                 filters exist for 0-D topology); predicate callers are \
                 Face/Edge-only"
            )
        }
        // SubKind::Solid is only used by the Split dispatch arm, which calls
        // execute_split directly — it never reaches dispatch_filtered_subhandles.
        crate::topology_selectors::SubKind::Solid => {
            unreachable!(
                "dispatch_filtered_subhandles called with SubKind::Solid — \
                 split pieces are handled by the Split arm via execute_split, \
                 not through the filter-subhandle path"
            )
        }
    };
    let canonical = match canonical {
        Ok(ids) => ids,
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}: canonical re-extract failed: {}",
                helper_name, err
            )));
            return Some(reify_ir::Value::Undef);
        }
    };

    let canonical_index_map: std::collections::HashMap<GeometryHandleId, usize> = canonical
        .iter()
        .enumerate()
        .map(|(i, &id)| (id, i))
        .collect();
    let mut elements: Vec<reify_ir::Value> = Vec::with_capacity(retained.len());
    for retained_id in retained {
        match canonical_index_map.get(&retained_id) {
            Some(&canonical_index) => {
                elements.push(crate::topology_selectors::make_sub_handle(
                    parent_rr,
                    parent_hash,
                    sub_kind,
                    canonical_index as u32,
                    retained_id,
                ));
            }
            None => {
                diagnostics.push(Diagnostic::warning(format!(
                    "{}: retained handle {:?} absent from canonical list; skipping",
                    helper_name, retained_id
                )));
            }
        }
    }
    Some(reify_ir::Value::List(elements))
}

/// Issue `extract_edges` (or `extract_faces`, per `sub_kind`) for the given
/// parent kernel handle and return a `Value::List` of `Value::GeometryHandle`
/// sub-handles (PRD §4). Each element carries:
/// - `realization_ref` — cloned from the parent (unchanged per PRD §4).
/// - `upstream_values_hash` — `compose_sub_handle_hash(parent_hash, sub_kind, index)`.
/// - `kernel_handle` — the kernel id returned by `extract_edges`/`extract_faces`.
///
/// Returns `Some(Value::Undef)` (with a Warning diagnostic) on kernel error —
/// preserving the same defensive-downgrade contract as the sibling dispatchers
/// (`dispatch_point3_length_reply`, `dispatch_point_on_shape`, etc.).
// Task 4118 (γ): the `edges`/`faces` All-leaf construction path is now
// kernel-FREE (see `build_leaf_selector`), so eager sub-shape extraction has no
// caller at construction time. Retained (allow dead_code) — the kernel-bearing
// `ResolveSelector` resolution path (step-6) re-realizes selectors and may reuse
// this eager-extraction shape; remove if it stays unused.
#[allow(dead_code)]
fn dispatch_extract_subshapes(
    kernel: &mut dyn reify_ir::GeometryKernel,
    parent_kernel_handle: GeometryHandleId,
    sub_kind: crate::topology_selectors::SubKind,
    parent_realization_ref: &reify_core::identity::RealizationNodeId,
    parent_hash: &[u8; 32],
    helper_name: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ir::Value> {
    let result = match sub_kind {
        crate::topology_selectors::SubKind::Edge => {
            kernel_calls::extract_edges(kernel, parent_kernel_handle)
        }
        crate::topology_selectors::SubKind::Face => {
            kernel_calls::extract_faces(kernel, parent_kernel_handle)
        }
        crate::topology_selectors::SubKind::Vertex => {
            kernel_calls::extract_vertices(kernel, parent_kernel_handle)
        }
        // SubKind::Solid is only used by the Split dispatch arm, which calls
        // execute_split directly and does NOT go through dispatch_extract_subshapes.
        crate::topology_selectors::SubKind::Solid => {
            unreachable!(
                "dispatch_extract_subshapes called with SubKind::Solid — \
                 split pieces are produced via execute_split in the Split arm, \
                 not through the extract-subshapes path"
            )
        }
    };
    match result {
        Ok(sub_ids) => {
            let elements = sub_ids
                .into_iter()
                .enumerate()
                .map(|(i, sub_kernel_id)| {
                    crate::topology_selectors::make_sub_handle(
                        parent_realization_ref,
                        parent_hash,
                        sub_kind,
                        i as u32,
                        sub_kernel_id,
                    )
                })
                .collect();
            Some(reify_ir::Value::List(elements))
        }
        Err(err) => {
            diagnostics.push(Diagnostic::warning(format!(
                "{}({:?}): kernel error: {}",
                helper_name, parent_kernel_handle, err
            )));
            Some(reify_ir::Value::Undef)
        }
    }
}

#[cfg(test)]
mod tests;
