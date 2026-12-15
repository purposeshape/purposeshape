//! Selector resolution (selector-resolution-factoring α, task 8747): lowers a
//! constructed `SelectorValue` to the geometry sub-shape handles it selects.
//!
//! Composition and leaf resolution are orthogonal, so each has one home:
//! [`compose`] is the ONE `Union`/`Intersect`/`Difference` rule, and each
//! resolution mode supplies only a leaf closure. The kernel-free
//! carried-topology mode is [`resolve_against_face_normals`].
//!
//! This module imports downward from `topology_selectors` (the leaf
//! predicates and [`NormalCone`]); `topology_selectors` never imports it.

use std::collections::HashSet;

use reify_core::ty::SelectorKind;
use reify_ir::value::{GeometryHandleRef, LeafQuery, SelectorNode, SelectorValue};
use reify_ir::{GeometryHandleId, QueryError};

use crate::topology_selectors::NormalCone;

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

#[cfg(test)]
mod tests;
