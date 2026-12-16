//! Task #9301 (kernel-interface α₆) — the user-observable rendering of the
//! typed kernel-fault `GeometryError` variants through the engine's
//! realization diagnostic.
//!
//! A kernel whose `execute` returns a staged `GeometryError` drives the
//! realization arm of `Engine::build`. The diagnostic it emits must carry the
//! variant's user text (`detail`, or the handle id) and never the kernel-side
//! `op` of a `KernelFailure`, which is a debugging field only.

use reify_compiler::{CompiledGeometryOp, PrimitiveKind};
use reify_core::{Diagnostic, ModulePath, Severity, Type};
use reify_eval::Engine;
use reify_ir::{
    CompiledExpr, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId,
    GeometryKernel, GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value,
};
use reify_test_support::mocks::MockConstraintChecker;
use reify_test_support::{CompiledModuleBuilder, TopologyTemplateBuilder, mm};

const FFI_OP: &str = "make_pipe_with_history";

/// A kernel whose `execute` always fails with the staged error. `query`,
/// `export` and `tessellate` fail loudly: no handle is ever produced, so
/// reaching them means the engine did not short-circuit on the execute error.
struct StagedErrorKernel(GeometryError);

impl GeometryKernel for StagedErrorKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(self.0.clone())
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "should not reach: execute always fails".into(),
        ))
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(
            "should not reach: execute always fails".into(),
        ))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "should not reach: execute always fails".into(),
        ))
    }

    fn reset(&mut self) {}

    reify_ir::no_kernel_capabilities!();
}

/// A single-realization module whose one op is a Box primitive, so the
/// realization arm calls the kernel exactly once.
fn one_realization_box_module() -> reify_compiler::CompiledModule {
    let e = "KernelFault";
    let mm_lit = |v: f64| CompiledExpr::literal(mm(v), Type::length());

    let box_op = CompiledGeometryOp::Primitive {
        kind: PrimitiveKind::Box,
        args: vec![
            ("size_x".into(), mm_lit(80.0)),
            ("size_y".into(), mm_lit(100.0)),
            ("size_z".into(), mm_lit(5.0)),
        ],
    };

    let template = TopologyTemplateBuilder::new(e)
        .param(e, "width", Type::length(), Some(mm_lit(80.0)))
        .param(e, "height", Type::length(), Some(mm_lit(100.0)))
        .param(e, "depth", Type::length(), Some(mm_lit(5.0)))
        .realization(e, 0, vec![box_op])
        .build();

    CompiledModuleBuilder::new(ModulePath::single("test_kernel_fault"))
        .template(template)
        .build()
}

fn build_diagnostics_for(staged: GeometryError) -> Vec<Diagnostic> {
    let module = one_realization_box_module();
    let mut engine = Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(MockConstraintChecker::new()),
        Some(Box::new(StagedErrorKernel(staged))),
    );
    engine.build(&module, ExportFormat::Step).diagnostics
}

fn assert_an_error_diagnostic_contains(diagnostics: &[Diagnostic], needle: &str) {
    assert!(
        diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains(needle)),
        "expected an Error diagnostic containing {needle:?}; got {diagnostics:?}"
    );
}

#[test]
fn kernel_failure_diagnostic_shows_detail_not_ffi_op() {
    let detail = "profile could not be swept along the spine";
    let diagnostics = build_diagnostics_for(GeometryError::KernelFailure {
        op: FFI_OP.into(),
        detail: detail.into(),
    });

    assert_an_error_diagnostic_contains(&diagnostics, detail);
    assert!(
        diagnostics.iter().all(|d| !d.message.contains(FFI_OP)),
        "no diagnostic may show the kernel-side op {FFI_OP:?}; got {diagnostics:?}"
    );
}

#[test]
fn contract_violation_and_corrupt_handle_diagnostics_carry_their_user_text() {
    let detail = "spine must be a connected wire";
    let diagnostics = build_diagnostics_for(GeometryError::ContractViolation {
        detail: detail.into(),
    });
    assert_an_error_diagnostic_contains(&diagnostics, detail);

    let id = GeometryHandleId(3);
    let diagnostics = build_diagnostics_for(GeometryError::CorruptHandle(id));
    assert_an_error_diagnostic_contains(&diagnostics, &format!("{id:?}"));
}
