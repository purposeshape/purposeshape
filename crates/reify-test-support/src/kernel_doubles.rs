//! Shared `GeometryKernel` test doubles: the building blocks a hand-written,
//! per-test kernel double migrates onto.

/// Generates a `GeometryKernel` impl for `$ty` whose four required methods
/// all refuse with their generic error variant carrying `$msg`: `execute`
/// `OperationFailed`, `query` `QueryFailed`, `export` `FormatError` and
/// `tessellate` `TessellationFailed`. Every other method keeps its trait
/// default.
///
/// An optional `extra { .. }` block is spliced into the same `impl`, so a
/// double that adds or overrides other trait methods does not repeat the
/// four refusals. The generated bodies spell every path fully qualified, so
/// an invocation needs no imports; an `extra` block is ordinary code in the
/// caller's scope.
///
/// ```ignore
/// struct NoEdges;
///
/// reify_test_support::impl_all_error_kernel!(NoEdges, "NoEdges refuses", extra {
///     fn extract_edges(
///         &mut self,
///         _handle: reify_ir::GeometryHandleId,
///     ) -> Result<Vec<reify_ir::GeometryHandleId>, reify_ir::QueryError> {
///         Ok(Vec::new())
///     }
/// });
/// ```
#[macro_export]
macro_rules! impl_all_error_kernel {
    ($ty:ty, $msg:expr $(, extra { $($extra:tt)* })?) => {
        impl ::reify_ir::GeometryKernel for $ty {
            fn execute(
                &mut self,
                _op: &::reify_ir::GeometryOp,
            ) -> ::std::result::Result<::reify_ir::GeometryHandle, ::reify_ir::GeometryError> {
                ::std::result::Result::Err(::reify_ir::GeometryError::OperationFailed(
                    ($msg).into(),
                ))
            }

            fn query(
                &self,
                _query: &::reify_ir::GeometryQuery,
            ) -> ::std::result::Result<::reify_ir::Value, ::reify_ir::QueryError> {
                ::std::result::Result::Err(::reify_ir::QueryError::QueryFailed(($msg).into()))
            }

            fn export(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _format: ::reify_ir::ExportFormat,
                _writer: &mut dyn ::std::io::Write,
            ) -> ::std::result::Result<(), ::reify_ir::ExportError> {
                ::std::result::Result::Err(::reify_ir::ExportError::FormatError(($msg).into()))
            }

            fn tessellate(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _tolerance: f64,
            ) -> ::std::result::Result<::reify_ir::Mesh, ::reify_ir::TessError> {
                ::std::result::Result::Err(::reify_ir::TessError::TessellationFailed(
                    ($msg).into(),
                ))
            }

            $($($extra)*)?
        }
    };
}

/// The message every [`AllErrorKernel`] refusal carries.
pub const ALL_ERROR_KERNEL_MESSAGE: &str = "AllErrorKernel refuses every operation (test double)";

/// A kernel that refuses every operation, each refusal naming
/// `AllErrorKernel` ([`ALL_ERROR_KERNEL_MESSAGE`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllErrorKernel;

crate::impl_all_error_kernel!(AllErrorKernel, ALL_ERROR_KERNEL_MESSAGE);
