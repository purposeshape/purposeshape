use super::*;
use crate::geometry::{BRepKind, StepSchema, VolumeConnectivity};

#[test]
fn geometry_kernel_query_many_default_forwards_to_query() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A minimal in-test `GeometryKernel` that records every `query` call
    /// and replies with a fixed `Value::Real(42.0)`. It implements only the
    /// abstract `query` method — every other trait member uses its
    /// not-supported default or a stub `unimplemented!()` — so we can
    /// observe whether `query_many`'s default delegates to `query` per
    /// element and preserves order. `AtomicUsize` keeps the kernel
    /// `Send + Sync` (a bound the trait requires) without external locks.
    struct CountingKernel {
        query_calls: AtomicUsize,
        reply: Value,
    }

    impl GeometryKernel for CountingKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
            self.query_calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.reply.clone())
        }

        fn export(
            &self,
            _handle: GeometryHandleId,
            _format: ExportFormat,
            _writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn tessellate(
            &self,
            _handle: GeometryHandleId,
            _tolerance: f64,
        ) -> Result<Mesh, TessError> {
            unimplemented!("CountingKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let kernel = CountingKernel {
        query_calls: AtomicUsize::new(0),
        reply: Value::Real(42.0),
    };

    // (1) Two-element batch: returns ordered Values, calls `query` exactly twice.
    let queries = vec![
        GeometryQuery::Volume(GeometryHandleId(1)),
        GeometryQuery::SurfaceArea(GeometryHandleId(2)),
    ];
    let result = kernel
        .query_many(&queries)
        .expect("query_many should succeed");
    assert_eq!(
        result.len(),
        2,
        "query_many should return one Value per query"
    );
    match (&result[0], &result[1]) {
        (Value::Real(a), Value::Real(b)) => {
            assert!((a - 42.0).abs() < 1e-15);
            assert!((b - 42.0).abs() < 1e-15);
        }
        other => panic!("expected two Value::Real(42.0), got {:?}", other),
    }
    assert_eq!(
        kernel.query_calls.load(Ordering::SeqCst),
        2,
        "expected exactly 2 query calls"
    );

    // (2) Empty batch: returns Ok(vec![]) with zero additional `query` calls.
    let result = kernel
        .query_many(&[])
        .expect("empty query_many should succeed");
    assert!(result.is_empty(), "empty batch should return empty Vec");
    assert_eq!(
        kernel.query_calls.load(Ordering::SeqCst),
        2,
        "empty query_many must not call query"
    );
}

#[test]
fn geometry_kernel_query_many_default_fails_fast_on_first_error() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// In-test `GeometryKernel` whose `query` returns `Ok(...)` until the
    /// `fail_after_call` threshold (1-based) is hit, then returns
    /// `QueryError::QueryFailed` for that call. Subsequent calls would
    /// also error if reached, but the trait default's fail-fast collect
    /// must short-circuit before that — the asserted call count proves it.
    struct FailAfterKernel {
        query_calls: AtomicUsize,
        fail_after_call: usize,
        ok_reply: Value,
    }

    impl GeometryKernel for FailAfterKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
            let call_index = self.query_calls.fetch_add(1, Ordering::SeqCst) + 1;
            if call_index >= self.fail_after_call {
                Err(QueryError::QueryFailed(format!(
                    "synthetic failure on call #{}",
                    call_index
                )))
            } else {
                Ok(self.ok_reply.clone())
            }
        }

        fn export(
            &self,
            _handle: GeometryHandleId,
            _format: ExportFormat,
            _writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn tessellate(
            &self,
            _handle: GeometryHandleId,
            _tolerance: f64,
        ) -> Result<Mesh, TessError> {
            unimplemented!("FailAfterKernel only supports query") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    // Three queries; the kernel returns Ok on call #1 and Err on call #2.
    // The default `query_many` must short-circuit at call #2 — never
    // issuing call #3 — and return that error.
    let kernel = FailAfterKernel {
        query_calls: AtomicUsize::new(0),
        fail_after_call: 2,
        ok_reply: Value::Real(1.0),
    };
    let queries = vec![
        GeometryQuery::Volume(GeometryHandleId(1)),
        GeometryQuery::SurfaceArea(GeometryHandleId(2)),
        GeometryQuery::EdgeLength(GeometryHandleId(3)),
    ];
    let err = kernel
        .query_many(&queries)
        .expect_err("query_many must propagate the inner error");
    match err {
        QueryError::QueryFailed(msg) => {
            assert!(
                msg.contains("call #2"),
                "expected fail-fast at call #2, got {:?}",
                msg
            );
        }
        other => panic!("expected QueryFailed, got {:?}", other),
    }
    assert_eq!(
        kernel.query_calls.load(Ordering::SeqCst),
        2,
        "fail-fast must stop after the first Err — call #3 must not be issued"
    );
}

#[test]
fn debug_assert_query_many_invariant_passes_when_lengths_match() {
    // Empty batch: the boundary case most likely to expose an off-by-one
    // bug if the helper's comparison were inverted.
    debug_assert_query_many_invariant(&[] as &[GeometryQuery], &[] as &[Value]);

    // Single-element batch.
    debug_assert_query_many_invariant(
        &[GeometryQuery::Volume(GeometryHandleId(1))],
        &[Value::Real(0.0)],
    );

    // Multi-element batch.
    debug_assert_query_many_invariant(
        &[
            GeometryQuery::Volume(GeometryHandleId(1)),
            GeometryQuery::Volume(GeometryHandleId(2)),
            GeometryQuery::Volume(GeometryHandleId(3)),
        ],
        &[Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)],
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "query_many length invariant")]
fn debug_assert_query_many_invariant_panics_on_length_mismatch() {
    let queries = vec![
        GeometryQuery::Volume(GeometryHandleId(1)),
        GeometryQuery::Volume(GeometryHandleId(2)),
        GeometryQuery::Volume(GeometryHandleId(3)),
    ];
    let reply = vec![Value::Real(0.0), Value::Real(0.0)];
    debug_assert_query_many_invariant(&queries, &reply);
}

#[test]
fn geometry_kernel_execute_with_history_default_returns_none_history() {
    // Verify that the default `execute_with_history` impl on `GeometryKernel`
    // forwards to `execute(op)?` and pairs the resulting handle with
    // `AttributeHistory::None`. Non-OCCT/non-overriding kernels and
    // non-attributable ops must route through this default unchanged.
    struct ExecuteOnlyKernel {
        next_id: u64,
    }

    impl GeometryKernel for ExecuteOnlyKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            let id = self.next_id;
            self.next_id += 1;
            Ok(GeometryHandle {
                id: GeometryHandleId(id),
                repr: Some(BRepKind::Solid),
            })
        }

        fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
            unimplemented!("ExecuteOnlyKernel only supports execute") // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn export(
            &self,
            _handle: GeometryHandleId,
            _format: ExportFormat,
            _writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn tessellate(
            &self,
            _handle: GeometryHandleId,
            _tolerance: f64,
        ) -> Result<Mesh, TessError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let mut kernel = ExecuteOnlyKernel { next_id: 1 };

    // Non-attributable op — expect None.
    let op = GeometryOp::Sphere {
        radius: Value::Real(1.0),
    };
    let (handle, history) = kernel
        .execute_with_history(&op)
        .expect("execute_with_history default must succeed when execute does");
    assert_eq!(handle.id, GeometryHandleId(1));
    assert_eq!(history, AttributeHistory::None);

    // Attributable op (Extrude) — default impl still returns None because
    // the kernel does not override execute_with_history. Overriding kernels
    // (OcctKernelHandle, step-8/10) supply the Extrude/Revolve variant.
    let op = GeometryOp::Extrude {
        profile: GeometryHandleId(99),
        distance: Value::Real(5.0),
    };
    let (handle, history) = kernel
        .execute_with_history(&op)
        .expect("default impl must succeed for any GeometryOp execute supports");
    assert_eq!(handle.id, GeometryHandleId(2));
    assert_eq!(history, AttributeHistory::None);

    // Same for Revolve.
    let op = GeometryOp::Revolve {
        profile: GeometryHandleId(99),
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: std::f64::consts::PI,
    };
    let (handle, history) = kernel.execute_with_history(&op).unwrap();
    assert_eq!(handle.id, GeometryHandleId(3));
    assert_eq!(history, AttributeHistory::None);
}

#[test]
fn geometry_kernel_execute_with_history_default_propagates_execute_error() {
    struct AlwaysFailKernel;

    impl GeometryKernel for AlwaysFailKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed("simulated".into()))
        }

        fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn export(
            &self,
            _handle: GeometryHandleId,
            _format: ExportFormat,
            _writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn tessellate(
            &self,
            _handle: GeometryHandleId,
            _tolerance: f64,
        ) -> Result<Mesh, TessError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let mut kernel = AlwaysFailKernel;
    let op = GeometryOp::Sphere {
        radius: Value::Real(1.0),
    };
    let err = kernel
        .execute_with_history(&op)
        .expect_err("execute_with_history must propagate execute errors");
    match err {
        GeometryError::OperationFailed(msg) => assert!(msg.contains("simulated")),
        other => panic!("expected OperationFailed, got {:?}", other),
    }
}

#[test]
fn geometry_kernel_execute_with_history_default_returns_none_for_sweep_loft_ops() {
    // Verify the default `execute_with_history` impl on `GeometryKernel`
    // still returns AttributeHistory::None for Sweep/Loft ops on
    // non-overriding kernels — task 5b does not change the default.
    struct ExecuteOnlyKernel {
        next_id: u64,
    }

    impl GeometryKernel for ExecuteOnlyKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            let id = self.next_id;
            self.next_id += 1;
            Ok(GeometryHandle {
                id: GeometryHandleId(id),
                repr: Some(BRepKind::Solid),
            })
        }

        fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn export(
            &self,
            _handle: GeometryHandleId,
            _format: ExportFormat,
            _writer: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn tessellate(
            &self,
            _handle: GeometryHandleId,
            _tolerance: f64,
        ) -> Result<Mesh, TessError> {
            unimplemented!() // ptodo:allow exhaustiveness/stub arm - not tracked debt
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let mut kernel = ExecuteOnlyKernel { next_id: 1 };

    let op = GeometryOp::Sweep {
        profile: GeometryHandleId(99),
        path: GeometryHandleId(100),
    };
    let (_handle, history) = kernel
        .execute_with_history(&op)
        .expect("default execute_with_history must succeed");
    assert_eq!(history, AttributeHistory::None);

    let op = GeometryOp::Loft {
        profiles: vec![GeometryHandleId(99), GeometryHandleId(100)],
    };
    let (_handle, history) = kernel
        .execute_with_history(&op)
        .expect("default execute_with_history must succeed");
    assert_eq!(history, AttributeHistory::None);
}

/// Overrides only `execute` and `execute_with_history`, answering each with a
/// different handle, so a controlled default that reached `execute` directly
/// would be told apart from one that forwards to `execute_with_history`.
struct HistoryOnlyKernel;

impl HistoryOnlyKernel {
    const HISTORY_HANDLE: GeometryHandleId = GeometryHandleId(42);

    fn history() -> AttributeHistory {
        AttributeHistory::Extrude(crate::geometry::naming::SweepOpHistoryRecords::default())
    }
}

impl GeometryKernel for HistoryOnlyKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(1),
            repr: Some(BRepKind::Solid),
        })
    }

    fn execute_with_history(
        &mut self,
        _op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        Ok((
            GeometryHandle {
                id: Self::HISTORY_HANDLE,
                repr: Some(BRepKind::Solid),
            },
            Self::history(),
        ))
    }

    fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed("not used by this test".into()))
    }

    fn export(
        &self,
        _h: GeometryHandleId,
        _f: ExportFormat,
        _w: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError("not used by this test".into()))
    }

    fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "not used by this test".into(),
        ))
    }

    fn reset(&mut self) {}

    crate::no_kernel_capabilities!();
}

#[test]
fn execute_with_history_controlled_default_answers_as_execute_with_history() {
    let mut kernel = HistoryOnlyKernel;
    let op = GeometryOp::Sphere {
        radius: Value::Real(1.0),
    };

    let (handle, history) = kernel
        .execute_with_history_controlled(&op, &crate::OpControl::new())
        .expect("the default must answer what execute_with_history does");

    assert_eq!(handle.id, HistoryOnlyKernel::HISTORY_HANDLE);
    assert_eq!(handle.repr, Some(BRepKind::Solid));
    assert_eq!(history, HistoryOnlyKernel::history());
}

#[test]
fn execute_with_history_controlled_default_does_not_itself_refuse_a_cancelled_control() {
    let mut kernel = HistoryOnlyKernel;
    let op = GeometryOp::Sphere {
        radius: Value::Real(1.0),
    };
    let cancelled = crate::OpControl::new();
    cancelled.cancel.cancel();

    let (handle, history) = kernel
        .execute_with_history_controlled(&op, &cancelled)
        .expect(
            "refusing a cancelled control is the kernel's or the caller's job, not the default's",
        );

    assert_eq!(handle.id, HistoryOnlyKernel::HISTORY_HANDLE);
    assert_eq!(history, HistoryOnlyKernel::history());
}

/// Minimal `GeometryKernel` impl that uses every default trait method.
/// Used by `geometry_kernel_default_attribute_hook_returns_none` to pin the
/// PRD line 70 contract that "Fidget/OpenVDB don't implement
/// `KernelAttributeHook` — selectors fall through to computed selectors"
/// is structurally enforced by the trait DEFAULT, not by per-kernel code.
///
/// We define this locally rather than depending on
/// `reify_test_support::FailingMockGeometryKernel` because `reify-types`
/// has no `dev-dependency` on `reify-test-support` (and adding one would
/// invert the layering — `reify-test-support` depends on `reify-types`).
struct DefaultsOnlyKernel;

impl GeometryKernel for DefaultsOnlyKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "not used by this test".into(),
        ))
    }
    fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed("not used by this test".into()))
    }
    fn export(
        &self,
        _h: GeometryHandleId,
        _f: ExportFormat,
        _w: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError("not used by this test".into()))
    }
    fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "not used by this test".into(),
        ))
    }
    crate::no_kernel_capabilities!();

    fn reset(&mut self) {}
}

/// PRD docs/prds/v0_2/persistent-naming-v2.md line 70 says "Fidget/OpenVDB
/// don't implement the trait — selectors over SDF or voxel reps fall
/// through to computed selectors." This contract is structurally enforced
/// by the trait DEFAULT for `attribute_hook()` returning `None`: any kernel
/// that does NOT explicitly override the accessor inherits the `None`
/// fall-through. This test pins the default behaviour against
/// `DefaultsOnlyKernel` (a kernel that overrides nothing), so a future
/// regression that flips the default to `Some(...)` would force the
/// non-overriding kernels (Fidget, OpenVDB, mocks, stubs) to claim a hook
/// they don't implement — and this test fails immediately.
#[test]
fn geometry_kernel_default_attribute_hook_returns_none() {
    let kernel = DefaultsOnlyKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;
    assert!(
        kernel_ref.attribute_hook().is_none(),
        "GeometryKernel::attribute_hook() default must return None — \
         enforces PRD line 70 'Fidget/OpenVDB selectors fall through to computed selectors' \
         without per-kernel opt-out code",
    );
}

/// Mirror of `extract_edges` / `extract_faces` default-impl test (PRD task α):
/// any kernel that does NOT explicitly override `extract_vertices` must
/// inherit the trait default and return `Err(QueryError::QueryFailed(_))`.
/// The exact message text is informational and not part of the public contract —
/// callers that need to branch on "topology extraction unsupported" should use
/// a dedicated `QueryError` variant rather than substring matching.
#[test]
fn default_geometry_kernel_extract_vertices_returns_topology_not_supported_error() {
    let mut kernel = DefaultsOnlyKernel;
    let result = kernel.extract_vertices(GeometryHandleId(1));
    assert!(
        matches!(result, Err(QueryError::QueryFailed(_))),
        "expected Err(QueryError::QueryFailed(_)), got: {result:?}",
    );
}

/// Mirror of the `extract_edges` / `extract_vertices` default-impl tests
/// (realization-read task γ): any kernel that does NOT explicitly override
/// `volume_mesh` must inherit the trait default and return
/// `Err(QueryError::QueryFailed(_))`. The absence of an override IS the
/// "volume-mesh projection not supported by this kernel" contract, so
/// stubs / non-gmsh kernels degrade honestly (content None + diagnostic at
/// the projection site) rather than panicking. The exact message text is
/// informational and not part of the public contract.
#[test]
fn volume_mesh_default_is_unsupported_err() {
    let kernel = DefaultsOnlyKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;
    let result = kernel_ref.volume_mesh(GeometryHandleId(1));
    assert!(
        matches!(result, Err(QueryError::QueryFailed(_))),
        "expected Err(QueryError::QueryFailed(_)) from the default \
         volume_mesh impl, got: {result:?}",
    );
}

/// Task 4743 (VolumeMesh realization α): the two new VolumeMesh-PRODUCTION
/// trait methods (`mesh_surface_to_volume` produces a tet VolumeMesh value;
/// `store_volume_mesh` stores it and mints the read-back handle) must have a
/// not-supported `Err` DEFAULT, mirroring the `ingest_mesh` / `volume_mesh`
/// additive-default pattern. The engine's execute call edge consumes these
/// through `&mut dyn GeometryKernel`, so the absence of an override IS the
/// "this kernel cannot produce volume meshes" contract — any non-gmsh kernel
/// (mocks, stubs, OCCT, Fidget, OpenVDB, Manifold) inherits the default and
/// the call edge degrades honestly (diagnostic, never panic). The exact
/// message text is informational and not part of the public contract.
#[test]
fn volume_mesh_production_defaults_are_unsupported_err() {
    let kernel = DefaultsOnlyKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;

    // (a) mesh_surface_to_volume default → Err(GeometryError::_)
    let surface = Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    };
    let produced = kernel_ref.mesh_surface_to_volume(&surface, ElementOrderTag::P1);
    assert!(
        matches!(produced, Err(GeometryError::OperationFailed(_))),
        "expected Err(GeometryError::OperationFailed(_)) from the default \
         mesh_surface_to_volume impl, got: {produced:?}",
    );

    // (b) store_volume_mesh default → Err(GeometryError::_)
    let vm = VolumeMesh {
        vertices: vec![
            0.0, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
            0.0, 0.0, 1.0, // v3
        ],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    let stored = kernel_ref.store_volume_mesh(vm);
    assert!(
        matches!(stored, Err(GeometryError::OperationFailed(_))),
        "expected Err(GeometryError::OperationFailed(_)) from the default \
         store_volume_mesh impl, got: {stored:?}",
    );
}

/// Task 4092 (face-selector boundary conditions): the new attributed
/// VolumeMesh-PRODUCTION trait method
/// `mesh_surface_to_volume_attributed(surface, order, face_anchors,
/// match_tolerance)` must have a not-supported `Err` DEFAULT, mirroring the
/// `mesh_surface_to_volume` / `store_volume_mesh` additive-default pattern.
/// The engine realization edge consumes it through `&dyn GeometryKernel`
/// (reify-eval has gmsh only as a dev-dep), so the absence of an override IS
/// the "this kernel cannot produce attributed volume meshes" contract — any
/// non-gmsh kernel inherits the default and the call edge degrades honestly
/// to the plain producer (boundary None). The signature names only reify-ir
/// types (`Mesh`, `ElementOrderTag`, `GeometryHandleId`, `VolumeMesh`) so
/// the trait object call is reachable across the dev-dep boundary. The exact
/// message text is informational and not part of the public contract.
#[test]
fn mesh_surface_to_volume_attributed_default_is_unsupported_err() {
    let kernel = DefaultsOnlyKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;

    let surface = Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    };
    let face_anchors: &[(GeometryHandleId, [f64; 3])] =
        &[(GeometryHandleId(1), [0.5, 0.5, 0.0])];
    let produced = kernel_ref.mesh_surface_to_volume_attributed(
        &surface,
        ElementOrderTag::P1,
        face_anchors,
        1e-6,
    );
    assert!(
        matches!(produced, Err(GeometryError::OperationFailed(_))),
        "expected Err(GeometryError::OperationFailed(_)) from the default \
         mesh_surface_to_volume_attributed impl, got: {produced:?}",
    );
}

/// Task 4744 (mesh-morph β): the two NEW projection trait methods
/// `closest_point_on_shape(handle, point)` and `vertex_point(handle)` must
/// have a not-supported `Err` DEFAULT, mirroring the
/// `mesh_surface_to_volume` / `store_volume_mesh` additive-default pattern.
/// These are OcctKernel-INHERENT today (lib.rs); lifting them onto the trait
/// (default Err, occt/stub override) gives reify-mesh-morph an
/// engine-nameable projection capability it can drive through
/// `&dyn GeometryKernel` (the morphed BRep's OCCT kernel) WITHOUT naming
/// OcctKernel — the cycle-free path for projecting boundary nodes onto the
/// new BRep. Any kernel that does not override them inherits the
/// honest-absence default. The exact message text is informational and not
/// part of the public contract.
#[test]
fn projection_query_defaults_are_unsupported_err() {
    let kernel = DefaultsOnlyKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;

    // (a) closest_point_on_shape default → Err(QueryError::_)
    let closest =
        kernel_ref.closest_point_on_shape(GeometryHandleId(1), [0.5, 0.5, 0.5]);
    assert!(
        matches!(closest, Err(QueryError::QueryFailed(_))),
        "expected Err(QueryError::QueryFailed(_)) from the default \
         closest_point_on_shape impl, got: {closest:?}",
    );

    // (b) vertex_point default → Err(QueryError::_)
    let vtx = kernel_ref.vertex_point(GeometryHandleId(2));
    assert!(
        matches!(vtx, Err(QueryError::QueryFailed(_))),
        "expected Err(QueryError::QueryFailed(_)) from the default \
         vertex_point impl, got: {vtx:?}",
    );
}

/// A kernel that DOES override `volume_mesh` returns `Ok(VolumeMesh)`; the
/// returned payload's `element_order` and `tet_indices` round-trip through
/// the trait-object call unchanged. This pins the override seam that the
/// real `GmshKernel` (store-backed) and the content-capable test mocks use
/// to drive the VolumeMesh projection arm.
#[test]
fn volume_mesh_override_returns_ok() {
    /// Minimal kernel overriding only `volume_mesh` (plus the four required
    /// methods) to return a canned single-P1-tet mesh.
    struct VolumeMeshOverrideKernel;

    impl GeometryKernel for VolumeMeshOverrideKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed(
                "not used by this test".into(),
            ))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("not used by this test".into()))
        }
        fn export(
            &self,
            _h: GeometryHandleId,
            _f: ExportFormat,
            _w: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            Err(ExportError::FormatError("not used by this test".into()))
        }
        fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed(
                "not used by this test".into(),
            ))
        }
        fn volume_mesh(&self, _handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
            Ok(VolumeMesh {
                vertices: vec![
                    0.0, 0.0, 0.0, // v0
                    1.0, 0.0, 0.0, // v1
                    0.0, 1.0, 0.0, // v2
                    0.0, 0.0, 1.0, // v3
                ],
                connectivity: VolumeConnectivity::Tet {
                    indices: vec![0, 1, 2, 3],
                    order: ElementOrderTag::P1,
                },
                normals: None,
                boundary: None,
            })
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let kernel = VolumeMeshOverrideKernel;
    let kernel_ref: &dyn GeometryKernel = &kernel;
    let vm = kernel_ref
        .volume_mesh(GeometryHandleId(7))
        .expect("override must return Ok(VolumeMesh)");
    assert_eq!(
        vm.element_order(),
        Some(ElementOrderTag::P1),
        "element_order must round-trip through the trait-object call"
    );
    assert_eq!(
        vm.tet_indices(),
        Some(&[0u32, 1, 2, 3][..]),
        "tet_indices must round-trip through the trait-object call"
    );
    assert_eq!(
        vm.tet_indices().expect("tet mesh has tet_indices").len() % 4,
        0,
        "a P1 tet mesh has a multiple-of-4 index count"
    );
}

/// RED step-1 (task 4190): the default `execute_split` impl on
/// `GeometryKernel` must return `Err(GeometryError::OperationFailed(_))`.
///
/// `DefaultsOnlyKernel` overrides nothing, so it inherits the default.
/// Mirrors the pattern of `default_geometry_kernel_extract_vertices_returns_topology_not_supported_error`
/// but for `execute_split`.
///
/// RED until step-2 adds `GeometryKernel::execute_split` with a default Err impl.
#[test]
fn default_geometry_kernel_execute_split_returns_operation_failed_error() {
    let op = GeometryOp::Split {
        target: GeometryHandleId(1),
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    };
    let mut kernel = DefaultsOnlyKernel;
    let result = kernel.execute_split(&op);
    assert!(
        matches!(result, Err(GeometryError::OperationFailed(_))),
        "expected Err(GeometryError::OperationFailed(_)), got: {result:?}",
    );
}

/// Pins the trait-object branch of `ingest_mesh`'s default impl: when
/// called through a `Box<dyn GeometryKernel>`, `type_name::<Self>()`
/// resolves to `"dyn GeometryKernel"` rather than the concrete kernel
/// name.  The observable contract the executor cares about is that the
/// error payload still contains "does not accept Mesh inputs".
#[test]
fn ingest_mesh_default_returns_does_not_accept_via_trait_object() {
    struct StubKernel;
    impl GeometryKernel for StubKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed("stub".into()))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("stub".into()))
        }
        fn export(
            &self,
            _h: GeometryHandleId,
            _f: ExportFormat,
            _w: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            Err(ExportError::FormatError("stub".into()))
        }
        fn tessellate(
            &self,
            _h: GeometryHandleId,
            _t: f64,
        ) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed("stub".into()))
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    let mut boxed: Box<dyn GeometryKernel> = Box::new(StubKernel);
    let mesh = Mesh { vertices: vec![], indices: vec![], normals: None };
    match boxed.ingest_mesh(&mesh) {
        Err(GeometryError::OperationFailed(msg)) => {
            assert!(
                msg.contains("does not accept Mesh inputs"),
                "error payload must contain 'does not accept Mesh inputs'; got: {msg:?}",
            );
        }
        other => panic!(
            "expected Err(OperationFailed(_)) from trait-object ingest_mesh; got {other:?}"
        ),
    }
}

/// RED (task 6560, step-1) — the DEFAULT body of
/// `GeometryKernel::ingest_mesh_at_resolution` delegates to
/// [`GeometryKernel::ingest_mesh`] with the mesh unmodified, and the method
/// stays object-safe.
///
/// That is the compile-time contract keeping every other kernel, stub and
/// mock in the workspace unchanged: a kernel that cannot honour a
/// resolution request simply never overrides the method, and the delegation
/// makes the request a no-op rather than a hard error. `OpenVdbKernel` is
/// the only kernel that overrides it (task 6560, step-8);
/// `reify_geometry::SingleKernelHolder` also overrides it, as a pure
/// delegating pass-through (step-12).
///
/// `VoxelResolution`'s own `Copy`/`PartialEq`/`Debug` derives are exercised
/// by the bindings and assertions below rather than asserted separately —
/// pinning what `#[derive]` expands to would test rustc, not this crate.
#[test]
fn ingest_mesh_at_resolution_default_delegates_to_ingest_mesh() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// In-test kernel that overrides ONLY `ingest_mesh`: it counts calls
    /// and records the vertex count of the mesh it was handed, returning
    /// a handle whose id encodes the call ordinal. Every other trait
    /// member uses the not-supported default or a stub error, following
    /// the in-file `CountingKernel` / `StubKernel` shape.
    struct RecordingIngestKernel {
        ingest_calls: AtomicUsize,
        last_vertex_len: AtomicUsize,
    }

    impl GeometryKernel for RecordingIngestKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed("stub".into()))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("stub".into()))
        }
        fn export(
            &self,
            _h: GeometryHandleId,
            _f: ExportFormat,
            _w: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            Err(ExportError::FormatError("stub".into()))
        }
        fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed("stub".into()))
        }
        fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
            let ordinal = self.ingest_calls.fetch_add(1, Ordering::SeqCst) + 1;
            self.last_vertex_len
                .store(mesh.vertices.len(), Ordering::SeqCst);
            Ok(GeometryHandle {
                id: GeometryHandleId(ordinal as u64),
                repr: None,
            })
        }

        fn reset(&mut self) {}

        crate::no_kernel_capabilities!();
    }

    // One request of each variant. Binding all three by value and reusing
    // them in the loop below is what keeps `Copy` compile-enforced.
    let honest: VoxelResolution = VoxelResolution::HonestFloor;
    let target = VoxelResolution::TargetVoxelSize(0.25);
    let feature = VoxelResolution::MinFeature(1.0);
    assert_ne!(
        VoxelResolution::MinFeature(1.0),
        VoxelResolution::MinFeature(2.0),
        "the payload must participate in equality, or a resolution log \
         cannot tell two requests apart"
    );

    // The default body delegates to `ingest_mesh`, ignoring the resolution.
    let mut kernel = RecordingIngestKernel {
        ingest_calls: AtomicUsize::new(0),
        last_vertex_len: AtomicUsize::new(0),
    };
    let mesh = Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    };

    for (i, resolution) in [honest, target, feature].into_iter().enumerate() {
        let handle = kernel
            .ingest_mesh_at_resolution(&mesh, resolution)
            .unwrap_or_else(|e| panic!("default must delegate to ingest_mesh; got {e:?}"));
        assert_eq!(
            kernel.ingest_calls.load(Ordering::SeqCst),
            i + 1,
            "each ingest_mesh_at_resolution call must reach ingest_mesh exactly once \
             (resolution {resolution:?})"
        );
        assert_eq!(
            handle.id,
            GeometryHandleId((i + 1) as u64),
            "the handle must be exactly what ingest_mesh returned"
        );
        assert_eq!(
            kernel.last_vertex_len.load(Ordering::SeqCst),
            9,
            "the mesh must be forwarded unmodified"
        );
    }

    // The seam is object-safe: reachable through `Box<dyn GeometryKernel>`.
    let mut boxed: Box<dyn GeometryKernel> = Box::new(RecordingIngestKernel {
        ingest_calls: AtomicUsize::new(0),
        last_vertex_len: AtomicUsize::new(0),
    });
    assert!(
        boxed
            .ingest_mesh_at_resolution(&mesh, VoxelResolution::MinFeature(1.0))
            .is_ok(),
        "ingest_mesh_at_resolution must remain callable through a trait object"
    );
}

/// Default `densify_grid_to_sampled` returns `Err(QueryError::QueryFailed(_))`
/// when called through a trait object on a kernel that does not override it.
///
/// Mirrors the `ingest_mesh_default_returns_does_not_accept_via_trait_object`
/// pattern.  Pins realization-read-api.md §3.3 (δ): kernels that never set up
/// a voxel grid must propagate honest failure, not panic or silently return a
/// fabricated field.
#[test]
fn densify_grid_to_sampled_default_returns_query_failed_via_trait_object() {
    let mut boxed: Box<dyn GeometryKernel> = Box::new(DefaultsOnlyKernel);
    let result = boxed.densify_grid_to_sampled(GeometryHandleId(1));
    assert!(
        matches!(result, Err(QueryError::QueryFailed(_))),
        "expected Err(QueryError::QueryFailed(_)) from default \
         densify_grid_to_sampled; got: {result:?}",
    );
}

/// A minimal kernel that only implements the required `export`: it writes
/// a deterministic marker so the default `export_with_options` delegation
/// can be proven byte-for-byte. It does NOT override
/// `export_with_options`, so it exercises the trait DEFAULT.
struct EchoExportKernel;

impl GeometryKernel for EchoExportKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "not used by this test".into(),
        ))
    }
    fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed("not used by this test".into()))
    }
    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        // Deterministic, input-dependent bytes so delegation is provable.
        write!(writer, "EXPORT:{:?}:{}", format, handle.0)
            .map_err(|e| ExportError::IoError(e.to_string()))
    }
    fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "not used by this test".into(),
        ))
    }

    fn reset(&mut self) {}

    crate::no_kernel_capabilities!();
}

/// The trait DEFAULT `export_with_options` must delegate to `export`:
/// it writes exactly the bytes a plain `export` writes and returns an
/// empty `Vec<ExportWarning>` (no kernel knows about options unless it
/// overrides the method). This is what keeps every non-OCCT kernel
/// (manifold, openvdb, mocks, GUI) compiling unchanged.
#[test]
fn default_export_with_options_delegates_to_export() {
    let kernel = EchoExportKernel;
    let handle = GeometryHandleId(7);
    let format = ExportFormat::Step;

    // Reference bytes from the plain `export`.
    let mut expected = Vec::new();
    kernel.export(handle, format, &mut expected).unwrap();

    // The default `export_with_options` must produce the same bytes and
    // no warnings, ignoring the supplied options.
    let mut actual = Vec::new();
    let warnings = kernel
        .export_with_options(handle, format, &ExportOptions::default(), &mut actual)
        .unwrap();

    assert_eq!(actual, expected, "default delegation must write identical bytes");
    assert!(warnings.is_empty(), "default delegation must return no warnings");

    // A non-default schema is likewise ignored by the default impl.
    let mut actual_ap203 = Vec::new();
    let warnings_ap203 = kernel
        .export_with_options(
            handle,
            format,
            &ExportOptions { step_schema: StepSchema::Ap203, ..ExportOptions::default() },
            &mut actual_ap203,
        )
        .unwrap();
    assert_eq!(
        actual_ap203, expected,
        "default impl ignores options entirely — bytes are schema-independent"
    );
    assert!(warnings_ap203.is_empty());
}

/// `no_kernel_capabilities!()` answers `None` from every accessor, so the
/// kernel serves no capability.
#[test]
fn no_kernel_capabilities_serves_no_capability() {
    use strum::IntoEnumIterator;

    let mut kernel = DefaultsOnlyKernel;
    let served: Vec<KernelCapability> = KernelCapability::iter()
        .filter(|&capability| has_capability(&mut kernel, capability))
        .collect();
    assert!(
        served.is_empty(),
        "no_kernel_capabilities!() must answer None from every accessor; served {served:?}"
    );
}

/// Serves one `&self` capability and one `&mut self` capability, and answers
/// through each with argument-derived values.
struct TwoCapabilityKernel;

impl GeometryKernel for TwoCapabilityKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed("not used by this test".into()))
    }
    fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed("not used by this test".into()))
    }
    fn export(
        &self,
        _h: GeometryHandleId,
        _f: ExportFormat,
        _w: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError("not used by this test".into()))
    }
    fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed("not used by this test".into()))
    }
    fn topology_tessellation(&self) -> Option<&dyn TopologyTessellation> {
        Some(self)
    }
    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        Some(self)
    }
    crate::no_kernel_capabilities!(
        topology_extraction,
        multi_body,
        op_history,
        voxelization,
        shape_release,
        voxel_surfacing,
        volume_meshing,
        brep_probe,
        batch_query,
        optioned_export,
        attribute_hook
    );

    fn reset(&mut self) {}
}

impl TopologyTessellation for TwoCapabilityKernel {
    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        Err(GeometryError::OperationFailed(format!(
            "two-capability tessellation of {} at {tolerance}",
            handle.0
        )))
    }
}

impl MeshIngest for TwoCapabilityKernel {
    fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(1000 + mesh.indices.len() as u64),
            repr: None,
        })
    }
    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(2000 + mesh.indices.len() as u64),
            repr: None,
        })
    }
}

#[test]
fn has_capability_reports_exactly_the_accessors_a_kernel_serves() {
    use std::collections::BTreeSet;
    use strum::IntoEnumIterator;

    let mut kernel = TwoCapabilityKernel;
    let served: BTreeSet<KernelCapability> = KernelCapability::iter()
        .filter(|&capability| has_capability(&mut kernel, capability))
        .collect();
    assert_eq!(
        served,
        BTreeSet::from([KernelCapability::TopologyTessellation, KernelCapability::MeshIngest]),
    );

    let mesh = Mesh { vertices: vec![], indices: vec![0, 1, 2], normals: None };
    let ingested = kernel
        .mesh_ingest()
        .expect("mesh_ingest is served")
        .ingest_mesh(&mesh)
        .expect("the served ingest answers");
    assert_eq!(ingested.id, GeometryHandleId(1003));

    let tessellated = kernel
        .topology_tessellation()
        .expect("topology_tessellation is served")
        .tessellate_with_topology(GeometryHandleId(7), 0.5);
    assert!(
        matches!(
            &tessellated,
            Err(GeometryError::OperationFailed(msg)) if msg == "two-capability tessellation of 7 at 0.5"
        ),
        "got {tessellated:?}",
    );
}
