use std::collections::HashMap;

use super::*;
use crate::geometry_ops::test_support::{identity_transform, transform_of, transform_with_translation};

    // ─────────────────────────────────────────────────────────────────────────
    // Unit tests for `quaternion_from_z_to_axis` (task 3463 amend pass)
    //
    // Covers the four canonical axis directions and the degenerate (-Z) fallback.
    // Each test verifies unit norm AND correct component values.
    // ─────────────────────────────────────────────────────────────────────────

    /// Helper: apply quaternion `(w, qx, qy, qz)` to a pure vector `(vx, vy, vz)`.
    /// Returns the rotated vector `[rx, ry, rz]`.
    ///
    /// Uses the Rodrigues-style formula:
    ///   `v' = v + 2w*(q_vec × v) + 2*(q_vec × (q_vec × v))`
    fn quat_rotate(w: f64, qx: f64, qy: f64, qz: f64, vx: f64, vy: f64, vz: f64) -> [f64; 3] {
        let cx = qy * vz - qz * vy;
        let cy = qz * vx - qx * vz;
        let cz = qx * vy - qy * vx;
        let dx = qy * cz - qz * cy;
        let dy = qz * cx - qx * cz;
        let dz = qx * cy - qy * cx;
        [
            vx + 2.0 * w * cx + 2.0 * dx,
            vy + 2.0 * w * cy + 2.0 * dy,
            vz + 2.0 * w * cz + 2.0 * dz,
        ]
    }

    /// Helper: extract `(w, x, y, z)` from a `Value::Orientation`.
    fn orientation_components(v: reify_ir::Value) -> (f64, f64, f64, f64) {
        match v {
            reify_ir::Value::Orientation { w, x, y, z } => (w, x, y, z),
            other => panic!("expected Value::Orientation, got {other:?}"),
        }
    }

    /// `+Z → +Z`: shortest arc is zero rotation → identity quaternion.
    ///
    /// All arithmetic is exact (w_unnorm = 2.0, len = 2.0, components are
    /// integer multiples of 0.5), so `assert_eq!` with bit-exact comparison
    /// is appropriate here.
    #[test]
    fn quaternion_from_z_to_axis_z_plus_is_identity() {
        let q = super::quaternion_from_z_to_axis(0.0, 0.0, 1.0);
        assert_eq!(
            q,
            reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            },
            "+Z → +Z should yield identity quaternion"
        );
    }

    /// `(0, 0, -1)` is the degenerate case (anti-parallel). The function
    /// falls back to a 180° rotation around +X: `{w:0, x:1, y:0, z:0}`.
    #[test]
    fn quaternion_from_z_to_axis_z_minus_gives_180_around_x() {
        let q = super::quaternion_from_z_to_axis(0.0, 0.0, -1.0);
        assert_eq!(
            q,
            reify_ir::Value::Orientation {
                w: 0.0,
                x: 1.0,
                y: 0.0,
                z: 0.0
            },
            "-Z degenerate case should fall back to 180° around +X"
        );
        // Round-trip: applying the quaternion to (0,0,1) should give (0,0,-1).
        let (w, x, y, z) = orientation_components(q);
        let rotated = quat_rotate(w, x, y, z, 0.0, 0.0, 1.0);
        assert!(
            rotated[0].abs() < 1e-12
                && rotated[1].abs() < 1e-12
                && (rotated[2] + 1.0).abs() < 1e-12,
            "180°/+X applied to +Z should give -Z, got {rotated:?}"
        );
    }

    /// `+X axis`: shortest arc from +Z to +X is 90° around +Y.
    /// `quaternion_from_z_to_axis(1,0,0)` → `{w: 1/√2, x: 0, y: 1/√2, z: 0}`.
    #[test]
    fn quaternion_from_z_to_axis_x_plus_unit_norm_and_round_trip() {
        let q = super::quaternion_from_z_to_axis(1.0, 0.0, 0.0);
        let (w, x, y, z) = orientation_components(q);
        let norm = (w * w + x * x + y * y + z * z).sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-12,
            "+X axis: quaternion should be unit-norm; norm={norm}"
        );
        let sqrt2_inv = std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            (w - sqrt2_inv).abs() < 1e-12,
            "+X axis: w should be 1/√2; got {w}"
        );
        assert!(x.abs() < 1e-12, "+X axis: x should be 0; got {x}");
        assert!(
            (y - sqrt2_inv).abs() < 1e-12,
            "+X axis: y should be 1/√2; got {y}"
        );
        assert!(z.abs() < 1e-12, "+X axis: z should be 0; got {z}");
        // Round-trip: q applied to (0,0,1) should give (1,0,0).
        let rotated = quat_rotate(w, x, y, z, 0.0, 0.0, 1.0);
        assert!(
            (rotated[0] - 1.0).abs() < 1e-12
                && rotated[1].abs() < 1e-12
                && rotated[2].abs() < 1e-12,
            "+X round-trip: expected (1,0,0), got {rotated:?}"
        );
    }

    /// `+Y axis`: shortest arc from +Z to +Y is 90° around -X.
    /// `quaternion_from_z_to_axis(0,1,0)` → `{w: 1/√2, x: -1/√2, y: 0, z: 0}`.
    #[test]
    fn quaternion_from_z_to_axis_y_plus_unit_norm_and_round_trip() {
        let q = super::quaternion_from_z_to_axis(0.0, 1.0, 0.0);
        let (w, x, y, z) = orientation_components(q);
        let norm = (w * w + x * x + y * y + z * z).sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-12,
            "+Y axis: quaternion should be unit-norm; norm={norm}"
        );
        let sqrt2_inv = std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            (w - sqrt2_inv).abs() < 1e-12,
            "+Y axis: w should be 1/√2; got {w}"
        );
        assert!(
            (x + sqrt2_inv).abs() < 1e-12,
            "+Y axis: x should be -1/√2; got {x}"
        );
        assert!(y.abs() < 1e-12, "+Y axis: y should be 0; got {y}");
        assert!(z.abs() < 1e-12, "+Y axis: z should be 0; got {z}");
        // Round-trip: q applied to (0,0,1) should give (0,1,0).
        let rotated = quat_rotate(w, x, y, z, 0.0, 0.0, 1.0);
        assert!(
            rotated[0].abs() < 1e-12
                && (rotated[1] - 1.0).abs() < 1e-12
                && rotated[2].abs() < 1e-12,
            "+Y round-trip: expected (0,1,0), got {rotated:?}"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // FrameSubShapeKind::from_selector_kind conversion contract
    //
    // These tests pin the Face→Some(Face), Edge→Some(Edge), Point→None contract
    // for the narrowed enum that eliminates `unreachable!()` arms in the
    // kernel-aware dispatch path.  Face and Edge are the only sub-shape kinds
    // that reach `construct_frame_from_kernel`; Point is filtered to `None` so
    // the dispatcher's `?` early-returns without ever reaching kernel queries.
    // ─────────────────────────────────────────────────────────────────────────

    /// Pins the full `FrameSubShapeKind::from_selector_kind` conversion contract:
    /// - `Face`  → `Some(Face)` — kernel path handles @face via FaceNormal query
    /// - `Edge`  → `Some(Edge)` — kernel path handles @edge via EdgeTangent query
    /// - `Point` → `None`       — @point is resolved by Layer-1; `?` propagates
    ///   None without ever reaching kernel dispatch
    #[test]
    fn frame_sub_shape_kind_from_selector_kind_contract() {
        assert_eq!(
            super::FrameSubShapeKind::from_selector_kind(&reify_ir::SelectorKind::Face),
            Some(super::FrameSubShapeKind::Face),
            "SelectorKind::Face should convert to Some(FrameSubShapeKind::Face)"
        );
        assert_eq!(
            super::FrameSubShapeKind::from_selector_kind(&reify_ir::SelectorKind::Edge),
            Some(super::FrameSubShapeKind::Edge),
            "SelectorKind::Edge should convert to Some(FrameSubShapeKind::Edge)"
        );
        assert!(
            super::FrameSubShapeKind::from_selector_kind(&reify_ir::SelectorKind::Point).is_none(),
            "SelectorKind::Point should convert to None — point selectors are \
             handled by Layer-1 eval_expr and must not reach kernel dispatch"
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // construct_frame_from_kernel with narrowed FrameSubShapeKind signature
    //
    // These tests exercise the two match arms inside construct_frame_from_kernel
    // directly, locking the Face↔FaceNormal and Edge↔EdgeTangent dispatch.
    // They are RED until step 4 changes the function signature from
    // `selector_kind: &SelectorKind` to `sub_shape_kind: FrameSubShapeKind`.
    // ─────────────────────────────────────────────────────────────────────────

    /// `construct_frame_from_kernel` with `FrameSubShapeKind::Face` must query
    /// `GeometryQuery::FaceNormal` for the basis and return a `Value::Frame`
    /// whose origin is the centroid and whose basis is the identity quaternion
    /// when the face normal is +Z (the CAD standard orientation for a top cap).
    ///
    /// Pins the Face↔FaceNormal dispatch: the Face arm must use FaceNormal, not
    /// EdgeTangent.  With centroid (0, 0, 0.01) and normal (0, 0, 1) (both +Z),
    /// `quaternion_from_z_to_axis(0, 0, 1)` produces the identity quaternion
    /// (w=1, x=0, y=0, z=0) — exact IEEE 754.
    #[test]
    fn construct_frame_from_kernel_face_returns_frame_from_centroid_and_face_normal() {
        use reify_test_support::mocks::MockGeometryKernel;

        let target = reify_ir::GeometryHandleId(10);
        let centroid_json = reify_ir::Value::String(r#"{"x":0.0,"y":0.0,"z":0.01}"#.to_string());
        let normal_json = reify_ir::Value::String(r#"{"x":0.0,"y":0.0,"z":1.0}"#.to_string());
        let mut kernel = MockGeometryKernel::new()
            .with_centroid_result(target, centroid_json)
            .with_face_normal_result(target, normal_json);
        let mut diagnostics = Vec::new();

        let result = super::construct_frame_from_kernel(
            target,
            super::FrameSubShapeKind::Face,
            &mut kernel,
            &mut diagnostics,
        );

        let Some(reify_ir::Value::Frame {
            ref origin,
            ref basis,
        }) = result
        else {
            panic!(
                "construct_frame_from_kernel(Face) should return Some(Value::Frame {{ .. }}); got {:?}",
                result
            );
        };
        assert_eq!(
            **origin,
            reify_ir::Value::Point(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.01),
            ]),
            "Face: origin should be centroid (0m, 0m, 0.01m)"
        );
        assert_eq!(
            **basis,
            reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            },
            "Face: basis should be identity (FaceNormal +Z → +Z = zero rotation)"
        );
        assert!(
            diagnostics.is_empty(),
            "Face: no diagnostics expected on clean kernel results; got {:?}",
            diagnostics
        );
    }

    /// `construct_frame_from_kernel` with `FrameSubShapeKind::Edge` must query
    /// `GeometryQuery::EdgeTangent` for the basis and return a `Value::Frame`
    /// whose origin is the centroid and whose basis is the identity quaternion
    /// when the edge tangent is +Z.
    ///
    /// Pins the Edge↔EdgeTangent dispatch: the Edge arm must use EdgeTangent,
    /// not FaceNormal.  With centroid (0, 0, 0.005) and tangent (0, 0, 1),
    /// `quaternion_from_z_to_axis(0, 0, 1)` produces identity — exact IEEE 754.
    #[test]
    fn construct_frame_from_kernel_edge_returns_frame_from_centroid_and_edge_tangent() {
        use reify_test_support::mocks::MockGeometryKernel;

        let target = reify_ir::GeometryHandleId(20);
        let centroid_json = reify_ir::Value::String(r#"{"x":0.0,"y":0.0,"z":0.005}"#.to_string());
        let tangent_json = reify_ir::Value::String(r#"{"x":0.0,"y":0.0,"z":1.0}"#.to_string());
        let mut kernel = MockGeometryKernel::new()
            .with_centroid_result(target, centroid_json)
            .with_edge_tangent_result(target, tangent_json);
        let mut diagnostics = Vec::new();

        let result = super::construct_frame_from_kernel(
            target,
            super::FrameSubShapeKind::Edge,
            &mut kernel,
            &mut diagnostics,
        );

        let Some(reify_ir::Value::Frame {
            ref origin,
            ref basis,
        }) = result
        else {
            panic!(
                "construct_frame_from_kernel(Edge) should return Some(Value::Frame {{ .. }}); got {:?}",
                result
            );
        };
        assert_eq!(
            **origin,
            reify_ir::Value::Point(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.005),
            ]),
            "Edge: origin should be centroid (0m, 0m, 0.005m)"
        );
        assert_eq!(
            **basis,
            reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            },
            "Edge: basis should be identity (EdgeTangent +Z → +Z = zero rotation)"
        );
        assert!(
            diagnostics.is_empty(),
            "Edge: no diagnostics expected on clean kernel results; got {:?}",
            diagnostics
        );
    }

    // -------------------------------------------------------------------------
    // eval_sub_pose tests (T4: sub placement pose evaluation)
    // -------------------------------------------------------------------------

    /// `eval_sub_pose(None, ...)` must return an identity child→parent Transform
    /// (Orientation(1,0,0,0) rotation; Vector[length(0), length(0), length(0)] translation)
    /// and push no diagnostics.
    ///
    /// RED: fails to compile until `eval_sub_pose` is defined (step-2).
    #[test]
    fn eval_sub_pose_none_returns_identity_transform() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            None,
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );

        assert!(
            diagnostics.is_empty(),
            "None pose must not push any diagnostics; got: {:?}",
            diagnostics
        );

        match result {
            reify_ir::Value::Transform {
                rotation,
                translation,
            } => {
                assert_eq!(
                    *rotation,
                    reify_ir::Value::Orientation {
                        w: 1.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0
                    },
                    "identity rotation must be Orientation(1,0,0,0); got {:?}",
                    rotation
                );
                match *translation {
                    reify_ir::Value::Vector(ref components) => {
                        assert_eq!(
                            components.len(),
                            3,
                            "identity translation must have 3 components; got {}",
                            components.len()
                        );
                        for (i, c) in components.iter().enumerate() {
                            assert_eq!(
                                c,
                                &reify_ir::Value::length(0.0),
                                "identity translation component {} must be length(0.0); got {:?}",
                                i,
                                c
                            );
                        }
                    }
                    ref other => panic!("identity translation must be a Vector; got {:?}", other),
                }
            }
            other => panic!("expected Value::Transform for None pose; got {:?}", other),
        }
    }

    /// `eval_sub_pose(Some(&transform_expr), ...)` must return the Transform unchanged
    /// (passthrough) and push no diagnostics.
    ///
    /// Pins the step-3/4 contract: a pose that is already a Transform is not altered.
    #[test]
    fn eval_sub_pose_transform_passthrough() {
        let s = std::f64::consts::FRAC_1_SQRT_2; // 90° about Z: (s, 0, 0, s)
        let input_transform = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: s,
                x: 0.0,
                y: 0.0,
                z: s,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(10.0),
                reify_ir::Value::length(20.0),
                reify_ir::Value::length(30.0),
            ])),
        };
        let expr = reify_ir::CompiledExpr::literal(
            input_transform.clone(),
            reify_core::Type::transform(3),
        );

        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );

        assert!(
            diagnostics.is_empty(),
            "Transform passthrough must not push diagnostics; got: {:?}",
            diagnostics
        );
        assert_eq!(
            result, input_transform,
            "Transform passthrough must return the input unchanged"
        );
    }

    /// `eval_sub_pose` with a `Frame { origin: Point([1m, 2m, 3m]), basis: 90°Z }` must
    /// lower to `Transform { rotation: 90°Z, translation: Vector([1m, 2m, 3m]) }`.
    ///
    /// This is the PRD §11 Q1 convention-pinning numeric test (step-5/6).
    /// Derivation: Transform{Q,t} maps child-local p to parent Q·p + t.
    /// Carrying identity frame onto Frame{o, R} forces t = o and Q = R.
    #[test]
    fn eval_sub_pose_frame_lowers_to_transform_convention() {
        let s = std::f64::consts::FRAC_1_SQRT_2; // 90° about Z
        let input_frame = reify_ir::Value::Frame {
            origin: Box::new(reify_ir::Value::Point(vec![
                reify_ir::Value::length(1.0),
                reify_ir::Value::length(2.0),
                reify_ir::Value::length(3.0),
            ])),
            basis: Box::new(reify_ir::Value::Orientation {
                w: s,
                x: 0.0,
                y: 0.0,
                z: s,
            }),
        };
        let expr = reify_ir::CompiledExpr::literal(input_frame, reify_core::Type::frame(3));

        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );

        assert!(
            diagnostics.is_empty(),
            "Frame lowering must not push diagnostics; got: {:?}",
            diagnostics
        );

        match result {
            reify_ir::Value::Transform {
                rotation,
                translation,
            } => {
                // Convention: rotation == Frame.basis (exact copy, no normalization)
                assert_eq!(
                    *rotation,
                    reify_ir::Value::Orientation {
                        w: s,
                        x: 0.0,
                        y: 0.0,
                        z: s
                    },
                    "lowered rotation must equal Frame basis; got {:?}",
                    rotation
                );
                // Convention: translation == Frame.origin components as Vector
                match *translation {
                    reify_ir::Value::Vector(ref components) => {
                        assert_eq!(components.len(), 3);
                        assert_eq!(components[0], reify_ir::Value::length(1.0));
                        assert_eq!(components[1], reify_ir::Value::length(2.0));
                        assert_eq!(components[2], reify_ir::Value::length(3.0));
                    }
                    ref other => panic!("lowered translation must be a Vector; got {:?}", other),
                }
            }
            other => panic!(
                "expected Value::Transform after Frame lowering; got {:?}",
                other
            ),
        }
    }

    /// `eval_sub_pose(Some(&non_pose_expr), ...)` must return `Value::Undef` and
    /// push exactly one `Diagnostic::error`.
    ///
    /// T4 owns pose type-validation (T2 deferred it). Pins the step-7/8 contract.
    #[test]
    fn eval_sub_pose_non_pose_value_returns_undef_with_diagnostic() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Real(5.0),
            reify_core::Type::dimensionless_scalar(),
        );

        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );

        assert!(
            result.is_undef(),
            "non-pose value must return Value::Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "non-pose value must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error severity; got {:?}",
            diagnostics[0].severity
        );
    }

    // -------------------------------------------------------------------------
    // Frame validation branch tests (Suggestion 1: test_coverage)
    // Each of the four Frame-specific guard clauses must individually produce
    // exactly one Diagnostic::error and return Value::Undef.
    // -------------------------------------------------------------------------

    /// Helper: a valid unit Orientation (identity).
    fn identity_orientation() -> reify_ir::Value {
        reify_ir::Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    /// Helper: a valid 3-component LENGTH Point.
    fn valid_origin() -> reify_ir::Value {
        reify_ir::Value::Point(vec![
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
        ])
    }

    /// Frame origin is not a `Value::Point` at all (e.g. a bare `Value::Real`).
    /// The first guard in the Frame arm must fire.
    #[test]
    fn eval_sub_pose_frame_non_point_origin_errors() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Frame {
                origin: Box::new(reify_ir::Value::Real(1.0)),
                basis: Box::new(identity_orientation()),
            },
            reify_core::Type::frame(3),
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "non-Point origin must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "non-Point origin must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    /// Frame origin is a `Value::Point` but with only 2 components (not 3).
    /// The component-count guard must fire.
    #[test]
    fn eval_sub_pose_frame_origin_two_components_errors() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Frame {
                origin: Box::new(reify_ir::Value::Point(vec![
                    reify_ir::Value::length(1.0),
                    reify_ir::Value::length(2.0),
                    // missing third component
                ])),
                basis: Box::new(identity_orientation()),
            },
            reify_core::Type::frame(3),
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "2-component origin must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "2-component origin must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    /// Frame origin has a component with ANGLE dimension instead of LENGTH.
    /// The dimension guard must fire.
    #[test]
    fn eval_sub_pose_frame_origin_non_length_dimension_errors() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Frame {
                origin: Box::new(reify_ir::Value::Point(vec![
                    // First component is ANGLE-dimensioned — invalid for a Point origin
                    reify_ir::Value::Scalar {
                        si_value: 1.0,
                        dimension: reify_core::DimensionVector::ANGLE,
                    },
                    reify_ir::Value::length(2.0),
                    reify_ir::Value::length(3.0),
                ])),
                basis: Box::new(identity_orientation()),
            },
            reify_core::Type::frame(3),
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "non-LENGTH origin component must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "non-LENGTH origin must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    /// Frame origin has a non-finite (NaN) coordinate.
    /// The `si_value.is_finite()` guard must fire.
    #[test]
    fn eval_sub_pose_frame_origin_nan_coordinate_errors() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Frame {
                origin: Box::new(reify_ir::Value::Point(vec![
                    reify_ir::Value::Scalar {
                        si_value: f64::NAN,
                        dimension: reify_core::DimensionVector::LENGTH,
                    },
                    reify_ir::Value::length(2.0),
                    reify_ir::Value::length(3.0),
                ])),
                basis: Box::new(identity_orientation()),
            },
            reify_core::Type::frame(3),
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "NaN coordinate must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "NaN coordinate must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    /// Frame basis is not a `Value::Orientation` (e.g. a bare `Value::Real`).
    /// The basis-variant guard must fire.
    #[test]
    fn eval_sub_pose_frame_non_orientation_basis_errors() {
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Frame {
                origin: Box::new(valid_origin()),
                basis: Box::new(reify_ir::Value::Real(1.0)),
            },
            reify_core::Type::frame(3),
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "non-Orientation basis must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "non-Orientation basis must push exactly one diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    // -------------------------------------------------------------------------
    // Undef behavior test (Suggestion 3: robustness — pins the chosen behavior)
    // -------------------------------------------------------------------------

    /// A pose expression that evaluates to `Value::Undef` (simulating an upstream
    /// evaluation failure) must produce exactly one `Diagnostic::error`.
    ///
    /// This pins the intentional design choice: we emit a call-site error even when
    /// the expression already produced Undef, giving the consumer a placement-site
    /// anchor in addition to whatever upstream diagnostic the expression emitted.
    /// See the comment in the `_` catch-all arm of `eval_sub_pose` for the rationale.
    #[test]
    fn eval_sub_pose_undef_expr_returns_undef_with_diagnostic() {
        // Build an expression that evaluates to Value::Undef directly.
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Undef,
            reify_core::Type::dimensionless_scalar(), // type doesn't matter; the value is Undef
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::eval_sub_pose(
            Some(&expr),
            &OpEnv::new(&ValueMap::new(), &[], &HashMap::new()),
            &mut diagnostics,
        );
        assert!(
            result.is_undef(),
            "Undef-evaluating pose must return Undef; got {:?}",
            result
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "Undef pose must push exactly one call-site diagnostic; got {} diags: {:?}",
            diagnostics.len(),
            diagnostics
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "call-site diagnostic must be Error; got {:?}",
            diagnostics[0].severity
        );
    }

    #[test]
    fn decompose_transform_to_arrays_extracts_quat_and_si_translation() {
        let v = transform_of([0.5, 0.5, 0.5, 0.5], [0.03, -0.01, 0.2]);
        let (q, t) = decompose_transform_to_arrays(&v).expect("valid Transform must decompose");
        assert_eq!(q, [0.5, 0.5, 0.5, 0.5], "quaternion [w,x,y,z]");
        assert_eq!(t, [0.03, -0.01, 0.2], "translation in SI metres");
    }

    #[test]
    fn decompose_transform_to_arrays_rejects_non_transform() {
        assert!(decompose_transform_to_arrays(&reify_ir::Value::Real(1.0)).is_none());
        assert!(decompose_transform_to_arrays(&reify_ir::Value::Undef).is_none());
    }

    #[test]
    fn decompose_transform_to_arrays_rejects_non_orientation_rotation() {
        // rotation is a Vector, not an Orientation → reject.
        let v = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::Real(1.0),
                reify_ir::Value::Real(0.0),
                reify_ir::Value::Real(0.0),
                reify_ir::Value::Real(0.0),
            ])),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ])),
        };
        assert!(decompose_transform_to_arrays(&v).is_none());
    }

    #[test]
    fn decompose_transform_to_arrays_rejects_wrong_length_translation() {
        let v = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ])),
        };
        assert!(decompose_transform_to_arrays(&v).is_none());
    }

    #[test]
    fn decompose_transform_to_arrays_rejects_mixed_dimension_translation() {
        // one ANGLE component among LENGTHs → reject (mixed dimensions).
        let v = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::angle(0.0),
                reify_ir::Value::length(0.0),
            ])),
        };
        assert!(decompose_transform_to_arrays(&v).is_none());
    }

    /// ζ/5747: the QUIET wrapper's silence, PINNED rather than assumed.
    ///
    /// `decompose_transform_to_arrays` is now a thin `Option` wrapper over the
    /// gated `accept_transform_to_arrays`, so a `Scalar{DIMENSIONLESS}`
    /// translation is REJECTED where pre-ζ it decoded. What must not change is
    /// that the rejection is SILENT: its two remaining callers
    /// (`interferes` / `min_clearance`'s `world_transform`, `walk_templates`'
    /// `composed_world`) treat `None` as "use the raw handle" and their
    /// transforms are LENGTH by construction, so a diagnostic there would
    /// double-report the pose producer's own failure.
    #[test]
    fn decompose_transform_to_arrays_rejects_dimensionless_translation_quietly() {
        let v = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::Scalar {
                    si_value: 5.0,
                    dimension: reify_core::DimensionVector::DIMENSIONLESS,
                },
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ])),
        };
        assert!(
            decompose_transform_to_arrays(&v).is_none(),
            "a dimensionless translation component must no longer decode (ζ/R8)"
        );

        // And the same value through the LOUD entry point DOES speak, which is
        // what proves the silence above is the wrapper's policy and not a gate
        // that quietly failed to fire.
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let err = super::accept_transform_to_arrays(
            &v,
            "apply_transform",
            &|_| "shape".to_string(),
            &mut diagnostics,
        )
        .expect_err("the loud route must reject a dimensionless translation");
        assert!(
            err.contains("translation.x"),
            "the loud Err must name the offending coordinate; got: {err:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "the loud route must push exactly one diagnostic; got: {diagnostics:?}"
        );
        assert_eq!(
            diagnostics[0].code,
            Some(reify_core::DiagnosticCode::DimensionedArgRejected),
            "{:?}",
            diagnostics[0]
        );
    }

    // ── decode_orientation_to_axis_angle unit tests (task γ, #4166) ─────────

    /// Identity quaternion → canonical no-op: axis [1,0,0], angle 0.0.
    /// The kernel rejects zero-length axes, so [1,0,0]/0 is required — not [0,0,0].
    #[test]
    fn decode_orientation_to_axis_angle_identity() {
        let v = reify_ir::Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
        let (axis, angle) = decode_orientation_to_axis_angle(&v)
            .expect("identity orientation must decode");
        assert_eq!(axis, [1.0, 0.0, 0.0], "identity → canonical axis [1,0,0]");
        assert_eq!(angle, 0.0, "identity → angle 0.0");
    }

    /// 90° about Z: Orientation{w=cos(π/4), x=0, y=0, z=sin(π/4)}.
    /// axis ≈ [0,0,1] within 1e-12, angle ≈ π/2 within 1e-12 (exact via 2·atan2).
    #[test]
    fn decode_orientation_to_axis_angle_90_deg_z() {
        let half = std::f64::consts::FRAC_PI_4;
        let v = reify_ir::Value::Orientation {
            w: half.cos(),
            x: 0.0,
            y: 0.0,
            z: half.sin(),
        };
        let (axis, angle) = decode_orientation_to_axis_angle(&v)
            .expect("90° Z orientation must decode");
        assert!((axis[0]).abs() < 1e-12, "axis[0] should be 0, got {}", axis[0]);
        assert!((axis[1]).abs() < 1e-12, "axis[1] should be 0, got {}", axis[1]);
        assert!((axis[2] - 1.0).abs() < 1e-12, "axis[2] should be 1, got {}", axis[2]);
        assert!(
            (angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
            "angle should be π/2, got {}",
            angle
        );
    }

    /// 180° about X: Orientation{w=0, x=1, y=0, z=0}.
    /// axis ≈ [1,0,0] within 1e-12, angle ≈ π within 1e-12.
    #[test]
    fn decode_orientation_to_axis_angle_180_deg_x() {
        let v = reify_ir::Value::Orientation { w: 0.0, x: 1.0, y: 0.0, z: 0.0 };
        let (axis, angle) = decode_orientation_to_axis_angle(&v)
            .expect("180° X orientation must decode");
        assert!((axis[0] - 1.0).abs() < 1e-12, "axis[0] should be 1, got {}", axis[0]);
        assert!((axis[1]).abs() < 1e-12, "axis[1] should be 0, got {}", axis[1]);
        assert!((axis[2]).abs() < 1e-12, "axis[2] should be 0, got {}", axis[2]);
        assert!(
            (angle - std::f64::consts::PI).abs() < 1e-12,
            "angle should be π, got {}",
            angle
        );
    }

    /// Non-Orientation value → None.
    #[test]
    fn decode_orientation_to_axis_angle_rejects_non_orientation() {
        assert!(decode_orientation_to_axis_angle(&reify_ir::Value::Real(5.0)).is_none());
        assert!(decode_orientation_to_axis_angle(&reify_ir::Value::Undef).is_none());
    }

    /// Non-finite quaternion → None.
    #[test]
    fn decode_orientation_to_axis_angle_rejects_non_finite() {
        let v = reify_ir::Value::Orientation {
            w: f64::NAN,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert!(decode_orientation_to_axis_angle(&v).is_none());
    }

    /// Parity guard: `decode_orientation_to_axis_angle` must agree bit-for-bit
    /// with `reify_stdlib::eval_builtin("orient_to_axis_angle", …)` for a spread
    /// of orientations.  Both copies use the same formula (v_norm, 2·atan2,
    /// identity→[1,0,0]/0); this test catches divergence if one is updated
    /// (different EPS, sign convention, or formula change) without the other.
    ///
    /// Rationale: `decode_orientation_to_axis_angle` is a local duplicate of the
    /// stdlib math (documented in the function's doc comment) because
    /// `orient_to_axis_angle` is `pub(crate)` and returns `Value::Map`.  The
    /// duplication is justified, but a parity CI guard is the safety net.
    #[test]
    fn decode_orientation_to_axis_angle_parity_with_stdlib() {
        // Helper: extract (axis, angle_rad) from the Value::Map that
        // orient_to_axis_angle returns.  Mirrors the pub(crate) axis_angle_extract
        // in reify-stdlib/src/orientation.rs without importing it.
        fn extract(v: &reify_ir::Value) -> ([f64; 3], f64) {
            let m = match v {
                reify_ir::Value::Map(m) => m,
                other => panic!("expected Map from orient_to_axis_angle, got {:?}", other),
            };
            let axis_v = m
                .get(&reify_ir::Value::String("axis".to_string()))
                .unwrap_or_else(|| panic!("Map missing 'axis' key"));
            let angle_si = m
                .get(&reify_ir::Value::String("angle".to_string()))
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| panic!("Map missing / non-numeric 'angle' key"));
            let axis = match axis_v {
                reify_ir::Value::Direction(u) => u.components(),
                other => panic!("'axis' is not a Direction, got {:?}", other),
            };
            (axis, angle_si)
        }

        let cases: &[reify_ir::Value] = &[
            // identity
            reify_ir::Value::Orientation { w: 1.0, x: 0.0, y: 0.0, z: 0.0 },
            // 90° about Z (half-angle = π/4)
            reify_ir::Value::Orientation {
                w: std::f64::consts::FRAC_PI_4.cos(),
                x: 0.0,
                y: 0.0,
                z: std::f64::consts::FRAC_PI_4.sin(),
            },
            // 180° about X (w=0 boundary)
            reify_ir::Value::Orientation { w: 0.0, x: 1.0, y: 0.0, z: 0.0 },
            // 45° about Y (half-angle = π/8)
            reify_ir::Value::Orientation {
                w: std::f64::consts::FRAC_PI_8.cos(),
                x: 0.0,
                y: std::f64::consts::FRAC_PI_8.sin(),
                z: 0.0,
            },
            // near-identity (|v| just above EPS): should NOT hit identity branch
            reify_ir::Value::Orientation {
                w: (1.0_f64 - 1e-24_f64).sqrt(),
                x: 1e-12 * 1.01,
                y: 0.0,
                z: 0.0,
            },
        ];

        for (i, q) in cases.iter().enumerate() {
            let stdlib_map = reify_stdlib::eval_builtin("orient_to_axis_angle", std::slice::from_ref(q));
            let (ref_axis, ref_angle) = extract(&stdlib_map);
            let (our_axis, our_angle) = decode_orientation_to_axis_angle(q)
                .unwrap_or_else(|| panic!("case {i}: decode returned None for {:?}", q));
            assert_eq!(
                our_axis, ref_axis,
                "case {i}: axis mismatch: decode={our_axis:?} stdlib={ref_axis:?}"
            );
            assert_eq!(
                our_angle, ref_angle,
                "case {i}: angle mismatch: decode={our_angle} stdlib={ref_angle}"
            );
        }
    }

    // ── task 6099: pose-composition failure classifier ───────────────────────
    //
    // `transform_compose` returns a bare `Value::Undef` whenever its two
    // operands' translation dimensions disagree (`compose_transforms`' dimension
    // gate in reify-stdlib), and `eval_builtin` has no diagnostic channel — so a
    // dimensionless `at` pose silently poisoned the composed world transform and
    // the sub built at the origin. `diagnose_pose_composition_failure` is the
    // pure classifier that turns that silent `Undef` into a build-failing
    // `Severity::Error` naming the sub and both dimensions.

    /// A `Value::Transform` whose translation is a bare DIMENSIONLESS
    /// `Vector[Real, Real, Real]` — exactly what `transform3(orient_identity(),
    /// vec3(5.0, 0.0, 0.0))` evaluates to (`transform3` performs no dimension
    /// validation, so this is a legal value, not a malformed one).
    fn dimensionless_transform_of(q: [f64; 4], t: [f64; 3]) -> reify_ir::Value {
        reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: q[0],
                x: q[1],
                y: q[2],
                z: q[3],
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::Real(t[0]),
                reify_ir::Value::Real(t[1]),
                reify_ir::Value::Real(t[2]),
            ])),
        }
    }

    #[test]
    fn pose_composition_dimensionless_translation_is_diagnosed() {
        let parent = identity_transform();
        let pose = dimensionless_transform_of([1.0, 0.0, 0.0, 0.0], [5.0, 0.0, 0.0]);

        // Keep the fixture honest: assert the composition really does collapse to
        // `Undef` today rather than hardcoding the expected failure.
        let child = compose_pose_chain(&[parent.clone(), pose.clone()]);
        assert_eq!(
            child,
            reify_ir::Value::Undef,
            "LENGTH identity composed with a dimensionless pose must yield Undef"
        );

        let d = diagnose_pose_composition_failure(&parent, &pose, &child, "Asm", "widget")
            .expect("a dimensionless sub-pose must be diagnosed, never silently dropped");
        assert_eq!(
            d.severity,
            reify_core::Severity::Error,
            "the diagnostic must fail the build (reify-cli's build_is_success gates on Error)"
        );
        let msg = d.message.to_lowercase();
        assert!(
            msg.contains("widget"),
            "message must name the offending sub: {}",
            d.message
        );
        assert!(
            msg.contains("asm"),
            "message must name the enclosing structure: {}",
            d.message
        );
        assert!(
            msg.contains("dimensionless"),
            "message must name the offending dimension: {}",
            d.message
        );
        assert!(
            msg.contains("length"),
            "message must name the expected (parent) dimension: {}",
            d.message
        );
    }

    #[test]
    fn pose_composition_matching_length_dimensions_is_not_diagnosed() {
        let parent = identity_transform();
        let pose = transform_of([1.0, 0.0, 0.0, 0.0], [0.005, 0.0, 0.0]);
        let child = compose_pose_chain(&[parent.clone(), pose.clone()]);
        assert_ne!(
            child,
            reify_ir::Value::Undef,
            "an all-LENGTH chain must compose successfully"
        );
        assert!(
            diagnose_pose_composition_failure(&parent, &pose, &child, "Asm", "widget").is_none(),
            "the happy path must stay silent"
        );
    }

    // ── task 6099: origination guards (fire exactly once per authoring mistake) ─
    //
    // An `Undef` `child_world` is written back as the NEXT level's
    // `composed_world`, and `transform_compose` returns `Undef` whenever EITHER
    // operand is not a well-formed Transform — so a single bad pose at depth 1
    // poisons every deeper composition. Without these guards a depth-N subtree
    // would emit N copies of the same error for one authoring mistake, and the
    // diagnostic's "name the sub the author must edit" promise would be false.

    #[test]
    fn pose_composition_silent_when_parent_world_already_undef() {
        // An `Undef` parent means the failure was already reported at a
        // shallower level of the walk and has poisoned this composition too;
        // re-firing here would duplicate that error once per descendant level.
        let parent = reify_ir::Value::Undef;
        let pose = transform_of([1.0, 0.0, 0.0, 0.0], [0.005, 0.0, 0.0]);
        assert!(
            diagnose_pose_composition_failure(
                &parent,
                &pose,
                &reify_ir::Value::Undef,
                "Asm",
                "widget",
            )
            .is_none(),
            "a poisoned parent must not re-report the ancestor's failure"
        );
    }

    #[test]
    fn pose_composition_silent_when_sub_pose_already_undef() {
        // `eval_sub_pose` already pushed its own `Diagnostic::error`
        // ("`at` pose expression must evaluate to a Transform or Frame") for
        // this exact sub, and that `Undef` then composes to an `Undef` child.
        // Firing again here would double-report one mistake.
        let parent = identity_transform();
        assert!(
            diagnose_pose_composition_failure(
                &parent,
                &reify_ir::Value::Undef,
                &reify_ir::Value::Undef,
                "Asm",
                "widget",
            )
            .is_none(),
            "eval_sub_pose already reported this sub's failed pose"
        );
    }

    #[test]
    fn pose_composition_silent_when_both_undef() {
        assert!(
            diagnose_pose_composition_failure(
                &reify_ir::Value::Undef,
                &reify_ir::Value::Undef,
                &reify_ir::Value::Undef,
                "Asm",
                "widget",
            )
            .is_none(),
            "both origination guards apply; still exactly zero new diagnostics"
        );
    }

    // ── task 6099: malformed poses (not a clean two-dimension mismatch) ──────
    //
    // `compose_transforms` rejects these WITHOUT its `t1_dim != t2_dim` gate
    // ever firing — `decompose_xyz3` refuses a translation whose three
    // components disagree or are non-finite before that gate is reached, and
    // `normalize_quat_input`'s 1e-24 squared-norm gate refuses a degenerate
    // quaternion after it has already passed. The composition still collapses
    // to `Undef` and the sub still lands at the origin, so the diagnostic must
    // still fire; it just must not fabricate a two-dimension mismatch that did
    // not happen.

    #[test]
    fn pose_composition_non_uniform_translation_dimensions_is_diagnosed() {
        let parent = identity_transform();
        // Components disagree: element 0 is LENGTH, elements 1-2 are bare Reals.
        let pose = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.005),
                reify_ir::Value::Real(0.0),
                reify_ir::Value::Real(0.0),
            ])),
        };
        let child = compose_pose_chain(&[parent.clone(), pose.clone()]);
        assert_eq!(
            child,
            reify_ir::Value::Undef,
            "a mixed-dimension translation must be rejected by decompose_xyz3"
        );

        let d = diagnose_pose_composition_failure(&parent, &pose, &child, "Asm", "widget")
            .expect("a malformed pose must still be diagnosed, never silently dropped");
        assert_eq!(d.severity, reify_core::Severity::Error);
        let msg = d.message.to_lowercase();
        assert!(
            msg.contains("widget"),
            "message must name the offending sub: {}",
            d.message
        );
        assert!(
            msg.contains("asm"),
            "message must name the enclosing structure: {}",
            d.message
        );
        assert!(
            !msg.contains("dimensionless"),
            "element 0 is LENGTH, so reporting a length-vs-dimensionless \
             mismatch would be a fabricated diagnosis: {}",
            d.message
        );
    }

    #[test]
    fn pose_composition_degenerate_rotation_is_diagnosed() {
        let parent = identity_transform();
        // Zero quaternion: rejected by `normalize_quat_input`'s 1e-24
        // squared-norm gate, AFTER the dimension gate has already passed.
        let pose = transform_of([0.0, 0.0, 0.0, 0.0], [0.005, 0.0, 0.0]);
        let child = compose_pose_chain(&[parent.clone(), pose.clone()]);
        assert_eq!(
            child,
            reify_ir::Value::Undef,
            "a degenerate rotation quaternion must be rejected"
        );

        let d = diagnose_pose_composition_failure(&parent, &pose, &child, "Asm", "widget")
            .expect("a degenerate rotation must still be diagnosed, never silently dropped");
        assert_eq!(d.severity, reify_core::Severity::Error);
        assert!(
            d.message.to_lowercase().contains("widget"),
            "message must name the offending sub: {}",
            d.message
        );
    }

    // ── task 6099 amendment: coupling guards for the classifier's inputs ─────

    #[test]
    fn compose_pose_pair_equals_two_element_chain() {
        // The walk composes through `compose_pose_pair` (borrowing) rather than
        // `compose_pose_chain` (cloning both operands into an array literal).
        // The two MUST agree, or the classifier would be reasoning about a
        // different composition than the one the placement decomposition sees.
        // Covers both the success and the `Undef` arm.
        let parent = transform_of([1.0, 0.0, 0.0, 0.0], [0.01, 0.0, 0.0]);
        let ok = transform_of([0.5, 0.5, 0.5, 0.5], [0.0, 0.02, 0.0]);
        let bad = dimensionless_transform_of([1.0, 0.0, 0.0, 0.0], [5.0, 0.0, 0.0]);

        for (label, child) in [("length pose", &ok), ("dimensionless pose", &bad)] {
            assert_eq!(
                compose_pose_pair(&parent, child),
                compose_pose_chain(&[parent.clone(), child.clone()]),
                "{label}: compose_pose_pair must equal the two-element chain"
            );
        }
        // And the second row really is the failure arm, so the equality above is
        // not vacuously comparing two successes.
        assert_eq!(
            compose_pose_pair(&parent, &bad),
            reify_ir::Value::Undef,
            "the dimensionless row must be the Undef arm"
        );
    }

    #[test]
    fn pose_diagnostic_push_is_deduplicated() {
        // BREADTH-wise dedup: one shared template reached through N containment
        // paths is walked N times, so the same `(scope, sub_name)` message would
        // otherwise be pushed N times for ONE authoring mistake. Nothing
        // downstream can collapse them (`Diagnostic::error` leaves `code: None`,
        // which is what reify-cli's dedup helpers key on).
        let mut diagnostics = vec![Diagnostic::error("an unrelated pre-existing error")];

        let one = || Diagnostic::error("sub `bad` in structure `Asm`: its `at` pose ...");
        push_pose_diagnostic_deduped(&mut diagnostics, one());
        push_pose_diagnostic_deduped(&mut diagnostics, one());
        push_pose_diagnostic_deduped(&mut diagnostics, one());
        assert_eq!(
            diagnostics.len(),
            2,
            "three identical pushes must collapse to one, leaving the unrelated \
             diagnostic untouched: {diagnostics:?}"
        );

        // A DIFFERENT sub is a different authoring mistake and must still report.
        push_pose_diagnostic_deduped(
            &mut diagnostics,
            Diagnostic::error("sub `other` in structure `Asm`: its `at` pose ..."),
        );
        assert_eq!(
            diagnostics.len(),
            3,
            "a distinct message must not be swallowed by the dedup: {diagnostics:?}"
        );

        // Same text at a different severity is a different diagnostic.
        let mut warn = Diagnostic::error("same text");
        warn.severity = reify_core::Severity::Warning;
        push_pose_diagnostic_deduped(&mut diagnostics, warn);
        push_pose_diagnostic_deduped(&mut diagnostics, Diagnostic::error("same text"));
        assert_eq!(
            diagnostics.len(),
            5,
            "dedup keys on (severity, message), not message alone: {diagnostics:?}"
        );
    }

    #[test]
    fn pose_translation_dimension_agrees_with_stdlib_composition_gate() {
        // CROSS-CRATE DRIFT GUARD.
        //
        // `pose_translation_dimension` re-states, in reify-eval, the
        // dimension-agreement rule that `reify_stdlib`'s `decompose_xyz3` +
        // `compose_transforms` dimension gate actually apply. The classifier's
        // "clean two-dimension mismatch" arm is only correct while the two
        // notions coincide: if stdlib later accepts a `Point` translation, or
        // coerces per-component dimensions, this helper starts returning `None`
        // (or a stale dimension) for poses that DID hit the gate, and every real
        // mismatch silently degrades to the generic message.
        //
        // Every row asserts BOTH sides — what the helper says, and what the real
        // composition does — so a change on either side of the crate boundary
        // reds here instead of quietly downgrading a diagnostic. It is the
        // in-crate stand-in for the narrow stdlib accessor this helper should
        // eventually call (reify-stdlib is outside this task's scope).
        let mixed = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.005),
                reify_ir::Value::Real(0.0),
                reify_ir::Value::Real(0.0),
            ])),
        };
        let length = transform_of([1.0, 0.0, 0.0, 0.0], [0.005, 0.0, 0.0]);
        let dimensionless = dimensionless_transform_of([1.0, 0.0, 0.0, 0.0], [5.0, 0.0, 0.0]);

        // Probes the RAW pairwise builtin, not `compose_pose_pair`: the latter
        // folds from a LENGTH identity seed, which would mask the gate's actual
        // rule on any row whose first operand is not LENGTH (see the seed
        // assertions below).
        //
        // (label, a, b, both sides yield a dimension?, composition succeeds?)
        let rows: [(&str, &reify_ir::Value, &reify_ir::Value, bool, bool); 5] = [
            ("length ∘ length", &length, &length, true, true),
            // Load-bearing: the stdlib gate compares the two translations'
            // dimensions for AGREEMENT (`t1_dim != t2_dim`) — it does not
            // require LENGTH — which is exactly the assumption
            // `pose_translation_dimension` encodes. If stdlib ever hard-codes
            // LENGTH here, this row flips and the drift is caught.
            (
                "dimensionless ∘ dimensionless",
                &dimensionless,
                &dimensionless,
                true,
                true,
            ),
            (
                "length ∘ dimensionless",
                &length,
                &dimensionless,
                true,
                false,
            ),
            (
                "dimensionless ∘ length",
                &dimensionless,
                &length,
                true,
                false,
            ),
            // Helper returns `None` here, and the composition is rejected by
            // `decompose_xyz3` BEFORE the dimension gate is ever reached — so
            // "no single dimension" must never be read as "gate accepted it".
            ("mixed ∘ length", &mixed, &length, false, false),
        ];

        for (label, a, b, both_dimensioned, composes) in rows {
            let da = pose_translation_dimension(a);
            let db = pose_translation_dimension(b);
            assert_eq!(
                da.is_some() && db.is_some(),
                both_dimensioned,
                "{label}: pose_translation_dimension agreement on both operands"
            );
            let composed = reify_stdlib::eval_builtin("transform_compose", &[a.clone(), b.clone()]);
            assert_eq!(
                composed != reify_ir::Value::Undef,
                composes,
                "{label}: stdlib composition outcome changed"
            );
            if let (Some(da), Some(db)) = (da, db) {
                assert_eq!(
                    da == db,
                    composes,
                    "{label}: the helper's dimensions-agree verdict must match \
                     whether the stdlib gate actually accepted the pair — if it \
                     stops matching, the classifier's clean-mismatch arm is \
                     diagnosing a gate that no longer works that way"
                );
            }
        }

        // The LENGTH identity seed is itself load-bearing, and is why the
        // headline bug is catchable AT ALL at the top of the walk: a root's
        // `composed_world` is the seed, so a dimensionless sub-pose composed
        // against it mismatches immediately. Measured here rather than assumed —
        // the raw pairwise row above shows the same pair composing FINE when the
        // seed is not in play.
        assert_eq!(
            compose_pose_pair(&dimensionless, &dimensionless),
            reify_ir::Value::Undef,
            "the LENGTH identity seed must reject a dimensionless chain even \
             though the pair agrees with itself"
        );
        assert_ne!(
            compose_pose_pair(&length, &length),
            reify_ir::Value::Undef,
            "an all-LENGTH chain must still compose through the seed"
        );
    }

    /// (a) The two QUIET pose routes stay WORKING.
    ///
    /// `decompose_transform_to_arrays`' remaining callers are
    /// `interferes` / `min_clearance`'s per-body `world_transform` and
    /// `walk_templates`' `composed_world`. Both already treat `None` as
    /// "identity / not decomposable → use the raw handle, no kernel op", and both
    /// read transforms that are LENGTH BY CONSTRUCTION:
    /// `identity_pose_transform` and `compose_pose_chain`'s seed both mint
    /// `reify_ir::Value::length(0.0)`, `frame_to_pose_transform` already
    /// hard-requires LENGTH components, and `reify_stdlib::compose_transforms`
    /// requires `t1_dim == t2_dim` so composition preserves the dimension. A
    /// rejection there is therefore unreachable in production, and emitting one
    /// would DOUBLE-REPORT a failure the pose producer has already diagnosed.
    ///
    /// Do not "fix" the silence: it is a caller policy, not a hole.
    ///
    /// The SILENCE itself is pinned by
    /// `decompose_transform_to_arrays_rejects_dimensionless_translation_quietly`,
    /// which is the only way to observe it: it drives the same value through the
    /// LOUD entry point, shows a diagnostic IS produced there, and shows the
    /// quiet wrapper returns `None` instead. This test cannot add to that — the
    /// wrapper takes no sink, so a caller has nothing for it to write into, and
    /// threading one in would be a compile error at the call site rather than a
    /// failed assertion. What this test owns is the other half: that ζ's gate did
    /// not break the production-shaped pose decode.
    #[test]
    fn zeta_scope_lock_quiet_pose_routes_still_decode_length() {
        // Minted exactly as `identity_pose_transform` / `compose_pose_chain`'s
        // seed do — a LENGTH translation triple.
        let pose = reify_ir::Value::Transform {
            rotation: Box::new(reify_ir::Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(reify_ir::Value::Vector(vec![
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ])),
        };
        assert_eq!(
            decompose_transform_to_arrays(&pose),
            Some(([1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0])),
            "a pose minted the production way must still decode through the quiet \
             wrapper — ζ must not break the FK/pose readers"
        );

        // And ζ's gate still fires through the wrapper: a dimensionless
        // translation collapses to `None`, which every pose caller reads as
        // "identity / not decomposable".
        let dimensionless = transform_with_translation([
            reify_ir::Value::Scalar {
                si_value: 5.0,
                dimension: reify_core::DimensionVector::DIMENSIONLESS,
            },
            reify_ir::Value::length(0.0),
            reify_ir::Value::length(0.0),
        ]);
        assert!(
            decompose_transform_to_arrays(&dimensionless).is_none(),
            "ζ rejects a dimensionless translation"
        );
    }

    /// (b) The ROTATION half is untouched.
    ///
    /// D11 keeps the linear/rotation part dimensionless-required; ζ neither
    /// loosened nor tightened it. A `Transform`'s `Orientation` carries bare
    /// `f64` fields, not `Value`s, so no dimension can be demanded of `w/x/y/z`
    /// in the first place — and `decode_orientation_to_axis_angle` is unmodified.
    #[test]
    fn zeta_scope_lock_rotation_half_demands_no_dimension() {
        for (label, q) in [
            ("identity", [1.0, 0.0, 0.0, 0.0]),
            ("90° about z", [std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2]),
            // Non-unit norm is the KERNEL's to reject, not the eval seam's.
            ("non-unit", [2.0, 0.0, 0.0, 0.0]),
        ] {
            let v = transform_with_translation([
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
                reify_ir::Value::length(0.0),
            ]);
            let reify_ir::Value::Transform { translation, .. } = v else {
                unreachable!()
            };
            let with_q = reify_ir::Value::Transform {
                rotation: Box::new(reify_ir::Value::Orientation {
                    w: q[0],
                    x: q[1],
                    y: q[2],
                    z: q[3],
                }),
                translation,
            };
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            let (rotation, _) = super::accept_transform_to_arrays(
                &with_q,
                "apply_transform",
                &|_| "shape".to_string(),
                &mut diagnostics,
            )
            .unwrap_or_else(|e| panic!("{label}: a legal quaternion must decode; got {e}"));
            assert_eq!(rotation, q, "{label}: the quaternion passes through as-is");
            assert!(
                diagnostics.is_empty(),
                "{label}: the rotation half must push nothing; got: {diagnostics:?}"
            );
        }
    }
