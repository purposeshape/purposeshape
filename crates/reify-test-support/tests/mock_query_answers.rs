//! `MockGeometryKernel` answers each query from the result or failure a test seeded for it.

use reify_ir::{GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, QueryError, Value};
use reify_test_support::mocks::MockGeometryKernel;
use reify_test_support::values::{meters, mm2, mm3, point3};
use reify_test_support::quantities::metres;

// --- per-query-type configuration ---
#[test]
fn mock_with_volume_result_returns_for_volume_query() {
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_volume_result(id, mm3(1000.0));

    let result = kernel.query(&GeometryQuery::Volume(id)).unwrap();
    assert_eq!(result, mm3(1000.0));
}

#[test]
fn mock_with_surface_area_result_returns_for_surface_area_query() {
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_surface_area_result(id, mm2(600.0));

    let result = kernel.query(&GeometryQuery::SurfaceArea(id)).unwrap();
    assert_eq!(result, mm2(600.0));
}

#[test]
fn mock_with_centroid_result_returns_for_centroid_query() {
    let id = GeometryHandleId(1);
    let centroid = point3(0.5, 0.5, 0.5);
    let kernel = MockGeometryKernel::new().with_centroid_result(id, centroid.clone());

    let result = kernel.query(&GeometryQuery::Centroid(id)).unwrap();
    assert_eq!(result, centroid);
}

#[test]
fn mock_with_bbox_result_returns_for_bounding_box_query() {
    let id = GeometryHandleId(1);
    let bbox = Value::List(vec![point3(0.0, 0.0, 0.0), point3(1.0, 1.0, 1.0)]);
    let kernel = MockGeometryKernel::new().with_bbox_result(id, bbox.clone());

    let result = kernel.query(&GeometryQuery::BoundingBox(id)).unwrap();
    assert_eq!(result, bbox);
}

#[test]
fn mock_with_distance_result_returns_for_distance_query() {
    let from = GeometryHandleId(1);
    let to = GeometryHandleId(2);
    let kernel = MockGeometryKernel::new().with_distance_result(from, to, meters(5.0));

    let result = kernel.query(&GeometryQuery::Distance { from, to }).unwrap();
    assert_eq!(result, meters(5.0));
}

#[test]
fn mock_with_inertia_result_returns_for_moment_of_inertia_query() {
    let id = GeometryHandleId(1);
    let axis = [0.0, 0.0, 1.0];
    let kernel = MockGeometryKernel::new().with_inertia_result(id, axis, Value::Real(42.0));

    let result = kernel
        .query(&GeometryQuery::MomentOfInertia { handle: id, axis })
        .unwrap();
    assert_eq!(result, Value::Real(42.0));
}

#[test]
fn mock_per_query_type_differentiates_same_handle() {
    // Configure different values for Volume vs SurfaceArea on the same handle
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new()
        .with_volume_result(id, mm3(1000.0))
        .with_surface_area_result(id, mm2(600.0));

    let vol = kernel.query(&GeometryQuery::Volume(id)).unwrap();
    let area = kernel.query(&GeometryQuery::SurfaceArea(id)).unwrap();
    assert_eq!(vol, mm3(1000.0));
    assert_eq!(area, mm2(600.0));
}

#[test]
fn mock_per_query_type_falls_back_to_generic() {
    // with_query_result (generic) should be used when no typed config exists
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_query_result(id, mm3(500.0));

    let result = kernel.query(&GeometryQuery::Volume(id)).unwrap();
    assert_eq!(result, mm3(500.0));
}

#[test]
fn mock_per_query_type_overrides_generic() {
    // Typed config should take precedence over generic
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new()
        .with_query_result(id, mm3(500.0)) // generic
        .with_volume_result(id, mm3(1000.0)); // typed

    let vol = kernel.query(&GeometryQuery::Volume(id)).unwrap();
    assert_eq!(vol, mm3(1000.0)); // typed wins
}

// Task #6471 step-2: pin the DOCUMENTED precedence of the coarse
// `fail_after_n_dispatches` gate relative to the per-query-type maps.
// Full chain: `typed_query_errors` -> gate -> `typed_queries` ->
// OwnerBody special-case -> generic `queries` fallback.

#[test]
fn mock_fail_after_n_dispatches_overrides_seeded_success() {
    // The gate must fire for a handle past the ceiling even when
    // `with_volume_result` seeded a success for it — `with_*_result`
    // writes to `typed_queries`, which is the ordinary seeding path, so
    // if that shadowed the gate the gate would be near-inert in practice.
    let kernel = MockGeometryKernel::new()
        .with_volume_result(GeometryHandleId(5), Value::Real(1.0))
        .fail_after_n_dispatches(2);

    let result = kernel.query(&GeometryQuery::Volume(GeometryHandleId(5)));
    assert!(
        result.is_err(),
        "handle 5 is past ceiling 2 — the gate must win over the seeded \
         typed_queries success, got {result:?}"
    );
}

#[test]
fn mock_fail_after_n_dispatches_leaves_handles_at_or_below_ceiling_seeded() {
    // Guard against over-correction: the gate must not fail everything.
    // Handles at/below the ceiling keep returning their seeded value.
    let kernel = MockGeometryKernel::new()
        .with_volume_result(GeometryHandleId(1), mm3(1000.0))
        .with_volume_result(GeometryHandleId(2), mm3(2000.0))
        .fail_after_n_dispatches(2);

    let below = kernel
        .query(&GeometryQuery::Volume(GeometryHandleId(1)))
        .expect("handle 1 is below ceiling 2 — seeded success must survive");
    assert_eq!(below, mm3(1000.0));

    let at_ceiling = kernel
        .query(&GeometryQuery::Volume(GeometryHandleId(2)))
        .expect("handle 2 is AT ceiling 2 — seeded success must survive");
    assert_eq!(at_ceiling, mm3(2000.0));
}

#[test]
fn mock_typed_query_error_overrides_fail_after_n_dispatches() {
    // `typed_query_errors` stays the highest-precedence knob: a handle
    // below the ceiling seeded via `with_volume_error` returns that
    // SPECIFIC error, not the gate's generic message. Tests match on the
    // specific diagnostic text, so the coarse gate must not replace it.
    let kernel = MockGeometryKernel::new()
        .with_volume_error(
            GeometryHandleId(1),
            QueryError::QueryFailed("deliberate volume failure".to_string()),
        )
        .fail_after_n_dispatches(2);

    let err = kernel
        .query(&GeometryQuery::Volume(GeometryHandleId(1)))
        .expect_err("with_volume_error must make this handle fail");
    match err {
        QueryError::QueryFailed(msg) => assert_eq!(
            msg, "deliberate volume failure",
            "the specific seeded error must win over the gate's generic message"
        ),
        other => panic!("expected QueryFailed, got {other:?}"),
    }
}

// Task #6471 amendment: `with_centroid_error` / `with_inertia_tensor_error`
// shipped alongside the tested `with_volume_error` with no coverage of
// their own. `with_inertia_tensor_error` in particular bit-keys on the
// density, so a caller whose density is not bits-equal to the queried one
// gets a silent HashMap miss instead of the seeded failure — pin that.

#[test]
fn mock_with_centroid_error_fails_that_handle_and_overrides_seeded_success() {
    let failing = GeometryHandleId(1);
    let ok = GeometryHandleId(2);
    let centroid = Value::String("{\"x\":0,\"y\":0,\"z\":0}".to_string());

    let kernel = MockGeometryKernel::new()
        // Same handle seeded BOTH ways: the error must outrank the success,
        // matching `typed_query_errors`' documented top precedence.
        .with_centroid_result(failing, centroid.clone())
        .with_centroid_error(
            failing,
            QueryError::QueryFailed("deliberate centroid failure".to_string()),
        )
        .with_centroid_result(ok, centroid.clone());

    let err = kernel
        .query(&GeometryQuery::Centroid(failing))
        .expect_err("with_centroid_error must make this handle fail");
    match err {
        QueryError::QueryFailed(msg) => assert_eq!(
            msg, "deliberate centroid failure",
            "the seeded error must win over the same handle's seeded success"
        ),
        other => panic!("expected QueryFailed, got {other:?}"),
    }

    // Scoping: the seeding is per-handle, not global.
    let unaffected = kernel
        .query(&GeometryQuery::Centroid(ok))
        .expect("handle 2 was never seeded to fail");
    assert_eq!(unaffected, centroid);

    // Scoping: it is also per-QUERY-TYPE — a Volume query on the failing
    // handle is untouched by a Centroid error.
    assert!(
        kernel.query(&GeometryQuery::Volume(failing)).is_err(),
        "Volume is unseeded here, so it falls through to the generic \
         \"no mock result\" miss rather than the centroid error"
    );
}

#[test]
fn mock_with_inertia_tensor_error_hits_only_the_bits_matching_density() {
    let id = GeometryHandleId(1);
    let tensor = Value::List(vec![
        Value::List(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(2.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(3.0)]),
    ]);

    let kernel = MockGeometryKernel::new()
        // Success seeded at BOTH densities; failure seeded at 7850.0 only.
        .with_inertia_tensor_result(id, 7850.0, tensor.clone())
        .with_inertia_tensor_result(id, 2700.0, tensor.clone())
        .with_inertia_tensor_error(
            id,
            7850.0,
            QueryError::QueryFailed("deliberate inertia failure".to_string()),
        );

    let err = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: 7850.0,
        })
        .expect_err("bits-equal density must hit the seeded error");
    match err {
        QueryError::QueryFailed(msg) => assert_eq!(msg, "deliberate inertia failure"),
        other => panic!("expected QueryFailed, got {other:?}"),
    }

    // A DIFFERENT density is a different key, so it misses the seeded
    // error entirely and resolves to its own seeded success. This is the
    // silent-miss failure mode a caller hits when the density they seed
    // is not the one the query is issued with.
    let other_density = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: 2700.0,
        })
        .expect("density 2700.0 was never seeded to fail");
    assert_eq!(
        other_density, tensor,
        "the error is keyed on (handle, density_bits) — 2700.0 must not \
         inherit 7850.0's failure"
    );
}

#[test]
fn mock_with_inertia_tensor_error_canonicalizes_signed_zero_density() {
    // Mirrors `mock_with_inertia_tensor_result_canonicalizes_signed_zero_density`:
    // both directions go through `density_bits`, so ±0.0 share one key.
    let id = GeometryHandleId(1);

    // The seeded payloads are matched exactly: a `query` that MISSES the
    // seeded key still errors, via the generic fallback
    // (`no mock result for ...`), so `.is_err()` alone would pass whether
    // or not ±0.0 canonicalize to one key.
    let kernel = MockGeometryKernel::new().with_inertia_tensor_error(
        id,
        -0.0_f64,
        QueryError::QueryFailed("seeded at -0.0".to_string()),
    );
    let err = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: 0.0_f64,
        })
        .expect_err("insert -0.0 / query +0.0 should hit the same key");
    match err {
        QueryError::QueryFailed(msg) => assert_eq!(msg, "seeded at -0.0"),
        other => panic!("expected QueryFailed, got {other:?}"),
    }

    let kernel = MockGeometryKernel::new().with_inertia_tensor_error(
        id,
        0.0_f64,
        QueryError::QueryFailed("seeded at +0.0".to_string()),
    );
    let err = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: -0.0_f64,
        })
        .expect_err("insert +0.0 / query -0.0 should hit the same key");
    match err {
        QueryError::QueryFailed(msg) => assert_eq!(msg, "seeded at +0.0"),
        other => panic!("expected QueryFailed, got {other:?}"),
    }
}

// --- Distance query key symmetry tests (task 430) ---

#[test]
fn distance_query_key_is_symmetric() {
    let from = GeometryHandleId(1);
    let to = GeometryHandleId(2);
    // Configure with (1, 2) but query with (2, 1)
    let kernel = MockGeometryKernel::new().with_distance_result(from, to, meters(5.0));

    let result = kernel
        .query(&GeometryQuery::Distance { from: to, to: from })
        .unwrap();
    assert_eq!(result, meters(5.0));
}

#[test]
fn distance_same_handle_is_identity() {
    let id = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_distance_result(id, id, meters(0.0));

    let result = kernel
        .query(&GeometryQuery::Distance { from: id, to: id })
        .unwrap();
    assert_eq!(result, meters(0.0));
}

#[test]
fn distance_result_symmetric_via_reversed_config() {
    // Configure with higher id first: (3, 1), query with lower id first: (1, 3)
    let kernel = MockGeometryKernel::new().with_distance_result(
        GeometryHandleId(3),
        GeometryHandleId(1),
        meters(7.0),
    );

    let result = kernel
        .query(&GeometryQuery::Distance {
            from: GeometryHandleId(1),
            to: GeometryHandleId(3),
        })
        .unwrap();
    assert_eq!(result, meters(7.0));
}

#[test]
fn mock_unconfigured_handle_query_returns_error() {
    let mut kernel = MockGeometryKernel::new();
    let handle = kernel
        .execute(&GeometryOp::Sphere {
            radius: metres(0.01),
        })
        .unwrap();

    // Query without configuring any result for the handle
    let result = kernel.query(&GeometryQuery::Volume(handle.id));
    match result {
        Err(QueryError::QueryFailed(msg)) => {
            assert!(
                msg.contains(&format!("{:?}", handle.id)),
                "error message should contain handle id, got: {}",
                msg
            );
        }
        other => panic!(
            "expected Err(QueryFailed) for unconfigured handle, got {:?}",
            other
        ),
    }
}

#[test]
fn distance_query_unregistered_pair_returns_error() {
    // Configure distance for pair (1, 2)
    let kernel = MockGeometryKernel::new().with_distance_result(
        GeometryHandleId(1),
        GeometryHandleId(2),
        meters(5.0),
    );

    // Query an unregistered pair (1, 3) — should return Err(QueryFailed)
    let result = kernel.query(&GeometryQuery::Distance {
        from: GeometryHandleId(1),
        to: GeometryHandleId(3),
    });
    match result {
        Err(QueryError::QueryFailed(msg)) => {
            assert!(
                msg.contains(&format!("{:?}", GeometryHandleId(1))),
                "error message should contain handle id, got: {}",
                msg
            );
        }
        other => panic!(
            "expected Err(QueryFailed) for unregistered distance pair, got {:?}",
            other
        ),
    }
}

#[test]
fn mock_with_center_of_mass_result_returns_for_center_of_mass_query() {
    let id = GeometryHandleId(1);
    let expected = Value::String("{\"x\":5,\"y\":0,\"z\":0}".to_string());
    let kernel =
        MockGeometryKernel::new().with_center_of_mass_result(id, 1000.0, expected.clone());
    let result = kernel
        .query(&GeometryQuery::CenterOfMass {
            handle: id,
            density: 1000.0,
        })
        .unwrap();
    assert_eq!(result, expected);
}

#[test]
fn mock_with_inertia_tensor_result_returns_for_inertia_tensor_query() {
    let id = GeometryHandleId(1);
    // Build a diagonal 3×3 tensor as a Value::List of lists.
    let expected = Value::List(vec![
        Value::List(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(2.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(3.0)]),
    ]);
    let kernel =
        MockGeometryKernel::new().with_inertia_tensor_result(id, 7850.0, expected.clone());
    let result = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: 7850.0,
        })
        .unwrap();
    assert_eq!(result, expected);
}

#[test]
fn mock_with_center_of_mass_result_canonicalizes_signed_zero_density() {
    let id = GeometryHandleId(1);
    let expected = Value::String("{\"x\":5,\"y\":0,\"z\":0}".to_string());

    // Insert with -0.0, query with +0.0 — must resolve to the same key.
    let kernel =
        MockGeometryKernel::new().with_center_of_mass_result(id, -0.0_f64, expected.clone());
    let result = kernel
        .query(&GeometryQuery::CenterOfMass {
            handle: id,
            density: 0.0_f64,
        })
        .unwrap();
    assert_eq!(
        result, expected,
        "insert -0.0 / query +0.0 should hit the same key"
    );

    // Insert with +0.0, query with -0.0 — symmetric case.
    let kernel =
        MockGeometryKernel::new().with_center_of_mass_result(id, 0.0_f64, expected.clone());
    let result = kernel
        .query(&GeometryQuery::CenterOfMass {
            handle: id,
            density: -0.0_f64,
        })
        .unwrap();
    assert_eq!(
        result, expected,
        "insert +0.0 / query -0.0 should hit the same key"
    );
}

#[test]
fn mock_with_inertia_tensor_result_canonicalizes_signed_zero_density() {
    let id = GeometryHandleId(1);
    let expected = Value::List(vec![
        Value::List(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(2.0), Value::Real(0.0)]),
        Value::List(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(3.0)]),
    ]);

    // Insert with -0.0, query with +0.0 — must resolve to the same key.
    let kernel =
        MockGeometryKernel::new().with_inertia_tensor_result(id, -0.0_f64, expected.clone());
    let result = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: 0.0_f64,
        })
        .unwrap();
    assert_eq!(
        result, expected,
        "insert -0.0 / query +0.0 should hit the same key"
    );

    // Insert with +0.0, query with -0.0 — symmetric case.
    let kernel =
        MockGeometryKernel::new().with_inertia_tensor_result(id, 0.0_f64, expected.clone());
    let result = kernel
        .query(&GeometryQuery::InertiaTensor {
            handle: id,
            density: -0.0_f64,
        })
        .unwrap();
    assert_eq!(
        result, expected,
        "insert +0.0 / query -0.0 should hit the same key"
    );
}

#[test]
fn mock_with_edge_length_result_returns_for_edge_length_query() {
    let handle = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_edge_length_result(handle, Value::Real(1.5));
    let result = kernel.query(&GeometryQuery::EdgeLength(handle)).unwrap();
    assert_eq!(result, Value::Real(1.5));
}

#[test]
fn mock_with_edge_tangent_result_returns_for_edge_tangent_query() {
    let handle = GeometryHandleId(1);
    let tangent = Value::String("{\"x\":1,\"y\":0,\"z\":0}".into());
    let kernel = MockGeometryKernel::new().with_edge_tangent_result(handle, tangent.clone());
    let result = kernel.query(&GeometryQuery::EdgeTangent(handle)).unwrap();
    assert_eq!(result, tangent);
}

#[test]
fn mock_with_face_normal_result_returns_for_face_normal_query() {
    let handle = GeometryHandleId(1);
    let normal = Value::String("{\"x\":0,\"y\":0,\"z\":1}".into());
    let kernel = MockGeometryKernel::new().with_face_normal_result(handle, normal.clone());
    let result = kernel.query(&GeometryQuery::FaceNormal(handle)).unwrap();
    assert_eq!(result, normal);
}

#[test]
fn mock_with_closest_point_on_shape_result_returns_for_query() {
    let handle = GeometryHandleId(1);
    let payload = Value::String("{\"x\":5,\"y\":0,\"z\":0}".into());
    let kernel = MockGeometryKernel::new().with_closest_point_on_shape_result(
        handle,
        [10.0, 0.0, 0.0],
        payload.clone(),
    );
    let result = kernel
        .query(&GeometryQuery::ClosestPointOnShape {
            handle,
            px: 10.0,
            py: 0.0,
            pz: 0.0,
        })
        .unwrap();
    assert_eq!(result, payload);
}

#[test]
fn mock_with_point_on_shape_result_returns_for_query() {
    let handle = GeometryHandleId(1);
    let kernel = MockGeometryKernel::new().with_point_on_shape_result(
        handle,
        [5.0, 0.0, 0.0],
        reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
        Value::Bool(true),
    );
    let result = kernel
        .query(&GeometryQuery::PointOnShape {
            handle,
            px: 5.0,
            py: 0.0,
            pz: 0.0,
            tolerance: reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M,
        })
        .unwrap();
    assert_eq!(result, Value::Bool(true));
}

#[test]
fn mock_with_surface_angle_result_returns_for_query_with_canonical_face_pair() {
    let face_a = GeometryHandleId(7);
    let face_b = GeometryHandleId(11);
    let kernel = MockGeometryKernel::new().with_surface_angle_result(
        face_a,
        face_b,
        Value::Real(std::f64::consts::FRAC_PI_2),
    );
    // Forward order
    let result = kernel
        .query(&GeometryQuery::SurfaceAngle { face_a, face_b })
        .unwrap();
    assert_eq!(result, Value::Real(std::f64::consts::FRAC_PI_2));
    // Reverse order — must hit the same key thanks to pair canonicalisation.
    let result_rev = kernel
        .query(&GeometryQuery::SurfaceAngle {
            face_a: face_b,
            face_b: face_a,
        })
        .unwrap();
    assert_eq!(
        result_rev,
        Value::Real(std::f64::consts::FRAC_PI_2),
        "SurfaceAngle keys must be face-pair-symmetric"
    );
}
