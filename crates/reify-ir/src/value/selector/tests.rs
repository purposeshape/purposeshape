use super::*;
use crate::geometry_id::FeatureId;
use crate::value::test_fixtures::ghr;
use crate::value::Value;
use reify_core::ty::{SelectorKind, Type};

#[test]
fn selector_value_union_commutative_hash() {
    // union([a, b]) and union([b, a]) must produce the same hash and
    // compare equal, because Union is a commutative set operation.
    let qa = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let qb = LeafQuery::ByNormal { dir: [1., 0., 0.], tol_rad: 0.02 };
    let leaf_a =
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [1u8; 32], 1), qa)
            .unwrap();
    let leaf_b =
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [2u8; 32], 1), qb)
            .unwrap();
    let union_ab = SelectorValue::union(vec![leaf_a.clone(), leaf_b.clone()]).unwrap();
    let union_ba = SelectorValue::union(vec![leaf_b, leaf_a]).unwrap();
    assert_eq!(
        union_ab.content_hash(),
        union_ba.content_hash(),
        "union([a,b]) and union([b,a]) must hash identically (commutative)"
    );
    assert_eq!(union_ab, union_ba,
        "union([a,b]) and union([b,a]) must be equal (commutative)");
}

#[test]
fn selector_value_intersect_commutative_hash() {
    // intersect([a, b]) == intersect([b, a]) for the same reason.
    let qa = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let qb = LeafQuery::ByNormal { dir: [1., 0., 0.], tol_rad: 0.02 };
    let leaf_a =
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [1u8; 32], 1), qa)
            .unwrap();
    let leaf_b =
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [2u8; 32], 1), qb)
            .unwrap();
    let i_ab = SelectorValue::intersect(vec![leaf_a.clone(), leaf_b.clone()]).unwrap();
    let i_ba = SelectorValue::intersect(vec![leaf_b, leaf_a]).unwrap();
    assert_eq!(
        i_ab.content_hash(),
        i_ba.content_hash(),
        "intersect([a,b]) and intersect([b,a]) must hash identically (commutative)"
    );
    assert_eq!(i_ab, i_ba,
        "intersect([a,b]) and intersect([b,a]) must be equal (commutative)");
}

#[test]
fn selector_error_display_kind_mismatch() {
    use crate::value::SelectorError;
    let e = SelectorError::KindMismatch {
        expected: SelectorKind::Face,
        found: SelectorKind::Edge,
    };
    let s = e.to_string();
    assert!(s.contains("FaceSelector") && s.contains("EdgeSelector"),
        "KindMismatch Display must include both kind names; got: {s}");
}

#[test]
fn selector_error_display_empty_composition() {
    use crate::value::SelectorError;
    let e = SelectorError::EmptyComposition;
    let s = e.to_string();
    assert!(!s.is_empty(),
        "EmptyComposition Display must be non-empty; got: {s}");
}

// (b) Type inference: Value::Selector carries SelectorKind; infer_type delegates.
#[test]
fn value_selector_infer_type_face() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let sv = SelectorValue::leaf(SelectorKind::Face, target, q).unwrap();
    let v = Value::Selector(sv);
    assert_eq!(v.try_infer_type(), Some(Type::Selector(SelectorKind::Face)));
    assert_eq!(v.infer_type(), Type::Selector(SelectorKind::Face));
}

#[test]
fn value_selector_infer_type_edge() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByLength { min_m: 0.0, max_m: 1.0 };
    let sv = SelectorValue::leaf(SelectorKind::Edge, target, q).unwrap();
    let v = Value::Selector(sv);
    assert_eq!(v.try_infer_type(), Some(Type::Selector(SelectorKind::Edge)));
    assert_eq!(v.infer_type(), Type::Selector(SelectorKind::Edge));
}

#[test]
fn value_selector_infer_type_body() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::All;
    let sv = SelectorValue::leaf(SelectorKind::Body, target, q).unwrap();
    let v = Value::Selector(sv);
    assert_eq!(v.try_infer_type(), Some(Type::Selector(SelectorKind::Body)));
}

// (c) content_hash determinism: same selector hashes equal; different hashes differ.
#[test]
fn selector_value_content_hash_deterministic() {
    let q = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let sv1 = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), q.clone()).unwrap();
    let sv2 = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), q).unwrap();
    assert_eq!(sv1.content_hash(), sv2.content_hash(),
        "same construction must produce identical content_hash");
}

#[test]
fn selector_value_content_hash_differs_by_kind() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let qf = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let qe = LeafQuery::ByLength { min_m: 0.0, max_m: 1.0 };
    let sv_face = SelectorValue::leaf(SelectorKind::Face, target.clone(), qf).unwrap();
    let sv_edge = SelectorValue::leaf(SelectorKind::Edge, target, qe).unwrap();
    assert_ne!(sv_face.content_hash(), sv_edge.content_hash(),
        "different kind must produce different content_hash");
}

#[test]
fn selector_value_content_hash_differs_by_query() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q1 = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let q2 = LeafQuery::ByNormal { dir: [1., 0., 0.], tol_rad: 0.01 };
    let sv1 = SelectorValue::leaf(SelectorKind::Face, target.clone(), q1).unwrap();
    let sv2 = SelectorValue::leaf(SelectorKind::Face, target, q2).unwrap();
    assert_ne!(sv1.content_hash(), sv2.content_hash(),
        "different query direction must produce different content_hash");
}

#[test]
fn selector_value_content_hash_union_ne_intersect() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let leaf_a = SelectorValue::leaf(SelectorKind::Face, target.clone(), q.clone()).unwrap();
    let leaf_b = SelectorValue::leaf(SelectorKind::Face, target, q).unwrap();
    let union = SelectorValue::union(vec![leaf_a.clone(), leaf_b.clone()]).unwrap();
    let intersect = SelectorValue::intersect(vec![leaf_a, leaf_b]).unwrap();
    assert_ne!(union.content_hash(), intersect.content_hash(),
        "Union and Intersect of same children must hash differently");
}

// ── K1 (kind-closure) constructor tests (step-5 / RED) ─────────────────
// NOTE: K1 validation was implemented in step-4 (plan allowed this as
// "acceptable"), so these tests are immediately GREEN.

// K1 leaf↔query: ByNormal requires Face; supplying Edge must Err.
#[test]
fn k1_leaf_bynormal_rejects_edge() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    let result = SelectorValue::leaf(SelectorKind::Edge, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "ByNormal requires Face; Edge must be rejected"
    );
}

// K1 leaf↔query: ByLength requires Edge; supplying Face must Err.
#[test]
fn k1_leaf_bylength_rejects_face() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByLength { min_m: 0.0, max_m: 1.0 };
    let result = SelectorValue::leaf(SelectorKind::Face, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Face,
        }),
        "ByLength requires Edge; Face must be rejected"
    );
}

// K1 leaf↔query: ByArea requires Face; supplying Edge must Err.
#[test]
fn k1_leaf_byarea_rejects_edge() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByArea { min_m2: 0.0, max_m2: 1.0 };
    let result = SelectorValue::leaf(SelectorKind::Edge, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        })
    );
}

// K1 leaf↔query: ByHeight requires Edge; supplying Face must Err.
#[test]
fn k1_leaf_byheight_rejects_face() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByHeight { z_m: 0.0, tol_m: 0.01 };
    let result = SelectorValue::leaf(SelectorKind::Face, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Face,
        })
    );
}

// K1 leaf↔query: ByParallel requires Edge; supplying Body must Err.
#[test]
fn k1_leaf_byparallel_rejects_body() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByParallel { axis: [0., 0., 1.], tol_rad: 0.01 };
    let result = SelectorValue::leaf(SelectorKind::Body, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Body,
        })
    );
}

// K1 leaf↔query: Named and All accept any kind.
#[test]
fn k1_leaf_named_and_all_accept_any_kind() {
    let t1 = ghr("B", 0, [0u8; 32], 1);
    let t2 = ghr("B", 0, [0u8; 32], 1);
    let t3 = ghr("B", 0, [0u8; 32], 1);
    assert!(SelectorValue::leaf(SelectorKind::Body, t1, LeafQuery::All).is_ok());
    assert!(SelectorValue::leaf(SelectorKind::Face, t2, LeafQuery::Named("top".into())).is_ok());
    assert!(SelectorValue::leaf(SelectorKind::Edge, t3, LeafQuery::Named("rim".into())).is_ok());
}

// ── Task 5202: BoundaryOfFacesByNormal (top_edges / bottom_edges) ─────

// K1 leaf↔query: BoundaryOfFacesByNormal requires Edge.
#[test]
fn k1_leaf_boundary_of_faces_by_normal_requires_edge() {
    let q = LeafQuery::BoundaryOfFacesByNormal { dir: [0., 0., 1.], tol_rad: 0.01 };
    assert_eq!(q.required_kind(), Some(SelectorKind::Edge));
    assert_eq!(
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), q.clone()),
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Face,
        })
    );
    assert!(SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), q).is_ok());
}

// content_hash: the payload (dir, tol) and the variant tag both count —
// ByParallel shares the payload layout, so equal payloads must still
// hash apart through the tag byte alone.
#[test]
fn boundary_of_faces_by_normal_content_hash_distinguishes_payload_and_variant() {
    let edge_leaf = |q: LeafQuery| {
        SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), q).unwrap()
    };
    let up = edge_leaf(LeafQuery::BoundaryOfFacesByNormal {
        dir: [0., 0., 1.],
        tol_rad: 0.01,
    });
    let down = edge_leaf(LeafQuery::BoundaryOfFacesByNormal {
        dir: [0., 0., -1.],
        tol_rad: 0.01,
    });
    let up_wider = edge_leaf(LeafQuery::BoundaryOfFacesByNormal {
        dir: [0., 0., 1.],
        tol_rad: 0.02,
    });
    let parallel = edge_leaf(LeafQuery::ByParallel { axis: [0., 0., 1.], tol_rad: 0.01 });
    assert_ne!(up.content_hash(), down.content_hash(), "+Z and -Z must hash apart");
    assert_ne!(up.content_hash(), up_wider.content_hash(), "tol must enter the hash");
    assert_ne!(
        up.content_hash(),
        parallel.content_hash(),
        "BoundaryOfFacesByNormal must not hash equal to ByParallel on the same payload"
    );
}

// ── Task 5202: ByConvexity (concave_edges / convex_edges) ─────────────

// K1 leaf↔query: ByConvexity requires Edge.
#[test]
fn k1_leaf_by_convexity_requires_edge() {
    use crate::value::EdgeConvexity;
    let q = LeafQuery::ByConvexity { convexity: EdgeConvexity::Concave, tol_rad: 0.01 };
    assert_eq!(q.required_kind(), Some(SelectorKind::Edge));
    assert_eq!(
        SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), q.clone()),
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Face,
        })
    );
    assert!(SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), q).is_ok());
}

#[test]
fn by_convexity_content_hash_distinguishes_class_tol_and_variant() {
    use crate::value::EdgeConvexity;
    let edge_leaf = |q: LeafQuery| {
        SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), q).unwrap()
    };
    let convex =
        edge_leaf(LeafQuery::ByConvexity { convexity: EdgeConvexity::Convex, tol_rad: 0.01 });
    let concave =
        edge_leaf(LeafQuery::ByConvexity { convexity: EdgeConvexity::Concave, tol_rad: 0.01 });
    let convex_wider =
        edge_leaf(LeafQuery::ByConvexity { convexity: EdgeConvexity::Convex, tol_rad: 0.02 });
    let boundary = edge_leaf(LeafQuery::BoundaryOfFacesByNormal {
        dir: [0., 0., 1.],
        tol_rad: 0.01,
    });
    assert_ne!(convex.content_hash(), concave.content_hash(), "the class must enter the hash");
    assert_ne!(convex.content_hash(), convex_wider.content_hash(), "tol must enter the hash");
    assert_ne!(convex.content_hash(), boundary.content_hash());
    assert_ne!(concave.content_hash(), boundary.content_hash());
}

// ── Task 4536: ByRole(Role) attribute-role leaf query (step-5 RED) ─────
// RED (compile-failure) until step-6 adds the LeafQuery::ByRole variant.

// required_kind: ByRole(MidSurfaceFace) -> Face, ByRole(MidSurfaceEdge) -> Edge.
#[test]
fn byrole_required_kind_maps_role_to_kind() {
    use crate::geometry_id::Role;
    assert_eq!(
        LeafQuery::ByRole(Role::MidSurfaceFace).required_kind(),
        Some(SelectorKind::Face),
        "ByRole(MidSurfaceFace) must require a Face-kind selector"
    );
    assert_eq!(
        LeafQuery::ByRole(Role::MidSurfaceEdge).required_kind(),
        Some(SelectorKind::Edge),
        "ByRole(MidSurfaceEdge) must require an Edge-kind selector"
    );
}

// K1 leaf↔query: ByRole(MidSurfaceFace) accepts Face, rejects Edge.
#[test]
fn k1_leaf_byrole_mid_surface_face_kind_closure() {
    use crate::geometry_id::Role;
    let t_ok = ghr("B", 0, [0u8; 32], 1);
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            t_ok,
            LeafQuery::ByRole(Role::MidSurfaceFace)
        )
        .is_ok(),
        "Face-kind selector must accept a ByRole(MidSurfaceFace) leaf"
    );
    let t_bad = ghr("B", 0, [0u8; 32], 1);
    let result = SelectorValue::leaf(
        SelectorKind::Edge,
        t_bad,
        LeafQuery::ByRole(Role::MidSurfaceFace),
    );
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "Edge-kind selector must reject a ByRole(MidSurfaceFace) leaf (K1 kind-closure)"
    );
}

// content_hash: equal for equal ByRole leaves; distinct across the query
// (vs an All leaf of the same kind) and across role (Face vs Edge leaf).
#[test]
fn byrole_content_hash_is_stable_and_distinct() {
    use crate::geometry_id::Role;
    let face_role_a = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByRole(Role::MidSurfaceFace),
    )
    .unwrap();
    let face_role_b = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByRole(Role::MidSurfaceFace),
    )
    .unwrap();
    // Equal ByRole leaves hash equal (deterministic).
    assert_eq!(
        face_role_a, face_role_b,
        "two identical ByRole(MidSurfaceFace) Face leaves must be equal"
    );
    // Same kind, different query (ByRole vs All) — must differ (isolates the
    // fresh tag byte 7 + role encoding from the All tag).
    let face_all = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::All,
    )
    .unwrap();
    assert_ne!(
        face_role_a, face_all,
        "ByRole(MidSurfaceFace) must hash distinct from an All leaf of the same kind"
    );
    // Different role (and kind) — must differ.
    let edge_role = SelectorValue::leaf(
        SelectorKind::Edge,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByRole(Role::MidSurfaceEdge),
    )
    .unwrap();
    assert_ne!(
        face_role_a, edge_role,
        "ByRole(MidSurfaceFace) must hash distinct from ByRole(MidSurfaceEdge)"
    );
}

// ── Task 4831 (P3β): CreatedByFeature/SplitByFeature provenance leaf
// queries (step-1 RED) ──────────────────────────────────────────────
// RED (compile-failure) until step-2 adds the LeafQuery variants.

// required_kind: both provenance leaves require Face (D2).
#[test]
fn provenance_leaf_required_kind_is_face() {
    let fid = FeatureId::realization("Foo", 0);
    assert_eq!(
        LeafQuery::CreatedByFeature(fid.clone()).required_kind(),
        Some(SelectorKind::Face),
        "CreatedByFeature must require a Face-kind selector"
    );
    assert_eq!(
        LeafQuery::SplitByFeature(fid).required_kind(),
        Some(SelectorKind::Face),
        "SplitByFeature must require a Face-kind selector"
    );
}

// K1 leaf↔query: CreatedByFeature accepts Face, rejects Edge.
#[test]
fn k1_leaf_created_by_feature_kind_closure() {
    let fid = FeatureId::realization("Foo", 0);
    let t_ok = ghr("B", 0, [0u8; 32], 1);
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            t_ok,
            LeafQuery::CreatedByFeature(fid.clone())
        )
        .is_ok(),
        "Face-kind selector must accept a CreatedByFeature leaf"
    );
    let t_bad = ghr("B", 0, [0u8; 32], 1);
    let result = SelectorValue::leaf(
        SelectorKind::Edge,
        t_bad,
        LeafQuery::CreatedByFeature(fid),
    );
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "Edge-kind selector must reject a CreatedByFeature leaf (K1 kind-closure)"
    );
}

// K1 leaf↔query: SplitByFeature accepts Face, rejects Edge.
#[test]
fn k1_leaf_split_by_feature_kind_closure() {
    let fid = FeatureId::realization("Foo", 0);
    let t_ok = ghr("B", 0, [0u8; 32], 1);
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            t_ok,
            LeafQuery::SplitByFeature(fid.clone())
        )
        .is_ok(),
        "Face-kind selector must accept a SplitByFeature leaf"
    );
    let t_bad = ghr("B", 0, [0u8; 32], 1);
    let result = SelectorValue::leaf(
        SelectorKind::Edge,
        t_bad,
        LeafQuery::SplitByFeature(fid),
    );
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "Edge-kind selector must reject a SplitByFeature leaf (K1 kind-closure)"
    );
}

// content_hash: determinism + distinctness — never a hardcoded tag byte.
#[test]
fn provenance_leaf_content_hash_is_stable_and_distinct() {
    use crate::geometry_id::Role;

    let fid_a = FeatureId::realization("Foo", 0);
    let fid_b = FeatureId::realization("Bar", 0);

    let created_a1 = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::CreatedByFeature(fid_a.clone()),
    )
    .unwrap();
    let created_a2 = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::CreatedByFeature(fid_a.clone()),
    )
    .unwrap();
    // Determinism: same (kind,target,variant,fid) hashes identically.
    assert_eq!(
        created_a1, created_a2,
        "two identical CreatedByFeature(fid_a) leaves must be equal"
    );

    // Distinct FeatureId -> distinct hash.
    let created_b = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::CreatedByFeature(fid_b),
    )
    .unwrap();
    assert_ne!(
        created_a1, created_b,
        "CreatedByFeature(fid_a) must hash distinct from CreatedByFeature(fid_b)"
    );

    // CreatedByFeature vs SplitByFeature on the SAME fid -> distinct hash.
    let split_a = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::SplitByFeature(fid_a.clone()),
    )
    .unwrap();
    assert_ne!(
        created_a1, split_a,
        "CreatedByFeature(fid_a) must hash distinct from SplitByFeature(fid_a)"
    );

    // Distinct from an existing variant (ByRole) on the same target/kind.
    let by_role = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByRole(Role::Side),
    )
    .unwrap();
    assert_ne!(
        created_a1, by_role,
        "CreatedByFeature(fid_a) must hash distinct from ByRole(Side)"
    );
    assert_ne!(
        split_a, by_role,
        "SplitByFeature(fid_a) must hash distinct from ByRole(Side)"
    );
}

// K1 composition: union of face + edge selector must Err.
#[test]
fn k1_union_rejects_mixed_kinds() {
    let face_sel = SelectorValue::leaf(
        SelectorKind::Face, ghr("B", 0, [0u8; 32], 1),
        LeafQuery::All,
    ).unwrap();
    let edge_sel = SelectorValue::leaf(
        SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1),
        LeafQuery::All,
    ).unwrap();
    let result = SelectorValue::union(vec![face_sel, edge_sel]);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "union of Face+Edge must be rejected"
    );
}

// K1 composition: union of same-kind selectors must Ok with correct kind.
#[test]
fn k1_union_same_kind_ok() {
    let fa = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let fb = SelectorValue::leaf(SelectorKind::Face, ghr("C", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let u = SelectorValue::union(vec![fa, fb]).unwrap();
    assert_eq!(u.kind, SelectorKind::Face);
}

// K1 composition: intersect of mixed kinds must Err.
#[test]
fn k1_intersect_rejects_mixed_kinds() {
    let face_sel = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let edge_sel = SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    assert!(
        SelectorValue::intersect(vec![face_sel, edge_sel]).is_err(),
        "intersect of Face+Edge must be rejected"
    );
}

// K1 composition: intersect of same-kind must Ok.
#[test]
fn k1_intersect_same_kind_ok() {
    let ea = SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let eb = SelectorValue::leaf(SelectorKind::Edge, ghr("C", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let i = SelectorValue::intersect(vec![ea, eb]).unwrap();
    assert_eq!(i.kind, SelectorKind::Edge);
}

// K1 composition: difference of mixed kinds must Err.
#[test]
fn k1_difference_rejects_mixed_kinds() {
    let face_sel = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let edge_sel = SelectorValue::leaf(SelectorKind::Edge, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    assert!(
        SelectorValue::difference(face_sel, edge_sel).is_err(),
        "difference of Face-Edge must be rejected"
    );
}

// K1 composition: difference of same kind must Ok with correct kind.
#[test]
fn k1_difference_same_kind_ok() {
    let fa = SelectorValue::leaf(SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let fb = SelectorValue::leaf(SelectorKind::Face, ghr("C", 0, [0u8; 32], 1), LeafQuery::All).unwrap();
    let d = SelectorValue::difference(fa, fb).unwrap();
    assert_eq!(d.kind, SelectorKind::Face);
}

// K1 empty: union([]) => EmptyComposition.
#[test]
fn k1_empty_union_returns_empty_composition() {
    assert_eq!(
        SelectorValue::union(vec![]),
        Err(SelectorError::EmptyComposition)
    );
}

// K1 empty: intersect([]) => EmptyComposition.
#[test]
fn k1_empty_intersect_returns_empty_composition() {
    assert_eq!(
        SelectorValue::intersect(vec![]),
        Err(SelectorError::EmptyComposition)
    );
}

// ── SelectorKind::Vertex round-trip + K1 tests (step-3 RED / task 4368) ──
// Mirrors the Face/Edge/Body cases above; all fail to compile until
// step-4 adds Vertex => 3 to compute_content_hash's kind_byte match.

// (a) Value::Selector(Vertex leaf) infer_type == Selector(Vertex)
#[test]
fn value_selector_infer_type_vertex() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let sv = SelectorValue::leaf(SelectorKind::Vertex, target, LeafQuery::All).unwrap();
    let v = Value::Selector(sv);
    assert_eq!(v.try_infer_type(), Some(Type::Selector(SelectorKind::Vertex)));
    assert_eq!(v.infer_type(), Type::Selector(SelectorKind::Vertex));
}

// (b) content_hash of a Vertex leaf differs from Face/Edge/Body leaves
//     (kind_byte discrimination — kind_byte match is exhaustive and will
//     fail to compile until Vertex => 3 is added in step-4).
#[test]
fn selector_value_vertex_content_hash_differs_from_face_edge_body() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let sv_vertex = SelectorValue::leaf(SelectorKind::Vertex, target.clone(), LeafQuery::All).unwrap();
    let sv_face   = SelectorValue::leaf(SelectorKind::Face,   target.clone(), LeafQuery::All).unwrap();
    let sv_edge   = SelectorValue::leaf(SelectorKind::Edge,   target.clone(), LeafQuery::All).unwrap();
    let sv_body   = SelectorValue::leaf(SelectorKind::Body,   target,          LeafQuery::All).unwrap();
    assert_ne!(sv_vertex.content_hash(), sv_face.content_hash(),
        "Vertex and Face All-leaves must hash differently");
    assert_ne!(sv_vertex.content_hash(), sv_edge.content_hash(),
        "Vertex and Edge All-leaves must hash differently");
    assert_ne!(sv_vertex.content_hash(), sv_body.content_hash(),
        "Vertex and Body All-leaves must hash differently");
}

// (d1) K1: leaf(Vertex, t, All).is_ok()
#[test]
fn k1_vertex_all_leaf_ok() {
    let target = ghr("B", 0, [0u8; 32], 1);
    assert!(SelectorValue::leaf(SelectorKind::Vertex, target, LeafQuery::All).is_ok());
}

// (d2) K1: leaf(Vertex, t, Named("tip")).is_ok()
#[test]
fn k1_vertex_named_leaf_ok() {
    let target = ghr("B", 0, [0u8; 32], 1);
    assert!(
        SelectorValue::leaf(SelectorKind::Vertex, target, LeafQuery::Named("tip".into())).is_ok()
    );
}

// (e) K1 wrong-kind: leaf(Vertex, t, ByLength{..}) ==
//     Err(KindMismatch{expected:Edge, found:Vertex})
#[test]
fn k1_vertex_leaf_bylength_rejects_vertex() {
    let target = ghr("B", 0, [0u8; 32], 1);
    let q = LeafQuery::ByLength { min_m: 0.0, max_m: 1.0 };
    let result = SelectorValue::leaf(SelectorKind::Vertex, target, q);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Edge,
            found: SelectorKind::Vertex,
        }),
        "ByLength requires Edge; Vertex must be rejected"
    );
}

// (f) K1 cross-kind composition: union(vertex_all_leaf, face_all_leaf) == Err
#[test]
fn k1_union_vertex_face_rejects_mixed_kinds() {
    let vertex_sel = SelectorValue::leaf(
        SelectorKind::Vertex, ghr("B", 0, [0u8; 32], 1), LeafQuery::All,
    ).unwrap();
    let face_sel = SelectorValue::leaf(
        SelectorKind::Face, ghr("B", 0, [0u8; 32], 1), LeafQuery::All,
    ).unwrap();
    let result = SelectorValue::union(vec![vertex_sel, face_sel]);
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Vertex,
            found: SelectorKind::Face,
        }),
        "union of Vertex+Face must be rejected"
    );
}

// K2: constructing a full nested tree (Difference(Union(leaf,leaf), leaf))
// requires no kernel, proving construction is kernel-free.
#[test]
fn k2_nested_construction_is_kernel_free() {
    // All of this runs without any GeometryKernel in scope — reify-ir
    // has no kernel dependency, so constructors are pure by crate layering.
    let leaf_a = SelectorValue::leaf(
        SelectorKind::Face, ghr("Body", 0, [1u8; 32], 1),
        LeafQuery::ByNormal { dir: [0., 0., 1.], tol_rad: 0.01 },
    ).unwrap();
    let leaf_b = SelectorValue::leaf(
        SelectorKind::Face, ghr("Body", 0, [2u8; 32], 1),
        LeafQuery::ByArea { min_m2: 0.01, max_m2: 0.1 },
    ).unwrap();
    let leaf_c = SelectorValue::leaf(
        SelectorKind::Face, ghr("Body", 0, [3u8; 32], 1),
        LeafQuery::Named("top".into()),
    ).unwrap();
    let union = SelectorValue::union(vec![leaf_a, leaf_b]).unwrap();
    let result = SelectorValue::difference(union, leaf_c).unwrap();
    assert_eq!(result.kind, SelectorKind::Face);
}

// ── Task 3523: v2 leaf-predicate LeafQuery variants (step-1 RED) ───────
// RED (compile-failure) until step-2 adds the 5 new LeafQuery variants:
// ByPerpendicular / BySurfaceKind / ByCurveKind / ByExtremalBbox /
// ByExtremalCentroid.

// required_kind: ByPerpendicular -> None (kind-agnostic, resolves per
// selector kind), BySurfaceKind -> Face, ByCurveKind -> Edge,
// ByExtremal{Bbox,Centroid} -> None (kind-agnostic; resolution extracts
// sub-shapes of the selector's kind).
#[test]
fn v2_leaf_required_kind_maps_variant_to_kind() {
    use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};
    assert_eq!(
        LeafQuery::ByPerpendicular { axis: [0., 0., 1.], tol_rad: 0.01 }.required_kind(),
        None,
        "ByPerpendicular is kind-agnostic (Face and Edge are both legal)"
    );
    assert_eq!(
        LeafQuery::BySurfaceKind(FaceSurfaceKind::Plane).required_kind(),
        Some(SelectorKind::Face),
        "BySurfaceKind must require a Face-kind selector"
    );
    assert_eq!(
        LeafQuery::ByCurveKind(EdgeCurveKind::Line).required_kind(),
        Some(SelectorKind::Edge),
        "ByCurveKind must require an Edge-kind selector"
    );
    assert_eq!(
        LeafQuery::ByExtremalBbox { axis_index: 2, max: true, tol_m: 1e-6 }
            .required_kind(),
        None,
        "ByExtremalBbox is kind-agnostic (resolution extracts sub-shapes by kind)"
    );
    assert_eq!(
        LeafQuery::ByExtremalCentroid { axis_index: 2, max: true, tol_m: 1e-6 }
            .required_kind(),
        None,
        "ByExtremalCentroid is kind-agnostic"
    );
}

// K1 leaf↔query legal pairings: each new variant constructs over a legal
// kind. ByPerpendicular accepts BOTH Face and Edge (kind-agnostic).
#[test]
fn v2_leaf_legal_kind_pairings_construct_ok() {
    use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};
    // BySurfaceKind over Face.
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::BySurfaceKind(FaceSurfaceKind::Plane),
        )
        .is_ok(),
        "Face + BySurfaceKind must construct"
    );
    // ByCurveKind over Edge.
    assert!(
        SelectorValue::leaf(
            SelectorKind::Edge,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::ByCurveKind(EdgeCurveKind::Line),
        )
        .is_ok(),
        "Edge + ByCurveKind must construct"
    );
    // ByPerpendicular over Face AND Edge (kind-agnostic).
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::ByPerpendicular { axis: [0., 0., 1.], tol_rad: 0.01 },
        )
        .is_ok(),
        "Face + ByPerpendicular must construct"
    );
    assert!(
        SelectorValue::leaf(
            SelectorKind::Edge,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::ByPerpendicular { axis: [0., 0., 1.], tol_rad: 0.01 },
        )
        .is_ok(),
        "Edge + ByPerpendicular must construct"
    );
    // ByExtremal* over Face.
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::ByExtremalBbox { axis_index: 2, max: true, tol_m: 1e-6 },
        )
        .is_ok(),
        "Face + ByExtremalBbox must construct"
    );
    assert!(
        SelectorValue::leaf(
            SelectorKind::Face,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::ByExtremalCentroid { axis_index: 2, max: true, tol_m: 1e-6 },
        )
        .is_ok(),
        "Face + ByExtremalCentroid must construct"
    );
}

// K1 kind-closure: BySurfaceKind on an Edge selector must be rejected.
#[test]
fn v2_leaf_by_surface_kind_rejects_edge() {
    use crate::geometry_id::FaceSurfaceKind;
    let result = SelectorValue::leaf(
        SelectorKind::Edge,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::BySurfaceKind(FaceSurfaceKind::Plane),
    );
    assert_eq!(
        result,
        Err(SelectorError::KindMismatch {
            expected: SelectorKind::Face,
            found: SelectorKind::Edge,
        }),
        "BySurfaceKind requires Face; Edge must be rejected (K1 kind-closure)"
    );
}

// content_hash: identical (kind,variant,fields) leaves compare equal;
// differing fields (axis_index, variant discriminant, FaceSurfaceKind)
// hash unequal.
#[test]
fn v2_leaf_content_hash_deterministic_and_field_sensitive() {
    use crate::geometry_id::FaceSurfaceKind;
    // Identical extremal leaves hash equal.
    let ext_a = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByExtremalBbox { axis_index: 2, max: true, tol_m: 1e-6 },
    )
    .unwrap();
    let ext_b = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByExtremalBbox { axis_index: 2, max: true, tol_m: 1e-6 },
    )
    .unwrap();
    assert_eq!(ext_a, ext_b, "identical ByExtremalBbox leaves must be equal");
    // Different axis_index hashes unequal.
    let ext_x = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByExtremalBbox { axis_index: 0, max: true, tol_m: 1e-6 },
    )
    .unwrap();
    assert_ne!(ext_a, ext_x, "differing axis_index must hash unequal");
    // Bbox vs Centroid (same fields) hash unequal (distinct discriminant).
    let cen = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::ByExtremalCentroid { axis_index: 2, max: true, tol_m: 1e-6 },
    )
    .unwrap();
    assert_ne!(
        ext_a, cen,
        "ByExtremalBbox must hash distinct from ByExtremalCentroid"
    );
    // Different FaceSurfaceKind hashes unequal.
    let plane = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::BySurfaceKind(FaceSurfaceKind::Plane),
    )
    .unwrap();
    let cyl = SelectorValue::leaf(
        SelectorKind::Face,
        ghr("B", 0, [0u8; 32], 1),
        LeafQuery::BySurfaceKind(FaceSurfaceKind::Cylinder),
    )
    .unwrap();
    assert_ne!(plane, cyl, "differing FaceSurfaceKind must hash unequal");
}
