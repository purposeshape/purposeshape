use super::*;
use crate::geometry::{BRepKind, MeshContractMode, StepSchema};
use crate::quantity::Length;

/// A test-fixture `Length` of `m` metres. reify-ir cannot dev-depend on
/// reify-test-support (`tests/dag_invariant.rs`), so this is the crate-local
/// stand-in for `reify_test_support::quantities::metres`.
fn metres(m: f64) -> Length {
    Length::from_metres(m).expect("a finite test length")
}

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
        radius: metres(1.0),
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
        radius: metres(1.0),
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
        radius: metres(1.0),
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
        radius: metres(1.0),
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

/// Minimal `GeometryKernel` impl: the required methods, a no-op `reset`,
/// `no_kernel_capabilities!()` and every flat method's default. The
/// flat-default tests below run against it, and
/// `no_kernel_capabilities_serves_no_capability` pins that it serves no
/// capability.
///
/// We define this locally rather than depending on
/// `reify_test_support::FailingMockGeometryKernel` because `reify-ir`
/// has no `dev-dependency` on `reify-test-support` (and adding one would
/// invert the layering — `reify-test-support` depends on `reify-ir`).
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

/// Task 4744 (mesh-morph β): the two NEW projection trait methods
/// `closest_point_on_shape(handle, point)` and `vertex_point(handle)` must
/// have a not-supported `Err` DEFAULT.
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
    fn ingest_mesh(&mut self, mesh: &ValidatedMesh) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(1000 + mesh.mesh().indices.len() as u64),
            repr: None,
        })
    }
    fn register_mesh_handle(
        &mut self,
        mesh: &ValidatedMesh,
    ) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(2000 + mesh.mesh().indices.len() as u64),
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

    // A closed tetrahedron: 4 triangles, 12 indices.
    let mesh = Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        normals: None,
    }
    .into_validated(0.0, MeshContractMode::Enforce)
    .expect("the closed tetrahedron satisfies the mesh contract");
    let ingested = kernel
        .mesh_ingest()
        .expect("mesh_ingest is served")
        .ingest_mesh(&mesh)
        .expect("the served ingest answers");
    assert_eq!(ingested.id, GeometryHandleId(1012));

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
