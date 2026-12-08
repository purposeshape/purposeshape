//! Self-tests of the contract suite: fixture kernels that each break one
//! rule, and an instantiation of `assert_kernel_contract!` per arm.

use reify_ir::{ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value};

use crate::panic_capture::panic_message_of;

const STUB_MSG: &str = "TestStub kernel not available — fixture only";

/// Run `f`, a negative self-test's call that must panic, and assert the
/// panic message contains `fragment`, pinning the test to the *intended*
/// assertion's panic rather than merely "something panicked". Without
/// this, a future edit that makes an unrelated assertion fire first would
/// leave these tests green while no longer verifying the property they
/// claim to.
#[track_caller]
fn assert_panic_contains<R>(fragment: &str, f: impl FnOnce() -> R) {
    let message = panic_message_of(f);
    assert!(
        message.contains(fragment),
        "expected panic message to contain {:?}, got {:?}",
        fragment,
        message
    );
}

/// Generates a `GeometryKernel` impl whose `execute`/`query`/`export`/
/// `tessellate` all return the stub error shape carrying `$msg`
/// (`OperationFailed`/`QueryFailed`/`FormatError`/`TessellationFailed`
/// respectively). An optional `extra { .. }` block is spliced into the
/// same `impl`, so a fixture that only needs to add or override
/// `query_many`/`extract_*` (e.g. `WrongLengthQueryManyKernel` below)
/// doesn't have to repeat the four baseline bodies.
///
/// Fixtures that must diverge on one of the four baseline methods
/// themselves — not just their message — don't fit this shape and
/// stay hand-written: `AcceptsDanglingKernel` (all four return `Ok`),
/// `WrongTaxonomyStub` (`execute` returns the wrong variant), and
/// `TestRealKernel` (stateful handle validity, not all-error).
macro_rules! impl_all_error_kernel {
    ($ty:ty, $msg:expr $(, extra { $($extra:tt)* })?) => {
        impl GeometryKernel for $ty {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed(($msg).into()))
            }

            fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
                Err(QueryError::QueryFailed(($msg).into()))
            }

            fn export(
                &self,
                _handle: GeometryHandleId,
                _format: ExportFormat,
                _writer: &mut dyn std::io::Write,
            ) -> Result<(), ExportError> {
                Err(ExportError::FormatError(($msg).into()))
            }

            fn tessellate(
                &self,
                _handle: GeometryHandleId,
                _tolerance: f64,
            ) -> Result<Mesh, TessError> {
                Err(TessError::TessellationFailed(($msg).into()))
            }

            $($($extra)*)?
        }
    };
}

/// Minimal all-error kernel driving the helper self-tests below.
struct TestStubKernel {
    _private: (),
}

impl TestStubKernel {
    fn new() -> Self {
        Self { _private: () }
    }
}

impl_all_error_kernel!(TestStubKernel, STUB_MSG);

/// All-error kernel whose `query_many` override violates the length
/// invariant by always returning an empty `Vec`, regardless of how
/// many queries were passed in.
struct WrongLengthQueryManyKernel;

impl_all_error_kernel!(WrongLengthQueryManyKernel, STUB_MSG, extra {
    fn query_many(&self, _queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        Ok(Vec::new())
    }
});

#[test]
fn core_passes_query_many_on_conforming_kernel() {
    // TestStubKernel inherits the trait default `query_many`, which
    // trivially preserves the length invariant — must not panic.
    super::core::assert_query_many_length_invariant(
        &TestStubKernel::new(),
        &GeometryQuery::Volume(GeometryHandleId(1)),
    );
}

#[test]
fn core_catches_query_many_wrong_length() {
    // WrongLengthQueryManyKernel always returns an empty Vec — must panic.
    assert_panic_contains("query_many on", || {
        super::core::assert_query_many_length_invariant(
            &WrongLengthQueryManyKernel,
            &GeometryQuery::Volume(GeometryHandleId(1)),
        );
    });
}

/// All-error kernel whose `query_many` returns a length-correct but
/// content-divergent result for a single-element batch:
/// `query_many(&[q])` returns `Ok(vec![Value::Real(42.0)])`, while the
/// equivalent `query(&q)` call returns `Err(_)` (inherited from
/// [`impl_all_error_kernel!`]). `WrongLengthQueryManyKernel` above
/// panics on the earlier length check and never reaches the
/// single-vs-many agreement `assert_eq!`, so this fixture isolates it:
/// same length (1), disagreeing content.
struct DivergentSingleQueryManyKernel;

impl_all_error_kernel!(DivergentSingleQueryManyKernel, STUB_MSG, extra {
    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        match queries.len() {
            0 => Ok(Vec::new()),
            1 => Ok(vec![Value::Real(42.0)]),
            _ => Err(QueryError::QueryFailed(STUB_MSG.into())),
        }
    }
});

#[test]
fn core_catches_query_many_single_batch_divergence() {
    // DivergentSingleQueryManyKernel's query_many(&[q]) returns
    // Ok(42.0) while query(&q) returns Err(_) — same length, wrong
    // content — must panic on the agreement check specifically.
    assert_panic_contains("query_many(&[q]) must agree with query(&q)", || {
        super::core::assert_query_many_length_invariant(
            &DivergentSingleQueryManyKernel,
            &GeometryQuery::Volume(GeometryHandleId(1)),
        );
    });
}

/// Kernel whose per-element `query` always succeeds (models a kernel
/// for which `probe` is valid), but whose `query_many` override
/// incorrectly returns `Err` for a non-empty batch. Used to prove the
/// `Err(_) if !probe_queries_succeed` guard in
/// [`assert_query_many_length_invariant`] actually restricts the
/// tolerated-`Err` branch to an *invalid* probe:
/// `WrongLengthQueryManyKernel` above only ever exercises that guard
/// with an invalid probe (its `query` always errors too), so a
/// regression that dropped the `!probe_queries_succeed` condition —
/// silently tolerating `Err` from `query_many` even when the probe is
/// valid — would ship undetected without this fixture.
struct ErroringQueryManyWithValidProbeKernel;

impl GeometryKernel for ErroringQueryManyWithValidProbeKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(STUB_MSG.into()))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Ok(Value::Real(1.0))
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        if queries.is_empty() {
            Ok(Vec::new())
        } else {
            Err(QueryError::QueryFailed(STUB_MSG.into()))
        }
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(STUB_MSG.into()))
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(STUB_MSG.into()))
    }
}

#[test]
fn core_catches_query_many_err_with_a_valid_probe() {
    // query(probe) succeeds, but query_many on a 2-element batch of
    // the same query wrongly returns Err — the guard must not
    // tolerate this, since the probe is valid.
    assert_panic_contains("query_many on 2 queries must return", || {
        super::core::assert_query_many_length_invariant(
            &ErroringQueryManyWithValidProbeKernel,
            &GeometryQuery::Volume(GeometryHandleId(1)),
        );
    });
}

/// Kernel that answers `SurfaceArea` but not `Volume`, and whose
/// `query_many` errors on every non-empty batch. Under a probe of
/// `SurfaceArea` the batch error must be caught; were the helper to probe
/// a hard-coded `Volume` instead, `query` would err too, the batch error
/// would be tolerated, and this kernel would pass.
struct AnswersOnlySurfaceAreaKernel;

impl GeometryKernel for AnswersOnlySurfaceAreaKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(STUB_MSG.into()))
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        match query {
            GeometryQuery::SurfaceArea(_) => Ok(Value::Real(1.0)),
            _ => Err(QueryError::QueryFailed(STUB_MSG.into())),
        }
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        if queries.is_empty() {
            Ok(Vec::new())
        } else {
            Err(QueryError::QueryFailed(STUB_MSG.into()))
        }
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(STUB_MSG.into()))
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(STUB_MSG.into()))
    }
}

#[test]
fn core_catches_query_many_err_on_the_declared_probe() {
    assert_panic_contains("query_many on 2 queries must return", || {
        super::core::assert_query_many_length_invariant(
            &AnswersOnlySurfaceAreaKernel,
            &GeometryQuery::SurfaceArea(GeometryHandleId(1)),
        );
    });
}

#[test]
fn core_catches_fixture_mint_failure() {
    assert_panic_contains("fixture must mint a live handle on a fresh kernel", || {
        super::core::mint_fixture_handle(&mut TestRealKernel::new(), |_| {
            Err(GeometryError::OperationFailed("fixture refused".into()))
        });
    });
}

#[test]
fn core_catches_probe_unanswered_on_fixture_handle() {
    let mut kernel = TestRealKernel::new();
    let handle = super::core::mint_fixture_handle(&mut kernel, |k| k.execute(&ten_unit_box()));
    // TestRealKernel models only Volume and SurfaceArea, so a Centroid
    // probe errs on a handle it did mint.
    assert_panic_contains("must answer Ok on the fixture handle", || {
        super::core::assert_fixture_answers_probe(&kernel, &GeometryQuery::Centroid(handle));
    });
}

/// All-error kernel whose `extract_edges`/`extract_faces`/`extract_vertices`
/// each mint a fresh id on every call, violating the determinism the real
/// contract requires (idempotent per parent handle).
struct UnstableExtractKernel {
    counter: u64,
}

impl UnstableExtractKernel {
    fn new() -> Self {
        Self { counter: 0 }
    }

    fn next_id(&mut self) -> GeometryHandleId {
        let id = self.counter;
        self.counter += 1;
        GeometryHandleId(id)
    }
}

impl_all_error_kernel!(UnstableExtractKernel, STUB_MSG, extra {
    fn extract_edges(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![self.next_id()])
    }

    fn extract_faces(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![self.next_id()])
    }

    fn extract_vertices(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![self.next_id()])
    }
});

#[test]
fn core_passes_extract_determinism_on_conforming_kernel() {
    // TestStubKernel inherits the trait default extract_*, which always
    // returns the same Err — must not panic.
    super::core::assert_extract_determinism(&mut TestStubKernel::new(), GeometryHandleId(1));
}

#[test]
fn core_catches_unstable_extract() {
    // UnstableExtractKernel mints a fresh id every call — must panic.
    assert_panic_contains("extract_edges must be idempotent", || {
        super::core::assert_extract_determinism(
            &mut UnstableExtractKernel::new(),
            GeometryHandleId(1),
        );
    });
}

/// Kernel that silently accepts any handle — including one it never
/// produced via `execute` — instead of reporting it as invalid. Models
/// a kernel that skips handle validation entirely.
struct AcceptsDanglingKernel;

impl GeometryKernel for AcceptsDanglingKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(0),
            repr: None,
        })
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Ok(Value::Real(0.0))
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Ok(())
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        Ok(Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            normals: None,
        })
    }
}

#[test]
fn core_passes_dangling_is_err_on_all_error_kernel() {
    // TestStubKernel errors unconditionally, including for a dangling
    // handle — must not panic.
    super::core::assert_dangling_handle_is_err(&mut TestStubKernel::new(), GeometryHandleId(999));
}

#[test]
fn core_catches_dangling_accepted_on_execute() {
    // AcceptsDanglingKernel returns Ok for a handle it never created — must panic.
    assert_panic_contains("execute on a dangling handle", || {
        super::core::assert_dangling_handle_is_err(&mut AcceptsDanglingKernel, GeometryHandleId(999));
    });
}

/// Which single handle-taking method (besides `execute`, which always
/// errors) [`AcceptsDanglingOnlyAt`] accepts a dangling handle on.
enum DanglingAcceptPoint {
    Query,
    Export,
    Tessellate,
}

/// Kernel that errors on `execute` and on every handle-taking method
/// except the single one named by its [`DanglingAcceptPoint`], which
/// it silently accepts (`Ok`) even for a dangling handle.
/// `AcceptsDanglingKernel` above accepts on all four methods, so
/// [`assert_dangling_handle_is_err`]'s negative self-test using it
/// only ever reaches the `execute` panic arm — a bug in the
/// query/export/tessellate detection would ship undetected. This
/// fixture isolates each remaining branch: erroring everywhere but
/// the one method under test forces
/// [`assert_dangling_handle_is_err`] to walk past the earlier
/// method(s) to reach it.
struct AcceptsDanglingOnlyAt(DanglingAcceptPoint);

impl GeometryKernel for AcceptsDanglingOnlyAt {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(STUB_MSG.into()))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        if matches!(self.0, DanglingAcceptPoint::Query) {
            Ok(Value::Real(0.0))
        } else {
            Err(QueryError::QueryFailed(STUB_MSG.into()))
        }
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        if matches!(self.0, DanglingAcceptPoint::Export) {
            Ok(())
        } else {
            Err(ExportError::FormatError(STUB_MSG.into()))
        }
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        if matches!(self.0, DanglingAcceptPoint::Tessellate) {
            Ok(Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                normals: None,
            })
        } else {
            Err(TessError::TessellationFailed(STUB_MSG.into()))
        }
    }
}

#[test]
fn core_catches_dangling_accepted_on_query() {
    // Isolate the `query` branch: execute errors, query wrongly accepts.
    assert_panic_contains("query on a dangling handle", || {
        super::core::assert_dangling_handle_is_err(
            &mut AcceptsDanglingOnlyAt(DanglingAcceptPoint::Query),
            GeometryHandleId(999),
        );
    });
}

#[test]
fn core_catches_dangling_accepted_on_export() {
    // Isolate the `export` branch: execute/query error, export wrongly accepts.
    assert_panic_contains("export on a dangling handle", || {
        super::core::assert_dangling_handle_is_err(
            &mut AcceptsDanglingOnlyAt(DanglingAcceptPoint::Export),
            GeometryHandleId(999),
        );
    });
}

#[test]
fn core_catches_dangling_accepted_on_tessellate() {
    // Isolate the `tessellate` branch: execute/query/export error,
    // tessellate wrongly accepts.
    assert_panic_contains("tessellate on a dangling handle", || {
        super::core::assert_dangling_handle_is_err(
            &mut AcceptsDanglingOnlyAt(DanglingAcceptPoint::Tessellate),
            GeometryHandleId(999),
        );
    });
}

/// All-error stub kernel whose `execute` returns the wrong error
/// variant for the stub taxonomy: `GeometryError::InvalidReference`
/// (the REAL-kernel dangling-handle variant, see
/// `assert_dangling_reference_taxonomy`) instead of the stub's
/// `GeometryError::OperationFailed`. Used to prove
/// [`assert_all_error_taxonomy`] catches a stub that diverges from the
/// stub-arm taxonomy on a single method.
struct WrongTaxonomyStub {
    _private: (),
}

impl WrongTaxonomyStub {
    fn new() -> Self {
        Self { _private: () }
    }
}

impl GeometryKernel for WrongTaxonomyStub {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::InvalidReference(GeometryHandleId(0)))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "WrongTaxonomy kernel not available — fixture only".into(),
        ))
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(
            "WrongTaxonomy kernel not available — fixture only".into(),
        ))
    }

    fn tessellate(
        &self,
        _handle: GeometryHandleId,
        _tolerance: f64,
    ) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "WrongTaxonomy kernel not available — fixture only".into(),
        ))
    }
}

#[test]
fn all_error_taxonomy_helper_passes_stub_and_catches_wrong_variant() {
    // TestStubKernel matches the stub-arm taxonomy exactly — must not panic.
    super::modes::assert_all_error_taxonomy(&mut TestStubKernel::new(), "TestStub");

    // WrongTaxonomyStub's execute returns InvalidReference, not
    // OperationFailed — must panic.
    assert_panic_contains("OperationFailed", || {
        super::modes::assert_all_error_taxonomy(&mut WrongTaxonomyStub::new(), "WrongTaxonomy");
    });
}

/// A `Box` every real-like fixture kernel can execute.
fn ten_unit_box() -> GeometryOp {
    GeometryOp::Box {
        size_x: Value::Real(10.0),
        size_y: Value::Real(10.0),
        size_z: Value::Real(10.0),
    }
}

/// Real-like kernel fixture that models the verified OCCT dangling-handle
/// taxonomy (`execute` on an unknown operand → `InvalidReference`;
/// `query`/`export`/`tessellate`/`extract_*` on an unknown handle →
/// `InvalidHandle`) without depending on a kernel crate. Mirrors
/// `MockGeometryKernel`'s handle set and `next_id` counter, but — unlike
/// that mock — actually rejects unknown handles.
struct TestRealKernel {
    next_id: u64,
    handles: std::collections::HashSet<GeometryHandleId>,
}

impl TestRealKernel {
    fn new() -> Self {
        Self {
            next_id: 1,
            handles: std::collections::HashSet::new(),
        }
    }

    fn fresh_handle(&mut self) -> GeometryHandleId {
        let id = GeometryHandleId(self.next_id);
        self.next_id += 1;
        self.handles.insert(id);
        id
    }

    fn extract_sub(&self, handle: GeometryHandleId) -> Result<Vec<GeometryHandleId>, QueryError> {
        if self.handles.contains(&handle) {
            // Deterministic per-parent id, distinct from real handle ids.
            Ok(vec![GeometryHandleId(handle.0 * 1000 + 1)])
        } else {
            Err(QueryError::InvalidHandle(handle))
        }
    }
}

impl GeometryKernel for TestRealKernel {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        if let GeometryOp::Union { left, .. } = op
            && !self.handles.contains(left)
        {
            return Err(GeometryError::InvalidReference(*left));
        }
        let id = self.fresh_handle();
        Ok(GeometryHandle {
            id,
            repr: Some(reify_ir::BRepKind::Solid),
        })
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        let handle = match query {
            GeometryQuery::Volume(id) | GeometryQuery::SurfaceArea(id) => *id,
            _ => {
                return Err(QueryError::QueryFailed(
                    "TestRealKernel: query variant not modeled".into(),
                ));
            }
        };
        if self.handles.contains(&handle) {
            Ok(Value::Real(1.0))
        } else {
            Err(QueryError::InvalidHandle(handle))
        }
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        if self.handles.contains(&handle) {
            Ok(())
        } else {
            Err(ExportError::InvalidHandle(handle))
        }
    }

    fn tessellate(&self, handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        if self.handles.contains(&handle) {
            Ok(Mesh {
                vertices: Vec::new(),
                indices: Vec::new(),
                normals: None,
            })
        } else {
            Err(TessError::InvalidHandle(handle))
        }
    }

    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub(handle)
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub(handle)
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.extract_sub(handle)
    }
}

#[test]
fn dangling_reference_taxonomy_helper_passes_real_and_catches_stub_divergence() {
    let mut kernel = TestRealKernel::new();
    kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .expect("TestRealKernel::execute(Box) must succeed to create a valid handle");

    // TestRealKernel maps a dangling handle to InvalidReference/InvalidHandle — must not panic.
    super::modes::assert_dangling_reference_taxonomy(&mut kernel, GeometryHandleId(9999));

    // TestStubKernel returns OperationFailed, not InvalidReference — must
    // panic. This is the canonical stub/real taxonomy divergence.
    assert_panic_contains("InvalidReference", || {
        super::modes::assert_dangling_reference_taxonomy(
            &mut TestStubKernel::new(),
            GeometryHandleId(9999),
        );
    });
}

#[test]
fn extract_succeeds_helper_passes_real_and_catches_broken_extraction() {
    let mut kernel = TestRealKernel::new();
    let handle = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .expect("TestRealKernel::execute(Box) must succeed to create a valid handle");

    // TestRealKernel's extract_* succeeds on a handle it created — must not panic.
    super::brep::assert_extract_succeeds(&mut kernel, handle.id);

    // TestStubKernel's extract_* always errors, even for a handle the
    // caller treats as valid — must panic. Models a real kernel whose
    // topology extraction is broken or unimplemented, which
    // `assert_extract_determinism` alone would miss (two equal `Err`s
    // still look "idempotent").
    assert_panic_contains("extract_edges on a valid handle", || {
        super::brep::assert_extract_succeeds(&mut TestStubKernel::new(), GeometryHandleId(1));
    });
}

// The suite self-test: instantiate `assert_kernel_contract!` for a
// conforming real-like kernel; the instantiation expands to
// separately-named `#[test]` fns that must pass.
crate::assert_kernel_contract!(real; TestRealKernel::new, valid_op = GeometryOp::Box {
    size_x: Value::Real(10.0),
    size_y: Value::Real(10.0),
    size_z: Value::Real(10.0),
});

mod core_with_fixture {
    crate::assert_kernel_contract!(
        core;
        super::TestRealKernel::new,
        fixture = |k| ::reify_ir::GeometryKernel::execute(k, &super::ten_unit_box()),
        probe = ::reify_ir::GeometryQuery::SurfaceArea,
    );
}

mod core_without_fixture {
    crate::assert_kernel_contract!(
        core;
        super::TestStubKernel::new,
        fixture = none,
        probe = ::reify_ir::GeometryQuery::Volume,
    );
}
