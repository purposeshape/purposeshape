//! `FailingMockGeometryKernel`, a `GeometryKernel` double whose every operation fails, for tests of
//! the error paths a kernel failure takes.

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel,
    GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value,
};

/// A mock geometry kernel whose `execute` always returns `Err`.
///
/// Useful for testing how consumers handle geometry operation failures.
/// Because `execute` always fails, no valid `GeometryHandle` is ever
/// produced. As a defensive fail-loud guard, `tessellate`, `export`,
/// and `query` all return errors immediately — any call to them
/// indicates a regression where the engine failed to short-circuit on
/// the execute error.
pub struct FailingMockGeometryKernel;

impl GeometryKernel for FailingMockGeometryKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "simulated kernel failure".into(),
        ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantities::metres;

    // step-1: failing tests for FailingMockGeometryKernel (struct not yet defined)
    #[test]
    fn failing_kernel_execute_returns_err() {
        let mut kernel = FailingMockGeometryKernel;
        let op = GeometryOp::Box {
            size_x: metres(0.08),
            size_y: metres(0.1),
            size_z: metres(0.005),
        };
        let result = kernel.execute(&op);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            matches!(err, GeometryError::OperationFailed(ref msg) if msg.contains("simulated kernel failure")),
            "unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn failing_kernel_query_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let result = kernel.query(&GeometryQuery::Volume(id));
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, QueryError::QueryFailed(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn failing_kernel_export_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let mut buf: Vec<u8> = Vec::new();
        let result = kernel.export(id, ExportFormat::Step, &mut buf);
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, ExportError::FormatError(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
        assert!(buf.is_empty(), "buffer should not have been written to");
    }

    #[test]
    fn failing_kernel_tessellate_returns_err_defensively() {
        let kernel = FailingMockGeometryKernel;
        let id = GeometryHandleId(1);
        let result = kernel.tessellate(id, 0.01);
        assert!(result.is_err(), "expected Err but got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(err, TessError::TessellationFailed(ref msg) if msg.contains("should not reach")),
            "unexpected error: {:?}",
            err
        );
    }
}
