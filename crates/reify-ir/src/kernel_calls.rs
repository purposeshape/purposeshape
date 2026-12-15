//! Free functions that call a capability of a [`GeometryKernel`] through its
//! accessor and own the one error each call returns when the kernel does not
//! serve that capability (PRD `docs/prds/v0_6/kernel-interface-typed-seam.md`,
//! L2).

use crate::{
    GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, QueryError,
};

/// The edges of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_edges<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_edges(handle)
}

/// The faces of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_faces<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_faces(handle)
}

/// The vertices of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_vertices<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_vertices(handle)
}

/// The pieces of a [`GeometryOp::Split`], through `kernel`'s
/// [`crate::MultiBody`].
pub fn execute_split<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    op: &GeometryOp,
) -> Result<Vec<GeometryHandleId>, GeometryError> {
    kernel
        .multi_body()
        .ok_or_else(|| multi_body_absent("execute_split"))?
        .execute_split(op)
}

/// One compound of `handles`, through `kernel`'s [`crate::MultiBody`].
pub fn make_compound<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handles: &[GeometryHandleId],
) -> Result<GeometryHandle, GeometryError> {
    kernel
        .multi_body()
        .ok_or_else(|| multi_body_absent("make_compound"))?
        .make_compound(handles)
}

/// The error of an extract call on a kernel without topology extraction.
fn topology_extraction_absent() -> QueryError {
    QueryError::QueryFailed("topology extraction not supported by this kernel".into())
}

/// The error of the multi-body call `method` on a kernel without multi-body.
fn multi_body_absent(method: &str) -> GeometryError {
    GeometryError::OperationFailed(format!("{method} not supported by this kernel"))
}

#[cfg(test)]
mod tests;
