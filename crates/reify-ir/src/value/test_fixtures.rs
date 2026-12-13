//! Fixtures shared by more than one of `value`'s test modules.

use crate::geometry_id::GeometryHandleId;
use crate::value::GeometryHandleRef;
use reify_core::identity::RealizationNodeId;

/// Build a GeometryHandleRef with the given fields (realized, Some-wrapped).
pub(super) fn ghr(entity: &str, index: u32, hash: [u8; 32], kernel_id: u64) -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: RealizationNodeId::new(entity, index),
        upstream_values_hash: hash,
        kernel_handle: Some(GeometryHandleId(kernel_id)),
    }
}
