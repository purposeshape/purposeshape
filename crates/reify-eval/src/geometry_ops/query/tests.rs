use super::*;

    // ── gate_query_capability unit tests (task 3623) ─────────────────────────
    //
    // These tests pin the §5.4 four-branch policy contract of
    // `gate_query_capability`. The function lives in geometry_ops/query.rs as
    // `pub(super)` (no caller outside geometry_ops), so its tests live here, in
    // query.rs's own test module. The `try_eval_conformance_query_*` and
    // `try_eval_topology_selector_*` tests stay in geometry_ops/tests.rs: they
    // drive `pub(crate)` seams or parent-owned code.
    //
    // Coverage map (PRD §8.1):
    //  branch-a: BRepOnly + BRep    → Occt,        zero diagnostics
    //  branch-b: BRepAndMesh + BRep → Occt,        zero diagnostics
    //  branch-c: BRepAndMesh + Mesh → Manifold,    zero diagnostics
    //  branch-d: BRepOnly + Mesh    → Unsupported, exactly-one Error
    //            with code QueryNotSupportedOnRepr, message contains
    //            helper name + repr token
    //  branch-e: any capability + Voxel/Sdf/VolumeMesh → Unsupported + diag
    //  branch-f: exhaustive no-panic loop over all 5 ReprKind values for both
    //            BRepOnly and BRepAndMesh; Unsupported ⟺ exactly-one-diagnostic

    #[test]
    fn gate_query_capability_brep_only_on_brep_routes_occt_no_diag() {
        // branch-a: BRepOnly + BRep → Occt
        let query = reify_ir::GeometryQuery::EdgeLength(GeometryHandleId(1));
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route = super::gate_query_capability(
            &query,
            reify_ir::ReprKind::BRep,
            "edge_length",
            &mut diags,
        );
        assert_eq!(
            route,
            super::CapabilityRoute::Occt,
            "BRepOnly query on BRep repr must route to Occt"
        );
        assert!(
            diags.is_empty(),
            "BRepOnly on BRep must emit zero diagnostics; got: {:?}",
            diags
        );
    }

    #[test]
    fn gate_query_capability_brep_and_mesh_on_brep_routes_occt_no_diag() {
        // branch-b: BRepAndMesh + BRep → Occt
        let query = reify_ir::GeometryQuery::Distance {
            from: GeometryHandleId(1),
            to: GeometryHandleId(2),
        };
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route =
            super::gate_query_capability(&query, reify_ir::ReprKind::BRep, "distance", &mut diags);
        assert_eq!(
            route,
            super::CapabilityRoute::Occt,
            "BRepAndMesh query on BRep repr must route to Occt"
        );
        assert!(
            diags.is_empty(),
            "BRepAndMesh on BRep must emit zero diagnostics; got: {:?}",
            diags
        );
    }

    #[test]
    fn gate_query_capability_brep_and_mesh_on_mesh_routes_manifold_no_diag() {
        // branch-c: BRepAndMesh + Mesh → Manifold
        let query = reify_ir::GeometryQuery::Distance {
            from: GeometryHandleId(1),
            to: GeometryHandleId(2),
        };
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route =
            super::gate_query_capability(&query, reify_ir::ReprKind::Mesh, "distance", &mut diags);
        assert_eq!(
            route,
            super::CapabilityRoute::Manifold,
            "BRepAndMesh query on Mesh repr must route to Manifold"
        );
        assert!(
            diags.is_empty(),
            "BRepAndMesh on Mesh must emit zero diagnostics; got: {:?}",
            diags
        );
    }

    #[test]
    fn gate_query_capability_brep_only_on_mesh_fails_closed_with_diag() {
        // branch-d: BRepOnly + Mesh → Unsupported + exactly-one Error diag
        let query = reify_ir::GeometryQuery::EdgeLength(GeometryHandleId(1));
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route =
            super::gate_query_capability(&query, reify_ir::ReprKind::Mesh, "curvature", &mut diags);
        assert_eq!(
            route,
            super::CapabilityRoute::Unsupported,
            "BRepOnly query on Mesh repr must route to Unsupported (fail closed)"
        );
        assert_eq!(
            diags.len(),
            1,
            "BRepOnly on Mesh must emit exactly one diagnostic; got {} ({:?})",
            diags.len(),
            diags
        );
        let diag = &diags[0];
        assert_eq!(
            diag.severity,
            reify_core::Severity::Error,
            "diagnostic severity must be Error, got {:?}",
            diag.severity
        );
        assert_eq!(
            diag.code,
            Some(reify_core::DiagnosticCode::QueryNotSupportedOnRepr),
            "diagnostic code must be QueryNotSupportedOnRepr, got {:?}",
            diag.code
        );
        assert!(
            diag.message.contains("curvature"),
            "diagnostic must contain the helper name 'curvature'; got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("Mesh"),
            "diagnostic must contain the repr token 'Mesh'; got: {}",
            diag.message
        );
    }

    #[test]
    fn gate_query_capability_any_query_on_voxel_fails_closed() {
        // branch-e (Voxel): BRepAndMesh query + Voxel → Unsupported + one diag
        // Message must say "BRep or Mesh" (not just "BRep") because Distance is BRepAndMesh.
        let query = reify_ir::GeometryQuery::Distance {
            from: GeometryHandleId(1),
            to: GeometryHandleId(2),
        };
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route =
            super::gate_query_capability(&query, reify_ir::ReprKind::Voxel, "distance", &mut diags);
        assert_eq!(route, super::CapabilityRoute::Unsupported);
        assert_eq!(diags.len(), 1, "Voxel repr must emit one diag: {:?}", diags);
        assert_eq!(
            diags[0].code,
            Some(reify_core::DiagnosticCode::QueryNotSupportedOnRepr)
        );
        assert!(
            diags[0].message.contains("BRep or Mesh"),
            "BRepAndMesh query on Voxel must say 'BRep or Mesh', not just 'BRep'; \
             got: {}",
            diags[0].message
        );
        assert!(
            diags[0].message.contains("Voxel"),
            "diagnostic must contain repr token 'Voxel'; got: {}",
            diags[0].message
        );
    }

    #[test]
    fn gate_query_capability_any_query_on_sdf_fails_closed() {
        // branch-e (Sdf): BRepAndMesh query + Sdf → Unsupported + one diag
        // Message must say "BRep or Mesh" because Volume is BRepAndMesh.
        let query = reify_ir::GeometryQuery::Volume(GeometryHandleId(1));
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route =
            super::gate_query_capability(&query, reify_ir::ReprKind::Sdf, "volume", &mut diags);
        assert_eq!(route, super::CapabilityRoute::Unsupported);
        assert_eq!(diags.len(), 1, "Sdf repr must emit one diag: {:?}", diags);
        assert_eq!(
            diags[0].code,
            Some(reify_core::DiagnosticCode::QueryNotSupportedOnRepr)
        );
        assert!(
            diags[0].message.contains("BRep or Mesh"),
            "BRepAndMesh query on Sdf must say 'BRep or Mesh'; got: {}",
            diags[0].message
        );
        assert!(
            diags[0].message.contains("Sdf"),
            "diagnostic must contain repr token 'Sdf'; got: {}",
            diags[0].message
        );
    }

    #[test]
    fn gate_query_capability_any_query_on_volume_mesh_fails_closed() {
        // branch-e (VolumeMesh): BRepAndMesh query + VolumeMesh → Unsupported + one diag
        // Message must say "BRep or Mesh" because BoundingBox is BRepAndMesh.
        let query = reify_ir::GeometryQuery::BoundingBox(GeometryHandleId(1));
        let mut diags: Vec<Diagnostic> = Vec::new();
        let route = super::gate_query_capability(
            &query,
            reify_ir::ReprKind::VolumeMesh,
            "bounding_box",
            &mut diags,
        );
        assert_eq!(route, super::CapabilityRoute::Unsupported);
        assert_eq!(
            diags.len(),
            1,
            "VolumeMesh repr must emit one diag: {:?}",
            diags
        );
        assert_eq!(
            diags[0].code,
            Some(reify_core::DiagnosticCode::QueryNotSupportedOnRepr)
        );
        assert!(
            diags[0].message.contains("BRep or Mesh"),
            "BRepAndMesh query on VolumeMesh must say 'BRep or Mesh'; got: {}",
            diags[0].message
        );
        assert!(
            diags[0].message.contains("VolumeMesh"),
            "diagnostic must contain repr token 'VolumeMesh'; got: {}",
            diags[0].message
        );
    }

    #[test]
    fn gate_query_capability_exhaustive_no_panic_unsupported_iff_one_diag() {
        // branch-f: no-panic loop over all 5 ReprKind values for two queries
        // (one BRepOnly, one BRepAndMesh); invariant: Unsupported ⟺ exactly
        // one diagnostic with code QueryNotSupportedOnRepr.
        let all_reprs = [
            reify_ir::ReprKind::BRep,
            reify_ir::ReprKind::Mesh,
            reify_ir::ReprKind::Sdf,
            reify_ir::ReprKind::Voxel,
            reify_ir::ReprKind::VolumeMesh,
        ];
        let brep_only_query = reify_ir::GeometryQuery::EdgeLength(GeometryHandleId(1));
        let brep_and_mesh_query = reify_ir::GeometryQuery::Distance {
            from: GeometryHandleId(1),
            to: GeometryHandleId(2),
        };
        for repr in all_reprs {
            for (query, label) in [
                (&brep_only_query, "edge_length"),
                (&brep_and_mesh_query, "distance"),
            ] {
                let mut diags: Vec<Diagnostic> = Vec::new();
                let route = super::gate_query_capability(query, repr, label, &mut diags);
                if matches!(route, super::CapabilityRoute::Unsupported) {
                    assert_eq!(
                        diags.len(),
                        1,
                        "Unsupported route for {label}/{repr:?} must emit exactly one diag; got {} ({:?})",
                        diags.len(),
                        diags
                    );
                    assert_eq!(
                        diags[0].code,
                        Some(reify_core::DiagnosticCode::QueryNotSupportedOnRepr),
                        "Unsupported diag must carry QueryNotSupportedOnRepr code"
                    );
                } else {
                    assert!(
                        diags.is_empty(),
                        "non-Unsupported route for {label}/{repr:?} must emit zero diagnostics; got: {:?}",
                        diags
                    );
                }
            }
        }
    }

    // ── GHR-ζ (task 3608): whole-handle geometry-query defensive-downgrade ──
    //
    // The volume/area/centroid/bounding_box dispatch helpers each promise the
    // PRD §4 defensive-downgrade contract: on a kernel error OR an unexpected/
    // malformed reply, return `Some(Value::Undef)` and push EXACTLY ONE Warning
    // (never `None`, never a panic). These unit tests drive each arm with a
    // `MockGeometryKernel` that (a) has no registered result → `query` returns
    // `Err`, and (b) returns a wrong-typed reply, asserting the Undef + single-
    // Warning contract. They live here, not in the OCCT integration test,
    // because the dispatch helpers are crate-private and a real kernel cannot be
    // coerced into erroring for a valid primitive.

    /// `volume` arm (`dispatch_scalar_query`, VOLUME): kernel `Err` and an
    /// unexpected (non-Real/Scalar) reply each yield `Some(Value::Undef)` + one
    /// Warning.
    #[test]
    fn dispatch_volume_query_error_and_unexpected_reply_yield_undef_and_one_warning() {
        use reify_test_support::mocks::MockGeometryKernel;

        // (a) kernel Err — no registered result.
        let kernel = MockGeometryKernel::new();
        let mut diagnostics = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::Volume(GeometryHandleId(1)),
            reify_core::DimensionVector::VOLUME,
            "volume",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "volume (kernel Err) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "volume (kernel Err) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);

        // (b) unexpected reply type — Bool is neither Real nor Scalar.
        let kernel = MockGeometryKernel::new()
            .with_volume_result(GeometryHandleId(1), reify_ir::Value::Bool(true));
        let mut diagnostics = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::Volume(GeometryHandleId(1)),
            reify_core::DimensionVector::VOLUME,
            "volume",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "volume (unexpected reply) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "volume (unexpected reply) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);
    }

    /// `area` arm (`dispatch_scalar_query`, AREA): kernel `Err` and an
    /// unexpected reply each yield `Some(Value::Undef)` + one Warning.
    #[test]
    fn dispatch_area_query_error_and_unexpected_reply_yield_undef_and_one_warning() {
        use reify_test_support::mocks::MockGeometryKernel;

        // (a) kernel Err.
        let kernel = MockGeometryKernel::new();
        let mut diagnostics = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::SurfaceArea(GeometryHandleId(1)),
            reify_core::DimensionVector::AREA,
            "area",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "area (kernel Err) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "area (kernel Err) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);

        // (b) unexpected reply type.
        let kernel = MockGeometryKernel::new()
            .with_surface_area_result(GeometryHandleId(1), reify_ir::Value::Bool(true));
        let mut diagnostics = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::SurfaceArea(GeometryHandleId(1)),
            reify_core::DimensionVector::AREA,
            "area",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "area (unexpected reply) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "area (unexpected reply) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);
    }

    /// `centroid` arm (`dispatch_point3_length_reply`): kernel `Err` and a
    /// malformed (non-String) reply each yield `Some(Value::Undef)` + one
    /// Warning.
    #[test]
    fn dispatch_centroid_query_error_and_malformed_reply_yield_undef_and_one_warning() {
        use reify_test_support::mocks::MockGeometryKernel;

        // (a) kernel Err.
        let kernel = MockGeometryKernel::new();
        let mut diagnostics = Vec::new();
        let result = super::dispatch_point3_length_reply(
            &kernel,
            &reify_ir::GeometryQuery::Centroid(GeometryHandleId(1)),
            "centroid",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "centroid (kernel Err) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "centroid (kernel Err) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);

        // (b) malformed reply — a non-String value fails parse_xyz_value.
        let kernel = MockGeometryKernel::new()
            .with_centroid_result(GeometryHandleId(1), reify_ir::Value::Bool(true));
        let mut diagnostics = Vec::new();
        let result = super::dispatch_point3_length_reply(
            &kernel,
            &reify_ir::GeometryQuery::Centroid(GeometryHandleId(1)),
            "centroid",
            &mut diagnostics,
        );
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "centroid (malformed reply) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "centroid (malformed reply) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);
    }

    /// `bounding_box` arm (`dispatch_bounding_box`): kernel `Err` and a
    /// malformed (non-String) reply each yield `Some(Value::Undef)` + one
    /// Warning.
    #[test]
    fn dispatch_bounding_box_query_error_and_malformed_reply_yield_undef_and_one_warning() {
        use reify_test_support::mocks::MockGeometryKernel;

        // (a) kernel Err.
        let kernel = MockGeometryKernel::new();
        let mut diagnostics = Vec::new();
        let result = super::dispatch_bounding_box(&kernel, GeometryHandleId(1), &mut diagnostics);
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "bounding_box (kernel Err) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "bounding_box (kernel Err) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);

        // (b) malformed reply — a non-String value fails parse_bbox_axis_extents.
        let kernel = MockGeometryKernel::new()
            .with_bbox_result(GeometryHandleId(1), reify_ir::Value::Bool(true));
        let mut diagnostics = Vec::new();
        let result = super::dispatch_bounding_box(&kernel, GeometryHandleId(1), &mut diagnostics);
        assert!(
            matches!(result, Some(reify_ir::Value::Undef)),
            "bounding_box (malformed reply) must yield Some(Value::Undef); got {result:?}"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "bounding_box (malformed reply) must emit exactly one warning; got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].severity, reify_core::Severity::Warning);
    }

    /// Drift-pin: `MAX_DEVIATION_TESSELLATION_TOLERANCE_M` must equal
    /// `Engine::DEFAULT_TESSELLATION_TOLERANCE` (in engine_build.rs, = 0.0001).
    ///
    /// `Engine::DEFAULT_TESSELLATION_TOLERANCE` is a private associated const, so
    /// this test pins its numeric value. **If the engine default ever changes**,
    /// update `MAX_DEVIATION_TESSELLATION_TOLERANCE_M` in `query.rs` to match and
    /// also update the `const TOL` literals in the max-deviation tests (they
    /// mirror the same value).
    #[test]
    fn max_deviation_tessellation_tolerance_pins_engine_default_value() {
        assert_eq!(
            super::MAX_DEVIATION_TESSELLATION_TOLERANCE_M,
            0.0001_f64,
            "MAX_DEVIATION_TESSELLATION_TOLERANCE_M must equal \
             Engine::DEFAULT_TESSELLATION_TOLERANCE (in engine_build.rs); \
             update both if the engine default changes"
        );
    }

    /// Pins the finite/non-negative guard in `dispatch_scalar_query` (amend task
    /// 4479 — reviewer suggestion 3). Kernels that return NaN, ±Inf, or a negative
    /// deviation must produce `Some(Value::Undef)` + exactly one Warning rather
    /// than silently propagating a bogus `Scalar<LENGTH>` into downstream
    /// arithmetic.
    #[test]
    fn dispatch_scalar_query_non_finite_or_negative_emits_warning_and_undef() {
        use reify_test_support::mocks::MockGeometryKernel;
        let actual = reify_ir::GeometryHandleId(40);
        let nominal = reify_ir::GeometryHandleId(41);
        const TOL: f64 = 0.0001;

        for bad_value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-4_f64] {
            let kernel = MockGeometryKernel::new().with_max_deviation_result(
                actual,
                nominal,
                TOL,
                reify_ir::Value::Real(bad_value),
            );
            let query = reify_ir::GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance: TOL,
            };
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            let result = super::dispatch_scalar_query(
                &kernel,
                query,
                reify_core::DimensionVector::LENGTH,
                "max_deviation",
                &mut diagnostics,
            );
            assert_eq!(
                result,
                Some(reify_ir::Value::Undef),
                "dispatch_scalar_query with bad_value={bad_value:?} must return Some(Undef)"
            );
            assert_eq!(
                diagnostics.len(),
                1,
                "dispatch_scalar_query with bad_value={bad_value:?} must emit exactly \
                 one Warning; got: {:?}",
                diagnostics
            );
        }
    }

    /// β/step-12 — Invariant V at the kernel-reply boundary. A scalar query whose
    /// caller-supplied dimension is DIMENSIONLESS must collapse the finite,
    /// non-negative `Value::Real` reply to `Value::Real` (via the
    /// `from_real_scalar` chokepoint), NOT leak a
    /// `Value::Scalar { dimension.is_dimensionless() }`. A dimensioned (LENGTH)
    /// query still yields a `Value::Scalar`.
    #[test]
    fn dispatch_scalar_query_dimensionless_collapses_to_real() {
        use reify_test_support::mocks::MockGeometryKernel;
        let actual = reify_ir::GeometryHandleId(50);
        let nominal = reify_ir::GeometryHandleId(51);
        const TOL: f64 = 0.0001;

        let kernel = MockGeometryKernel::new().with_max_deviation_result(
            actual,
            nominal,
            TOL,
            reify_ir::Value::Real(2.5),
        );

        // DIMENSIONLESS caller dimension → result must be Value::Real(2.5),
        // never Value::Scalar { dimension.is_dimensionless() }.
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance: TOL,
            },
            reify_core::DimensionVector::DIMENSIONLESS,
            "leak_guard",
            &mut diagnostics,
        );
        assert_eq!(
            result,
            Some(reify_ir::Value::Real(2.5)),
            "a DIMENSIONLESS dispatch_scalar_query must collapse to Value::Real, \
             not leak Value::Scalar{{DIMENSIONLESS}}"
        );
        assert!(
            diagnostics.is_empty(),
            "a finite, non-negative reply must emit no warning; got: {diagnostics:?}"
        );

        // Guard: a dimensioned (LENGTH) query still yields a Value::Scalar.
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            reify_ir::GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance: TOL,
            },
            reify_core::DimensionVector::LENGTH,
            "leak_guard",
            &mut diagnostics,
        );
        assert_eq!(
            result,
            Some(reify_ir::Value::Scalar {
                si_value: 2.5,
                dimension: reify_core::DimensionVector::LENGTH,
            }),
            "a dimensioned (LENGTH) query must still yield Value::Scalar{{LENGTH}}"
        );
        assert!(diagnostics.is_empty());
    }

    /// Amendment (task 4374/β, reviewer suggestion 2): the defensive `Scalar`
    /// reply arm of `dispatch_scalar_query` must validate finiteness /
    /// non-negativity *identically* to the `Real` arm. A `Scalar` reply carrying
    /// NaN / ±Inf / a negative magnitude is downgraded to `Some(Value::Undef)` +
    /// exactly one Warning (never silently wrapped); a finite, non-negative
    /// `Scalar` reply collapses through `from_real_scalar` like a `Real` reply.
    #[test]
    fn dispatch_scalar_query_scalar_reply_validates_finite_non_negative() {
        use reify_test_support::mocks::MockGeometryKernel;
        let actual = reify_ir::GeometryHandleId(60);
        let nominal = reify_ir::GeometryHandleId(61);
        const TOL: f64 = 0.0001;

        // Bad Scalar replies → Undef + exactly one Warning, just like Real.
        for bad_value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-4_f64] {
            let kernel = MockGeometryKernel::new().with_max_deviation_result(
                actual,
                nominal,
                TOL,
                reify_ir::Value::Scalar {
                    si_value: bad_value,
                    dimension: reify_core::DimensionVector::LENGTH,
                },
            );
            let query = reify_ir::GeometryQuery::MaxDeviation {
                actual,
                nominal,
                tolerance: TOL,
            };
            let mut diagnostics: Vec<Diagnostic> = Vec::new();
            let result = super::dispatch_scalar_query(
                &kernel,
                query,
                reify_core::DimensionVector::LENGTH,
                "max_deviation",
                &mut diagnostics,
            );
            assert_eq!(
                result,
                Some(reify_ir::Value::Undef),
                "Scalar reply with bad_value={bad_value:?} must return Some(Undef)"
            );
            assert_eq!(
                diagnostics.len(),
                1,
                "Scalar reply with bad_value={bad_value:?} must emit exactly one \
                 Warning; got: {diagnostics:?}"
            );
        }

        // A finite, non-negative Scalar reply collapses through the chokepoint:
        // a DIMENSIONLESS caller dimension yields Value::Real (Invariant V).
        let kernel = MockGeometryKernel::new().with_max_deviation_result(
            actual,
            nominal,
            TOL,
            reify_ir::Value::Scalar {
                si_value: 2.5,
                dimension: reify_core::DimensionVector::LENGTH,
            },
        );
        let query = reify_ir::GeometryQuery::MaxDeviation {
            actual,
            nominal,
            tolerance: TOL,
        };
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let result = super::dispatch_scalar_query(
            &kernel,
            query,
            reify_core::DimensionVector::DIMENSIONLESS,
            "leak_guard",
            &mut diagnostics,
        );
        assert_eq!(
            result,
            Some(reify_ir::Value::Real(2.5)),
            "a finite, non-negative Scalar reply with a DIMENSIONLESS caller \
             dimension must collapse to Value::Real"
        );
        assert!(diagnostics.is_empty());
    }

    // ── project_handle_to_feature (task 4830, P3α) ──────────────────────────

    /// Whole-body resolution: an empty `TopologyAttributeTable` (no sub-shape
    /// entries) must fall through to the handle's realization feature (PRD D3).
    ///
    /// RED — `project_handle_to_feature` does not exist yet.
    #[test]
    fn project_handle_to_feature_whole_body_falls_through_to_realization() {
        use reify_core::identity::RealizationNodeId;

        let rr = RealizationNodeId::new("Box", 0);
        let handle_id = GeometryHandleId(1);
        let table = reify_ir::TopologyAttributeTable::default();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();

        let result = project_handle_to_feature(Some((rr, handle_id)), &table, &mut diagnostics);

        assert_eq!(
            result,
            Some(reify_ir::Value::Feature(reify_ir::FeatureId::realization(
                "Box", 0
            ))),
            "a whole-body handle absent from the table must resolve to its \
             realization feature (PRD D3)"
        );
    }

    /// Sub-shape resolution: a handle recorded in the table must resolve to
    /// ITS recorded `feature_id`, not the parent realization's.
    ///
    /// RED — `project_handle_to_feature` does not exist yet.
    #[test]
    fn project_handle_to_feature_sub_shape_resolves_recorded_feature() {
        use reify_core::identity::RealizationNodeId;

        let rr = RealizationNodeId::new("Box", 0);
        let handle_id = GeometryHandleId(1);
        let mut table = reify_ir::TopologyAttributeTable::default();
        table.record(
            KernelHandle { kernel: KernelId::Occt, id: handle_id },
            reify_ir::TopologyAttribute {
                feature_id: reify_ir::FeatureId::realization("Fillet", 1),
                role: reify_ir::Role::Side,
                local_index: 0,
                user_label: None,
                mod_history: vec![],
            },
        );
        let mut diagnostics: Vec<Diagnostic> = Vec::new();

        let result = project_handle_to_feature(Some((rr, handle_id)), &table, &mut diagnostics);

        assert_eq!(
            result,
            Some(reify_ir::Value::Feature(reify_ir::FeatureId::realization(
                "Fillet", 1
            ))),
            "a sub-shape handle recorded in the table must resolve to its own \
             feature_id, not the parent realization's"
        );
    }

    /// Fail-closed: the accessor's argument did not resolve to a realized
    /// `Value::GeometryHandle` (`resolved == None`). Must push exactly one
    /// error diagnostic carrying `DiagnosticCode::QueryNotSupportedOnRepr`
    /// and return `None` so the caller leaves the cell at its compiled
    /// default `Value::Undef` (OQ#2).
    ///
    /// RED — step-04's `project_handle_to_feature` returns `None` on the
    /// `None` path WITHOUT emitting a diagnostic.
    #[test]
    fn project_handle_to_feature_none_arg_is_fail_closed() {
        use reify_core::{DiagnosticCode, Severity};

        let table = reify_ir::TopologyAttributeTable::default();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();

        let result = project_handle_to_feature(None, &table, &mut diagnostics);

        assert_eq!(result, None, "unresolved arg must yield None so the cell stays Undef");
        assert_eq!(diagnostics.len(), 1, "exactly one diagnostic expected; got {diagnostics:?}");
        assert_eq!(diagnostics[0].code, Some(DiagnosticCode::QueryNotSupportedOnRepr));
        assert_eq!(diagnostics[0].severity, Severity::Error);
    }

    // ── is_geometry_consumer_call classifier (task 4651 R1a; carve-out, task 7394)

    /// A `FunctionCall` of `name` over `args`, typed `result_type`. The
    /// classifier reads the name, the arg count, the args' static types and
    /// any calls nested inside them, so each piece is set explicitly.
    fn typed_call(
        name: &str,
        args: Vec<reify_ir::CompiledExpr>,
        result_type: reify_core::Type,
    ) -> reify_ir::CompiledExpr {
        let mut content_hash = reify_core::ContentHash::of(&[reify_ir::TAG_FUNCTION_CALL])
            .combine(reify_core::ContentHash::of_str(name));
        for arg in &args {
            content_hash = content_hash.combine(arg.content_hash);
        }
        reify_ir::CompiledExpr {
            kind: reify_ir::CompiledExprKind::FunctionCall {
                function: reify_ir::ResolvedFunction {
                    name: name.to_string(),
                    qualified_name: name.to_string(),
                },
                args,
            },
            result_type,
            content_hash,
        }
    }

    /// A `ValueRef` operand of static type `ty`.
    fn operand(cell: &str, ty: reify_core::Type) -> reify_ir::CompiledExpr {
        reify_ir::CompiledExpr::value_ref(reify_core::ValueCellId::new("T", cell), ty)
    }

    /// `angle(Direction, Direction)` and `distance(Point3<Length>,
    /// Point3<Length>)` are pure math evaluated by reify-stdlib, so they are
    /// not geometry consumers. The geometry arities of `distance`, the arity-3
    /// relation forms, `distance` over any other Point pair, and a kernel-free
    /// form whose operand needs a kernel still are.
    #[test]
    fn geometry_consumer_classifier_excludes_kernel_free_measurement_forms() {
        use reify_core::Type;

        let direction = || Type::Direction;
        let point = || Type::point3(Type::length());
        let call = typed_call;

        // ── NOT consumers: the kernel-free arity-2 forms ─────────────────────
        let angle_dirs = call(
            "angle",
            vec![operand("a", direction()), operand("b", direction())],
            Type::angle(),
        );
        assert!(
            !is_geometry_consumer_call(&angle_dirs),
            "angle(Direction, Direction) is kernel-free and must not be a consumer"
        );
        let distance_points = call(
            "distance",
            vec![operand("p", point()), operand("q", point())],
            Type::length(),
        );
        assert!(
            !is_geometry_consumer_call(&distance_points),
            "distance(Point3<Length>, Point3<Length>) is kernel-free and must not be a consumer"
        );

        // ── Still consumers: geometry arities of `distance` ──────────────────
        for (label, a, b) in [
            ("distance(Geometry, Point)", Type::Geometry, point()),
            ("distance(Point, Geometry)", point(), Type::Geometry),
            ("distance(Geometry, Geometry)", Type::Geometry, Type::Geometry),
        ] {
            let expr = call("distance", vec![operand("a", a), operand("b", b)], Type::length());
            assert!(is_geometry_consumer_call(&expr), "{label} needs a kernel");
        }

        // ── Still consumers: arity-3 relation forms ──────────────────────────
        let angle_relation = call(
            "angle",
            vec![
                operand("a", direction()),
                operand("b", direction()),
                operand("t", Type::angle()),
            ],
            Type::Bool,
        );
        assert!(
            is_geometry_consumer_call(&angle_relation),
            "angle(Direction, Direction, Angle) keeps its classification"
        );
        let distance_relation = call(
            "distance",
            vec![
                operand("p", point()),
                operand("q", point()),
                operand("d", Type::length()),
            ],
            Type::Bool,
        );
        assert!(
            is_geometry_consumer_call(&distance_relation),
            "distance(Point, Point, Length) keeps its classification"
        );

        // ── Still consumers: an operand that is itself a consumer ────────────
        let centroid = call("centroid", vec![operand("b", Type::Geometry)], point());
        let distance_nested = call(
            "distance",
            vec![centroid, operand("q", point())],
            Type::length(),
        );
        assert!(
            is_geometry_consumer_call(&distance_nested),
            "distance(centroid(Geometry), Point) needs a kernel for its operand"
        );
        let normal = call(
            "normal",
            vec![operand("g", Type::Geometry), operand("p", point())],
            direction(),
        );
        let angle_nested = call(
            "angle",
            vec![normal, operand("d", direction())],
            Type::angle(),
        );
        assert!(
            is_geometry_consumer_call(&angle_nested),
            "angle(normal(Geometry, Point), Direction) needs a kernel for its operand"
        );

        // ── Still consumers: an operand that only the build path resolves ────
        // A feature→datum projection (`sel.dir`, `sel.point`) and an ad-hoc
        // face/edge selector are not consumer calls, yet only realization
        // resolves them, so a kernel-less Undef must still be reported.
        let face_selection = || operand("top", Type::Selector(reify_core::ty::SelectorKind::Face));
        let projection = |method: &str, ty: Type| {
            reify_ir::CompiledExpr::method_call(face_selection(), method.to_string(), vec![], ty)
        };
        let angle_projection = call(
            "angle",
            vec![projection("dir", direction()), operand("up", direction())],
            Type::angle(),
        );
        assert!(
            is_geometry_consumer_call(&angle_projection),
            "angle(sel.dir, Direction) needs a kernel for its operand"
        );
        let distance_projection = call(
            "distance",
            vec![projection("point", point()), operand("q", point())],
            Type::length(),
        );
        assert!(
            is_geometry_consumer_call(&distance_projection),
            "distance(sel.point, Point) needs a kernel for its operand"
        );
        let ad_hoc_face = reify_ir::CompiledExpr::ad_hoc_selector(
            reify_ir::CompiledExpr::literal(reify_ir::Value::String("body".into()), Type::String),
            reify_ir::SelectorKind::Face,
            vec![reify_ir::CompiledExpr::literal(
                reify_ir::Value::String("top".into()),
                Type::String,
            )],
        );
        // `.origin` of the face's Frame is a datum→datum projection, not a
        // feature→datum one, so only the ad-hoc selector inside it needs the
        // kernel.
        let frame_origin =
            reify_ir::CompiledExpr::method_call(ad_hoc_face, "origin".to_string(), vec![], point());
        let distance_ad_hoc = call(
            "distance",
            vec![frame_origin, operand("q", point())],
            Type::length(),
        );
        assert!(
            is_geometry_consumer_call(&distance_ad_hoc),
            "distance((body @ face(\"top\")).origin, Point) needs a kernel for its operand"
        );

        // ── Still consumers: Point operands the kernel-free form refuses ─────
        // reify-stdlib evaluates `distance` only over `Point3<Length>`, so any
        // other Point pair keeps the consumer classification instead of
        // leaving its Undef unreported.
        for (label, a, b) in [
            (
                "distance(Point3<Real>, Point3<Real>)",
                Type::point3(Type::dimensionless_scalar()),
                Type::point3(Type::dimensionless_scalar()),
            ),
            (
                "distance(Point2<Length>, Point2<Length>)",
                Type::point2(Type::length()),
                Type::point2(Type::length()),
            ),
            (
                "distance(Point3<Length>, Point2<Length>)",
                point(),
                Type::point2(Type::length()),
            ),
        ] {
            let expr = call("distance", vec![operand("a", a), operand("b", b)], Type::length());
            assert!(
                is_geometry_consumer_call(&expr),
                "{label} is not the kernel-free form and keeps its classification"
            );
        }
    }

    /// Classifier unit tests for `is_geometry_consumer_call` (task 4651 R1a),
    /// probed by name at arity 0.
    ///
    /// TRUE: typed-consumption-site FunctionCall names (geometry consumers that
    /// require a kernel and emit `EvalUnresolved` when the kernel is absent).
    ///
    /// FALSE: construction sites, kernel-free leaf selector ctors,
    /// composition/named-leaf ctors, list helpers, and non-FunctionCall exprs.
    #[test]
    fn is_geometry_consumer_call_classifier() {
        let fn_call_named = |name: &str| typed_call(name, vec![], reify_core::Type::Bool);

        // ── TRUE: is_geometry_query_call family ───────────────────────────────
        for name in &["volume", "area", "centroid", "bounding_box"] {
            assert!(
                is_geometry_consumer_call(&fn_call_named(name)),
                "expected is_geometry_consumer_call({name}) == true (query family)"
            );
        }
        // ── TRUE: kernel-bearing TopologySelectorHelper consumers ─────────────
        for name in &[
            "adjacent_faces",
            "normal",
            "closest_point",
            "shared_edges",
            "length",
            "perimeter",
            "curvature",
            "center_of_mass",
            "moment_of_inertia",
            "distance",
            "contains",
            "intersects",
            "geo_equiv",
            // task #4759 — relational-walk v2 selectors
            "siblings_of_face",
            "ancestor_faces_of_edge",
            // This arity-0 probe is not `angle`'s kernel-free arity-2 form,
            // which `is_geometry_consumer_call` carves out (task 7394).
            "angle",
        ] {
            assert!(
                is_geometry_consumer_call(&fn_call_named(name)),
                "expected is_geometry_consumer_call({name}) == true (TopologySelectorHelper consumer)"
            );
        }

        // ── FALSE: GEOMETRY_FUNCTION_NAMES constructors ───────────────────────
        for name in &["box", "cylinder", "sphere", "cone"] {
            assert!(
                !is_geometry_consumer_call(&fn_call_named(name)),
                "expected is_geometry_consumer_call({name}) == false (constructor)"
            );
        }
        // ── FALSE: R2b kernel-free leaf selector ctors ────────────────────────
        for name in &[
            "faces",
            "edges",
            "faces_by_normal",
            "edges_by_length",
            "mid_surface",
            "vertices",
            "faces_by_area",
            "edges_parallel_to",
            "edges_at_height",
        ] {
            assert!(
                !is_geometry_consumer_call(&fn_call_named(name)),
                "expected is_geometry_consumer_call({name}) == false (R2b leaf selector ctor)"
            );
        }
        // ── FALSE: composition / named-leaf ctors ─────────────────────────────
        for name in &["union", "face", "edge", "solid_body"] {
            assert!(
                !is_geometry_consumer_call(&fn_call_named(name)),
                "expected is_geometry_consumer_call({name}) == false (composition/named-leaf ctor)"
            );
        }
        // ── FALSE: list helper ────────────────────────────────────────────────
        assert!(
            !is_geometry_consumer_call(&fn_call_named("single")),
            "expected is_geometry_consumer_call(single) == false (list helper)"
        );

        // ── FALSE: non-FunctionCall exprs ─────────────────────────────────────
        let lit = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Real(1.0),
            reify_core::Type::dimensionless_scalar(),
        );
        assert!(
            !is_geometry_consumer_call(&lit),
            "expected is_geometry_consumer_call(Literal) == false"
        );
        let vref = reify_ir::CompiledExpr::value_ref(
            reify_core::ValueCellId::new("S", "x"),
            reify_core::Type::length(),
        );
        assert!(
            !is_geometry_consumer_call(&vref),
            "expected is_geometry_consumer_call(ValueRef) == false"
        );
    }
