//! The one rejection a geometry kernel adapter returns for an op, query or
//! export format it does not handle. It names the rejected variant
//! ([`GeometryOp::kind_name`], [`GeometryQuery::kind_name`], or the
//! [`ExportFormat`] Debug token) and the kernel ([`KernelId`]'s registry name),
//! so every adapter's catch-all reads the same.

use std::fmt::Display;

use reify_core::KernelId;

use crate::geometry::{
    ExportError, ExportFormat, GeometryError, GeometryOp, GeometryQuery, QueryError,
};

fn rejection(family: &str, variant: impl Display, kernel: KernelId) -> String {
    format!("unsupported {family} {variant} on {kernel} kernel")
}

/// The error `kernel` returns from `execute` for an op it does not handle.
pub fn unsupported_op(op: &GeometryOp, kernel: KernelId) -> GeometryError {
    GeometryError::OperationFailed(rejection("op", op.kind_name(), kernel))
}

/// The error `kernel` returns from `query` for a query it does not answer.
pub fn unsupported_query(query: &GeometryQuery, kernel: KernelId) -> QueryError {
    QueryError::QueryFailed(rejection("query", query.kind_name(), kernel))
}

/// The error `kernel` returns from `export` for a format it does not write.
pub fn unsupported_export_format(format: ExportFormat, kernel: KernelId) -> ExportError {
    ExportError::FormatError(rejection(
        "export format",
        format_args!("{format:?}"),
        kernel,
    ))
}
