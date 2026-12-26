use super::*;

    // ── resolve_selector_target / resolve_symbolic_selector_target tests ─────
    //
    // After R2b task #4653 the target-resolution logic is split into two fns:
    // - `resolve_symbolic_selector_target`: accepts both symbolic (None) and
    //   realized (Some) kernel handles — used ONLY by the shared kernel-free
    //   leaf helper `try_build_kernel_free_leaf_selector`.
    // - `resolve_selector_target`: realized-only wrapper — used by
    //   `try_eval_feature_datum_projection`, `eval_named_leaf_selector_ctor`,
    //   and the build-path AdjacentFaces/SharedEdges arms that need a live handle.
    //
    // The split (amendment pass, suggestion 1) prevents the widening from
    // leaking into build-path callers that depend on the realized-only contract.

    /// (a-sym) Symbolic `Value::GeometryHandle { kernel_handle: None }` yields
    /// `Some(GeometryHandleRef { kernel_handle: None, .. })` from
    /// `resolve_symbolic_selector_target`.
    #[test]
    fn resolve_symbolic_selector_target_accepts_symbolic_none_kernel_handle() {
        use reify_core::identity::{RealizationNodeId, ValueCellId};

        let cell_id = ValueCellId::new("Widget", "body");
        let rr = RealizationNodeId::new("Widget", 0);
        let uvh: [u8; 32] = [0xABu8; 32];
        let symbolic = reify_ir::Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: None, // symbolic — no kernel handle
        };
        let mut values = reify_ir::ValueMap::new();
        values.insert(cell_id.clone(), symbolic);

        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Geometry);

        let result = super::resolve_symbolic_selector_target(&expr, &values);
        let ghr = result.expect(
            "resolve_symbolic_selector_target must return Some(GHR) for a symbolic handle"
        );
        assert_eq!(ghr.realization_ref, rr, "realization_ref must be propagated unchanged");
        assert_eq!(ghr.upstream_values_hash, uvh, "upstream_values_hash must be propagated unchanged");
        assert_eq!(ghr.kernel_handle, None, "kernel_handle must be None (symbolic)");
    }

    /// (a-real-sym) `resolve_selector_target` (realized-only) returns `None`
    /// for a symbolic handle — preserves the pre-R2b realized-only contract for
    /// all existing callers like `try_eval_feature_datum_projection`.
    #[test]
    fn resolve_selector_target_returns_none_for_symbolic_handle() {
        use reify_core::identity::{RealizationNodeId, ValueCellId};

        let cell_id = ValueCellId::new("Widget", "body");
        let rr = RealizationNodeId::new("Widget", 0);
        let uvh: [u8; 32] = [0xCCu8; 32];
        let symbolic = reify_ir::Value::GeometryHandle {
            realization_ref: rr,
            upstream_values_hash: uvh,
            kernel_handle: None, // symbolic
        };
        let mut values = reify_ir::ValueMap::new();
        values.insert(cell_id.clone(), symbolic);

        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Geometry);
        let result = super::resolve_selector_target(&expr, &values);
        assert!(
            result.is_none(),
            "resolve_selector_target (realized-only) must return None for a symbolic handle; \
             got {:?}",
            result
        );
    }

    // ── resolve_feature_arg tests (task 4831, P3β step-5 RED) ─────────────────
    //
    // Mirrors `resolve_symbolic_selector_target`: unwraps a `ValueRef` cell,
    // but expects `Value::Feature(fid)` rather than `Value::GeometryHandle`.

    #[test]
    fn resolve_feature_arg_returns_some_for_value_ref_to_feature() {
        use reify_core::identity::ValueCellId;
        use reify_ir::FeatureId;

        let cell_id = ValueCellId::new("Widget", "f");
        let fid = FeatureId::realization("Widget", 0);
        let mut values = reify_ir::ValueMap::new();
        values.insert(cell_id.clone(), reify_ir::Value::Feature(fid.clone()));

        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Feature);
        let result = super::resolve_feature_arg(&expr, &values);
        assert_eq!(
            result,
            Some(fid),
            "resolve_feature_arg must unwrap Value::Feature(fid) from the referenced cell"
        );
    }

    #[test]
    fn resolve_feature_arg_returns_none_for_value_ref_to_non_feature() {
        use reify_core::identity::ValueCellId;

        let cell_id = ValueCellId::new("Widget", "not_a_feature");
        let mut values = reify_ir::ValueMap::new();
        values.insert(cell_id.clone(), reify_ir::Value::Real(3.0));

        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Feature);
        let result = super::resolve_feature_arg(&expr, &values);
        assert!(
            result.is_none(),
            "resolve_feature_arg must return None when the cell does not hold Value::Feature; \
             got {:?}",
            result
        );
    }

    #[test]
    fn resolve_feature_arg_returns_none_for_non_value_ref_expr() {
        use reify_ir::FeatureId;

        let values = reify_ir::ValueMap::new();
        let expr = reify_ir::CompiledExpr::literal(
            reify_ir::Value::Feature(FeatureId::realization("Widget", 0)),
            reify_core::ty::Type::Feature,
        );
        let result = super::resolve_feature_arg(&expr, &values);
        assert!(
            result.is_none(),
            "resolve_feature_arg must return None for a non-ValueRef expr (mirrors \
             resolve_symbolic_selector_target); got {:?}",
            result
        );
    }

    /// (b) Realized `Value::GeometryHandle { kernel_handle: Some(id) }` must yield
    /// `Some(GeometryHandleRef { kernel_handle: Some(id), .. })`.
    ///
    /// This case already works with the current implementation (the realized
    /// path goes through `resolve_parent_geometry_handle_arg` which unwraps
    /// `Some(kh)` fine). This test pins that the rewrite in step-2 preserves
    /// the realized path.
    #[test]
    fn resolve_selector_target_accepts_realized_some_kernel_handle() {
        use reify_core::identity::{RealizationNodeId, ValueCellId};

        let cell_id = ValueCellId::new("Widget", "body");
        let rr = RealizationNodeId::new("Widget", 0);
        let uvh: [u8; 32] = [0x11u8; 32];
        let kh_id = reify_ir::GeometryHandleId(42);
        let realized = reify_ir::Value::GeometryHandle {
            realization_ref: rr.clone(),
            upstream_values_hash: uvh,
            kernel_handle: Some(kh_id),
        };
        let mut values = reify_ir::ValueMap::new();
        values.insert(cell_id.clone(), realized);

        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Geometry);

        let result = super::resolve_selector_target(&expr, &values);
        let ghr = result.expect("resolve_selector_target must return Some for a realized handle");
        assert_eq!(ghr.realization_ref, rr);
        assert_eq!(ghr.upstream_values_hash, uvh);
        assert_eq!(ghr.kernel_handle, Some(kh_id), "kernel_handle must be Some(42)");
    }

    /// (c) A non-GeometryHandle value (e.g. `Value::Undef`) in the cell must yield `None`
    /// (PRD invariant #2: never partially-construct a selector target).
    #[test]
    fn resolve_selector_target_returns_none_for_non_geometry_handle_cell() {
        use reify_core::identity::ValueCellId;

        let cell_id = ValueCellId::new("Widget", "width");
        let mut values = reify_ir::ValueMap::new();
        values.insert(
            cell_id.clone(),
            reify_ir::Value::Scalar {
                si_value: 0.01,
                dimension: reify_core::DimensionVector::LENGTH,
            },
        );
        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::length());
        let result = super::resolve_selector_target(&expr, &values);
        assert!(
            result.is_none(),
            "must return None for a non-GeometryHandle cell; got {:?}",
            result
        );
    }

    /// (d) A missing cell (no entry in `values`) must yield `None`
    /// (PRD invariant #2).
    #[test]
    fn resolve_selector_target_returns_none_for_missing_cell() {
        use reify_core::identity::ValueCellId;

        let cell_id = ValueCellId::new("Widget", "missing");
        let values = reify_ir::ValueMap::new(); // empty
        let expr = reify_ir::CompiledExpr::value_ref(cell_id, reify_core::ty::Type::Geometry);
        let result = super::resolve_selector_target(&expr, &values);
        assert!(
            result.is_none(),
            "must return None for a missing cell; got {:?}",
            result
        );
    }
