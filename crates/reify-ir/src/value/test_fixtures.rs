//! Fixtures shared by more than one of `value`'s test modules.

use crate::geometry_id::GeometryHandleId;
use crate::value::{GeometryHandleRef, InterpolationKind, SampledField, SampledGridKind};
use reify_core::identity::RealizationNodeId;

/// Build a GeometryHandleRef with the given fields (realized, Some-wrapped).
pub(super) fn ghr(entity: &str, index: u32, hash: [u8; 32], kernel_id: u64) -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: RealizationNodeId::new(entity, index),
        upstream_values_hash: hash,
        kernel_handle: Some(GeometryHandleId(kernel_id)),
    }
}

/// Helper: build a 1D `SampledField` over `[0.0, 1.0]` with three samples.
/// Shared by SampledField's own tests and the Value-level tests that hold one.
pub(super) fn sample_field_1d_fixture() -> SampledField {
    SampledField {
        name: "f".to_string(),
        kind: SampledGridKind::Regular1D,
        bounds_min: vec![0.0],
        bounds_max: vec![1.0],
        spacing: vec![0.5],
        axis_grids: vec![vec![0.0, 0.5, 1.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![0.0, 1.0, 2.0],
        oob_emitted: std::sync::atomic::AtomicBool::new(false),
    }
}
