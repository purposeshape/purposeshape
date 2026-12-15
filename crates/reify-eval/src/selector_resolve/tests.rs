//! Unit tests for `selector_resolve` (task 8747).

use super::*;
use reify_core::identity::RealizationNodeId;
use reify_core::ty::SelectorKind;
use reify_ir::value::{GeometryHandleRef, LeafQuery, SelectorValue};
use reify_ir::{GeometryHandleId, QueryError};

// ── resolve_against_face_normals: the kernel-free carried-topology mode ──────

/// A symbolic part reference (`kernel_handle: None`), the norm on the eval
/// path: the face-normal resolver never dereferences it.
fn symbolic_part() -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: RealizationNodeId::new("part", 0),
        upstream_values_hash: [3u8; 32],
        kernel_handle: None,
    }
}

fn by_normal(dir: [f64; 3], tol_rad: f64) -> SelectorValue {
    SelectorValue::leaf(
        SelectorKind::Face,
        symbolic_part(),
        LeafQuery::ByNormal { dir, tol_rad },
    )
    .expect("Face kind matches ByNormal")
}

fn one_degree() -> f64 {
    1.0_f64.to_radians()
}

/// Unwrap a `QueryError::QueryFailed` message, failing on any other shape.
fn query_failed_text<T: std::fmt::Debug>(r: Result<T, QueryError>) -> String {
    match r {
        Err(QueryError::QueryFailed(msg)) => msg,
        other => panic!("expected Err(QueryFailed), got {other:?}"),
    }
}

fn ids(v: &[u64]) -> Vec<GeometryHandleId> {
    v.iter().copied().map(GeometryHandleId).collect()
}

/// Duplicate-bearing per-face normals, so the K3 dedup of each combinator is
/// observable: +z faces are 3, 1, 3 (in that order) and +y faces are 2, 2.
fn dup_face_normals() -> Vec<(GeometryHandleId, [f64; 3])> {
    vec![
        (GeometryHandleId(3), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [0.0, 1.0, 0.0]),
        (GeometryHandleId(1), [0.0, 0.0, 1.0]),
        (GeometryHandleId(3), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [0.0, 1.0, 0.0]),
    ]
}

/// A cone around (0, 1, 1) wide enough (50°) to take both the +z and the +y
/// faces, each 45° off its axis.
fn z_or_y() -> SelectorValue {
    by_normal([0.0, 1.0, 1.0], 50.0_f64.to_radians())
}

#[test]
fn face_normals_by_normal_leaf_selects_in_first_seen_order() {
    let face_normals = vec![
        (GeometryHandleId(5), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [1.0, 0.0, 0.0]),
        (GeometryHandleId(9), [0.0, 0.0, 4.0]),
    ];
    let resolved =
        resolve_against_face_normals(&by_normal([0.0, 0.0, 1.0], one_degree()), &face_normals)
            .expect("ByNormal resolves");
    assert_eq!(resolved, ids(&[5, 9]), "the +z faces, in slice order");
}

#[test]
fn face_normals_non_by_normal_leaf_is_the_verbatim_decline() {
    let all = SelectorValue::leaf(SelectorKind::Face, symbolic_part(), LeafQuery::All)
        .expect("All accepts any kind");
    let msg = query_failed_text(resolve_against_face_normals(&all, &dup_face_normals()));
    assert_eq!(
        msg,
        format!(
            "resolve_against_carried_topology: leaf query {:?} is not resolvable against carried topology (only ByNormal is baked — carried topology carries per-face normals + boundary only)",
            LeafQuery::All
        )
    );
}

#[test]
fn face_normals_degenerate_normal_bad_tol_and_zero_dir_give_normal_cone_texts() {
    let degenerate = vec![
        (GeometryHandleId(1), [0.0, 0.0, 1.0]),
        (GeometryHandleId(3), [0.0, 0.0, 0.0]),
    ];
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 1.0], one_degree()),
            &degenerate
        )),
        "FaceNormal(GeometryHandleId(3)) returned a degenerate (near-zero) normal"
    );
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 1.0], f64::NAN),
            &dup_face_normals()
        )),
        "faces_by_normal: angular_tol_rad must be finite and in [0, π] (got NaN)"
    );
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 0.0], one_degree()),
            &dup_face_normals()
        )),
        "faces_by_normal: target direction must be non-zero and finite"
    );
}

#[test]
fn face_normals_union_dedups_in_first_seen_order() {
    let plus_z = by_normal([0.0, 0.0, 1.0], one_degree());
    let plus_y = by_normal([0.0, 1.0, 0.0], one_degree());
    let union = SelectorValue::union(vec![plus_z, plus_y]).expect("same-kind union");
    assert_eq!(
        resolve_against_face_normals(&union, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1, 2]),
        "+z gives 3,1,3 and +y gives 2,2; the union keeps first sightings"
    );
}

#[test]
fn face_normals_intersect_keeps_first_child_order_with_dedup() {
    let plus_z = by_normal([0.0, 0.0, 1.0], one_degree());
    let intersect = SelectorValue::intersect(vec![z_or_y(), plus_z]).expect("same-kind intersect");
    assert_eq!(
        resolve_against_face_normals(&intersect, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1]),
        "the first child (3,2,1,3,2) filtered to +z members, deduped, in its order"
    );
}

#[test]
fn face_normals_difference_removes_b_and_dedups_a() {
    let plus_y = by_normal([0.0, 1.0, 0.0], one_degree());
    let difference = SelectorValue::difference(z_or_y(), plus_y).expect("same-kind difference");
    assert_eq!(
        resolve_against_face_normals(&difference, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1]),
        "a (3,2,1,3,2) minus b (2,2), deduped, in a's order"
    );
}

#[test]
fn face_normals_empty_slice_resolves_to_empty() {
    assert_eq!(
        resolve_against_face_normals(&by_normal([0.0, 0.0, 1.0], one_degree()), &[])
            .expect("resolves"),
        Vec::<GeometryHandleId>::new()
    );
    let union = SelectorValue::union(vec![by_normal([0.0, 0.0, 1.0], one_degree()), z_or_y()])
        .expect("same-kind union");
    assert_eq!(
        resolve_against_face_normals(&union, &[]).expect("resolves"),
        Vec::<GeometryHandleId>::new()
    );
}
