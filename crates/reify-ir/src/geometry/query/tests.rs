use super::*;

#[test]
fn geometry_query_topology_variants_can_be_constructed_and_matched() {
    let adj = GeometryQuery::AdjacentFaces {
        shape: GeometryHandleId(1),
        face_index: 0,
    };
    match &adj {
        GeometryQuery::AdjacentFaces { shape, face_index } => {
            assert_eq!(*shape, GeometryHandleId(1));
            assert_eq!(*face_index, 0);
        }
        _ => panic!("expected AdjacentFaces variant"),
    }

    let shared = GeometryQuery::SharedEdges {
        shape: GeometryHandleId(1),
        face_a: 0,
        face_b: 1,
    };
    match &shared {
        GeometryQuery::SharedEdges {
            shape,
            face_a,
            face_b,
        } => {
            assert_eq!(*shape, GeometryHandleId(1));
            assert_eq!(*face_a, 0);
            assert_eq!(*face_b, 1);
        }
        _ => panic!("expected SharedEdges variant"),
    }
}

#[test]
fn closest_point_on_shape_variant_is_constructible_and_matchable() {
    // Pin the shape of the new ClosestPointOnShape variant — the eval-side
    // dispatcher (task 2324) builds and reads back exactly these fields.
    let cp = GeometryQuery::ClosestPointOnShape {
        handle: GeometryHandleId(17),
        px: 1.0,
        py: 2.0,
        pz: 3.0,
    };
    match &cp {
        GeometryQuery::ClosestPointOnShape { handle, px, py, pz } => {
            assert_eq!(*handle, GeometryHandleId(17));
            assert_eq!(*px, 1.0);
            assert_eq!(*py, 2.0);
            assert_eq!(*pz, 3.0);
        }
        _ => panic!("expected ClosestPointOnShape variant"),
    }
}

#[test]
fn point_on_shape_variant_is_constructible_and_matchable() {
    // Pin the shape of the new PointOnShape variant — the dispatcher
    // supplies tolerance from `DEFAULT_POINT_ON_SHAPE_TOLERANCE_M`
    // (= OCCT `Precision::Confusion()`, ~1e-7) by default.
    let pos = GeometryQuery::PointOnShape {
        handle: GeometryHandleId(19),
        px: 4.0,
        py: 5.0,
        pz: 6.0,
        tolerance: super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
    };
    match &pos {
        GeometryQuery::PointOnShape {
            handle,
            px,
            py,
            pz,
            tolerance,
        } => {
            assert_eq!(*handle, GeometryHandleId(19));
            assert_eq!(*px, 4.0);
            assert_eq!(*py, 5.0);
            assert_eq!(*pz, 6.0);
            assert_eq!(*tolerance, super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M);
        }
        _ => panic!("expected PointOnShape variant"),
    }
}

/// Pins the §5.2 tolerance-default value invariant for `contains`:
/// `DEFAULT_CONTAINS_TOLERANCE_M` must equal `1e-7` AND equal
/// `DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` (same OCCT `Precision::Confusion()` origin).
///
/// RED until step-4 adds `DEFAULT_CONTAINS_TOLERANCE_M` to this file.
#[test]
fn default_contains_tolerance_m_equals_1e_7_and_matches_point_on_shape_tolerance() {
    assert_eq!(
        super::DEFAULT_CONTAINS_TOLERANCE_M,
        1e-7,
        "DEFAULT_CONTAINS_TOLERANCE_M must be 1e-7 (OCCT Precision::Confusion)"
    );
    assert_eq!(
        super::DEFAULT_CONTAINS_TOLERANCE_M,
        super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
        "DEFAULT_CONTAINS_TOLERANCE_M must equal DEFAULT_POINT_ON_SHAPE_TOLERANCE_M \
         per §5.2 tolerance precedent"
    );
}

/// Pins the §5.4 capability mapping and stable label for the
/// `GeoEquiv` variant (task 3613, KGQ-δ, PRD §5.1 + §5.4).
///
/// RED until step-4 adds the `GeometryQuery::GeoEquiv` variant.
#[test]
fn geo_equiv_variant_has_brep_and_mesh_capability_and_stable_kind_name() {
    let q = GeometryQuery::GeoEquiv {
        left: GeometryHandleId(1),
        right: GeometryHandleId(2),
        tolerance: 1e-7,
    };
    assert_eq!(
        q.capability_kind(),
        QueryCapability::BRepAndMesh,
        "GeoEquiv must map to QueryCapability::BRepAndMesh per PRD §5.4"
    );
    assert_eq!(
        q.kind_name(),
        "GeoEquiv",
        "kind_name() for GeoEquiv must be the stable token \"GeoEquiv\""
    );
}

#[test]
fn surface_angle_variant_is_constructible_and_matchable() {
    // Pin the shape of the new SurfaceAngle variant — kernel returns
    // the unsigned angle in radians ∈ [0, π].
    let sa = GeometryQuery::SurfaceAngle {
        face_a: GeometryHandleId(23),
        face_b: GeometryHandleId(29),
    };
    match &sa {
        GeometryQuery::SurfaceAngle { face_a, face_b } => {
            assert_eq!(*face_a, GeometryHandleId(23));
            assert_eq!(*face_b, GeometryHandleId(29));
        }
        _ => panic!("expected SurfaceAngle variant"),
    }
}

/// RED until step-2 adds `GeometryQuery::CurveCurvatureAt` variant,
/// `kind_name()` arm, and `capability_kind()` arm.
///
/// Pins (a) `kind_name() == "CurveCurvatureAt"` and (b)
/// `capability_kind() == QueryCapability::BRepOnly` per PRD §5.4 (KGQ-μ).
/// World-point at-point form `{handle, px, py, pz}` mirrors FaceNormalAt.
#[test]
fn curve_curvature_at_variant_has_brep_only_capability_and_stable_kind_name() {
    let q = GeometryQuery::CurveCurvatureAt {
        handle: GeometryHandleId(1),
        px: 0.0,
        py: 0.0,
        pz: 0.0,
    };
    assert_eq!(
        q.capability_kind(),
        QueryCapability::BRepOnly,
        "CurveCurvatureAt must map to QueryCapability::BRepOnly per PRD §5.4"
    );
    assert_eq!(
        q.kind_name(),
        "CurveCurvatureAt",
        "kind_name() for CurveCurvatureAt must be the stable token \"CurveCurvatureAt\""
    );
}

/// RED until step-2 adds `GeometryQuery::SurfaceCurvatureAt` variant,
/// `kind_name()` arm, and `capability_kind()` arm.
///
/// Pins (a) `kind_name() == "SurfaceCurvatureAt"` and (b)
/// `capability_kind() == QueryCapability::BRepOnly` per PRD §5.4 (KGQ-μ).
/// Parametric form `{handle, u, v}` mirrors the existing curvature_at(face,u,v).
#[test]
fn surface_curvature_at_variant_has_brep_only_capability_and_stable_kind_name() {
    let q = GeometryQuery::SurfaceCurvatureAt {
        handle: GeometryHandleId(1),
        u: 0.0,
        v: 0.0,
    };
    assert_eq!(
        q.capability_kind(),
        QueryCapability::BRepOnly,
        "SurfaceCurvatureAt must map to QueryCapability::BRepOnly per PRD §5.4"
    );
    assert_eq!(
        q.kind_name(),
        "SurfaceCurvatureAt",
        "kind_name() for SurfaceCurvatureAt must be the stable token \"SurfaceCurvatureAt\""
    );
}

#[test]
fn geometry_query_face_surface_kind_and_edge_curve_kind_variants_exist() {
    // Construct + pattern-match the new GeometryQuery::FaceSurfaceKind variant.
    let face_kind = GeometryQuery::FaceSurfaceKind(GeometryHandleId(17));
    match &face_kind {
        GeometryQuery::FaceSurfaceKind(id) => {
            assert_eq!(*id, GeometryHandleId(17));
        }
        _ => panic!("expected FaceSurfaceKind variant"),
    }

    // Construct + pattern-match the new GeometryQuery::EdgeCurveKind variant.
    let edge_kind = GeometryQuery::EdgeCurveKind(GeometryHandleId(19));
    match &edge_kind {
        GeometryQuery::EdgeCurveKind(id) => {
            assert_eq!(*id, GeometryHandleId(19));
        }
        _ => panic!("expected EdgeCurveKind variant"),
    }
}

#[test]
fn geometry_query_kind_name_returns_stable_token_per_variant() {
    // Every GeometryQuery variant must produce a stable token via kind_name().
    // Tokens are the variant names verbatim — any rename breaks this test
    // visibly (compile-time exhaustiveness + runtime string check).
    let cases: &[(&str, GeometryQuery)] = &[
        ("Volume", GeometryQuery::Volume(GeometryHandleId(1))),
        (
            "SurfaceArea",
            GeometryQuery::SurfaceArea(GeometryHandleId(1)),
        ),
        ("Centroid", GeometryQuery::Centroid(GeometryHandleId(1))),
        (
            "BoundingBox",
            GeometryQuery::BoundingBox(GeometryHandleId(1)),
        ),
        (
            "ConservativeBoundingBox",
            GeometryQuery::ConservativeBoundingBox(GeometryHandleId(1)),
        ),
        (
            "Distance",
            GeometryQuery::Distance {
                from: GeometryHandleId(1),
                to: GeometryHandleId(2),
            },
        ),
        (
            "MomentOfInertia",
            GeometryQuery::MomentOfInertia {
                handle: GeometryHandleId(1),
                axis: [0.0, 0.0, 1.0],
            },
        ),
        (
            "AdjacentFaces",
            GeometryQuery::AdjacentFaces {
                shape: GeometryHandleId(1),
                face_index: 0,
            },
        ),
        (
            "AncestorFacesOfEdge",
            GeometryQuery::AncestorFacesOfEdge {
                shape: GeometryHandleId(1),
                edge_index: 0,
            },
        ),
        (
            "SharedEdges",
            GeometryQuery::SharedEdges {
                shape: GeometryHandleId(1),
                face_a: 0,
                face_b: 1,
            },
        ),
        (
            "IsWatertight",
            GeometryQuery::IsWatertight(GeometryHandleId(1)),
        ),
        ("IsManifold", GeometryQuery::IsManifold(GeometryHandleId(1))),
        (
            "IsOrientable",
            GeometryQuery::IsOrientable(GeometryHandleId(1)),
        ),
        (
            "CenterOfMass",
            GeometryQuery::CenterOfMass {
                handle: GeometryHandleId(1),
                density: 1000.0,
            },
        ),
        (
            "InertiaTensor",
            GeometryQuery::InertiaTensor {
                handle: GeometryHandleId(1),
                density: 1000.0,
            },
        ),
        ("EdgeLength", GeometryQuery::EdgeLength(GeometryHandleId(1))),
        (
            "EdgeTangent",
            GeometryQuery::EdgeTangent(GeometryHandleId(1)),
        ),
        ("FaceNormal", GeometryQuery::FaceNormal(GeometryHandleId(1))),
        (
            "FaceSurfaceKind",
            GeometryQuery::FaceSurfaceKind(GeometryHandleId(1)),
        ),
        (
            "EdgeCurveKind",
            GeometryQuery::EdgeCurveKind(GeometryHandleId(1)),
        ),
        ("OwnerBody", GeometryQuery::OwnerBody(GeometryHandleId(1))),
        (
            "ClosestPointOnShape",
            GeometryQuery::ClosestPointOnShape {
                handle: GeometryHandleId(1),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
        ),
        (
            "PointOnShape",
            GeometryQuery::PointOnShape {
                handle: GeometryHandleId(1),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
                tolerance: super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
            },
        ),
        (
            "Contains",
            GeometryQuery::Contains {
                handle: GeometryHandleId(1),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
                tolerance: super::DEFAULT_CONTAINS_TOLERANCE_M,
            },
        ),
        (
            "GeoEquiv",
            GeometryQuery::GeoEquiv {
                left: GeometryHandleId(1),
                right: GeometryHandleId(2),
                tolerance: 1e-7,
            },
        ),
        (
            "SurfaceAngle",
            GeometryQuery::SurfaceAngle {
                face_a: GeometryHandleId(1),
                face_b: GeometryHandleId(2),
            },
        ),
        (
            "FaceNormalAt",
            GeometryQuery::FaceNormalAt {
                handle: GeometryHandleId(1),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
        ),
        (
            "CurveCurvatureAt",
            GeometryQuery::CurveCurvatureAt {
                handle: GeometryHandleId(1),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
        ),
        (
            "SurfaceCurvatureAt",
            GeometryQuery::SurfaceCurvatureAt {
                handle: GeometryHandleId(1),
                u: 0.0,
                v: 0.0,
            },
        ),
        // θ conformance predicates (#4171): closed/connected/bounded
        (
            "IsClosed",
            GeometryQuery::IsClosed(GeometryHandleId(1)),
        ),
        (
            "IsConnected",
            GeometryQuery::IsConnected(GeometryHandleId(1)),
        ),
        (
            "IsBounded",
            GeometryQuery::IsBounded(GeometryHandleId(1)),
        ),
        (
            "MaxDeviation",
            GeometryQuery::MaxDeviation {
                actual: GeometryHandleId(1),
                nominal: GeometryHandleId(2),
                tolerance: 1e-4,
            },
        ),
        (
            "FaceAnalyticDatum",
            GeometryQuery::FaceAnalyticDatum(GeometryHandleId(1)),
        ),
        (
            "EdgeAnalyticDatum",
            GeometryQuery::EdgeAnalyticDatum(GeometryHandleId(1)),
        ),
        (
            "ShapeLocalTolerance",
            GeometryQuery::ShapeLocalTolerance(GeometryHandleId(1)),
        ),
    ];
    use strum::EnumCount;
    assert_eq!(
        cases.len(),
        GeometryQueryDiscriminants::COUNT,
        "Update `cases` and kind_name() when adding/removing GeometryQuery variants",
    );
    for (expected, q) in cases {
        assert_eq!(
            q.kind_name(),
            *expected,
            "kind_name() mismatch for GeometryQuery::{expected}"
        );
    }
}

/// ζ / contract C4: `MaxDeviation` is repr-gate-classified `BRepOnly` and
/// has the canonical kind label "MaxDeviation".
///
/// RED until step-2 adds the variant.
#[test]
fn max_deviation_query_has_brep_only_capability_and_kind_name() {
    let q = GeometryQuery::MaxDeviation {
        actual: GeometryHandleId(1),
        nominal: GeometryHandleId(2),
        tolerance: 1e-4,
    };
    assert_eq!(
        q.capability_kind(),
        QueryCapability::BRepOnly,
        "MaxDeviation must be BRepOnly: both operands require an exact B-rep (OCCT)"
    );
    assert_eq!(
        q.kind_name(),
        "MaxDeviation",
        "MaxDeviation kind_name must be the canonical string \"MaxDeviation\""
    );
}

/// Verify that the three θ conformance predicates IsClosed/IsConnected/IsBounded
/// map to `QueryCapability::BRepAndMesh` and carry the expected `kind_name()` tokens.
///
/// RED until step-2 (#4171) adds the three `GeometryQuery` variants,
/// `kind_name()` arms, and `capability_kind()` arms.
#[test]
fn is_closed_is_connected_is_bounded_have_brep_and_mesh_capability_and_correct_kind_name() {
    let h = GeometryHandleId(1);

    assert_eq!(
        GeometryQuery::IsClosed(h).capability_kind(),
        QueryCapability::BRepAndMesh,
        "IsClosed must map to QueryCapability::BRepAndMesh"
    );
    assert_eq!(
        GeometryQuery::IsClosed(h).kind_name(),
        "IsClosed",
        "IsClosed kind_name must be \"IsClosed\""
    );

    assert_eq!(
        GeometryQuery::IsConnected(h).capability_kind(),
        QueryCapability::BRepAndMesh,
        "IsConnected must map to QueryCapability::BRepAndMesh"
    );
    assert_eq!(
        GeometryQuery::IsConnected(h).kind_name(),
        "IsConnected",
        "IsConnected kind_name must be \"IsConnected\""
    );

    assert_eq!(
        GeometryQuery::IsBounded(h).capability_kind(),
        QueryCapability::BRepAndMesh,
        "IsBounded must map to QueryCapability::BRepAndMesh"
    );
    assert_eq!(
        GeometryQuery::IsBounded(h).kind_name(),
        "IsBounded",
        "IsBounded kind_name must be \"IsBounded\""
    );
}

#[test]
fn primary_handle_names_the_subject_handle_of_every_variant() {
    // One row per GeometryQuery variant: (query, expected primary handle).
    // Every row has a distinct primary id, and each two-operand row puts a
    // different id on its second operand, so a row that answered with the
    // wrong field cannot pass.
    let h = GeometryHandleId;
    let second = h(9_000);
    let cases: Vec<(GeometryQuery, GeometryHandleId)> = vec![
        (GeometryQuery::Volume(h(1)), h(1)),
        (GeometryQuery::SurfaceArea(h(2)), h(2)),
        (GeometryQuery::Centroid(h(3)), h(3)),
        (GeometryQuery::BoundingBox(h(4)), h(4)),
        (
            GeometryQuery::Distance {
                from: h(5),
                to: second,
            },
            h(5),
        ),
        (
            GeometryQuery::MomentOfInertia {
                handle: h(6),
                axis: [0.0, 0.0, 1.0],
            },
            h(6),
        ),
        (
            GeometryQuery::AdjacentFaces {
                shape: h(7),
                face_index: 0,
            },
            h(7),
        ),
        (
            GeometryQuery::SharedEdges {
                shape: h(8),
                face_a: 0,
                face_b: 1,
            },
            h(8),
        ),
        (GeometryQuery::IsWatertight(h(9)), h(9)),
        (GeometryQuery::IsManifold(h(10)), h(10)),
        (GeometryQuery::IsOrientable(h(11)), h(11)),
        (GeometryQuery::IsClosed(h(12)), h(12)),
        (GeometryQuery::IsConnected(h(13)), h(13)),
        (GeometryQuery::IsBounded(h(14)), h(14)),
        (
            GeometryQuery::CenterOfMass {
                handle: h(15),
                density: 1000.0,
            },
            h(15),
        ),
        (
            GeometryQuery::InertiaTensor {
                handle: h(16),
                density: 1000.0,
            },
            h(16),
        ),
        (GeometryQuery::EdgeLength(h(17)), h(17)),
        (GeometryQuery::EdgeTangent(h(18)), h(18)),
        (GeometryQuery::FaceNormal(h(19)), h(19)),
        (GeometryQuery::FaceSurfaceKind(h(20)), h(20)),
        (GeometryQuery::EdgeCurveKind(h(21)), h(21)),
        (
            GeometryQuery::AncestorFacesOfEdge {
                shape: h(22),
                edge_index: 0,
            },
            h(22),
        ),
        (GeometryQuery::OwnerBody(h(23)), h(23)),
        (
            GeometryQuery::ClosestPointOnShape {
                handle: h(24),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
            h(24),
        ),
        (
            GeometryQuery::PointOnShape {
                handle: h(25),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
                tolerance: super::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
            },
            h(25),
        ),
        (
            GeometryQuery::Contains {
                handle: h(26),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
                tolerance: super::DEFAULT_CONTAINS_TOLERANCE_M,
            },
            h(26),
        ),
        (
            GeometryQuery::GeoEquiv {
                left: h(27),
                right: second,
                tolerance: 1e-7,
            },
            h(27),
        ),
        (
            GeometryQuery::SurfaceAngle {
                face_a: h(28),
                face_b: second,
            },
            h(28),
        ),
        (
            GeometryQuery::FaceNormalAt {
                handle: h(29),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
            h(29),
        ),
        (
            GeometryQuery::CurveCurvatureAt {
                handle: h(30),
                px: 0.0,
                py: 0.0,
                pz: 0.0,
            },
            h(30),
        ),
        (
            GeometryQuery::SurfaceCurvatureAt {
                handle: h(31),
                u: 0.0,
                v: 0.0,
            },
            h(31),
        ),
        (
            GeometryQuery::MaxDeviation {
                actual: h(32),
                nominal: second,
                tolerance: 1e-4,
            },
            h(32),
        ),
        (GeometryQuery::FaceAnalyticDatum(h(33)), h(33)),
        (GeometryQuery::EdgeAnalyticDatum(h(34)), h(34)),
        (GeometryQuery::ShapeLocalTolerance(h(35)), h(35)),
        (GeometryQuery::ConservativeBoundingBox(h(36)), h(36)),
    ];

    let kinds: std::collections::BTreeSet<&str> =
        cases.iter().map(|(q, _)| q.kind_name()).collect();
    assert_eq!(
        kinds.len(),
        cases.len(),
        "each GeometryQuery variant appears exactly once in `cases`",
    );
    use strum::EnumCount;
    assert_eq!(
        cases.len(),
        GeometryQueryDiscriminants::COUNT,
        "add a row to `cases` when adding a GeometryQuery variant",
    );

    for (q, expected) in &cases {
        assert_eq!(
            q.primary_handle(),
            *expected,
            "primary_handle() mismatch for GeometryQuery::{}",
            q.kind_name(),
        );
    }
}
