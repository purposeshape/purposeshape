//! Grid fixtures shared by the tests of [`super::validate_regular3d`] and of
//! the entry points that call it (the medial and mid-surface stages).
//!
//! Each fixture is a small, fully specified [`SampledField`], so a test changes
//! only the one value it is about.

use reify_ir::value::{InterpolationKind, SampledField, SampledGridKind};
use std::sync::atomic::AtomicBool;

/// Minimal valid Regular3D field: 3×3×3 at unit spacing, all φ = +1.
pub(crate) fn minimal_3d_field() -> SampledField {
    SampledField {
        name: "test-3x3x3".to_string(),
        kind: SampledGridKind::Regular3D,
        bounds_min: vec![0.0, 0.0, 0.0],
        bounds_max: vec![2.0, 2.0, 2.0],
        spacing: vec![1.0, 1.0, 1.0],
        axis_grids: vec![
            vec![0.0, 1.0, 2.0],
            vec![0.0, 1.0, 2.0],
            vec![0.0, 1.0, 2.0],
        ],
        interpolation: InterpolationKind::Linear,
        data: vec![1.0; 27],
        oob_emitted: AtomicBool::new(false),
    }
}

/// 2×2×2 Regular3D field with the given per-axis spacing and bounds, so
/// each axis-geometry test specifies only the one value it violates.
pub(crate) fn geometry_test_field(
    spacing: [f64; 3],
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
) -> SampledField {
    SampledField {
        name: "test-geom".to_string(),
        kind: SampledGridKind::Regular3D,
        bounds_min: bounds_min.to_vec(),
        bounds_max: bounds_max.to_vec(),
        spacing: spacing.to_vec(),
        axis_grids: vec![vec![0.0, 1.0], vec![0.0, 1.0], vec![0.0, 1.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![0.0; 8],
        oob_emitted: AtomicBool::new(false),
    }
}

/// Regular1D field with three nodes along x: a grid kind the 3D stages reject.
pub(crate) fn one_d_field() -> SampledField {
    SampledField {
        name: "test-1d".to_string(),
        kind: SampledGridKind::Regular1D,
        bounds_min: vec![0.0],
        bounds_max: vec![2.0],
        spacing: vec![1.0],
        axis_grids: vec![vec![0.0, 1.0, 2.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![1.0, -1.0, 1.0],
        oob_emitted: AtomicBool::new(false),
    }
}

/// Regular2D field over a 3×3 grid: a grid kind the 3D stages reject.
pub(crate) fn two_d_field() -> SampledField {
    SampledField {
        name: "test-2d".to_string(),
        kind: SampledGridKind::Regular2D,
        bounds_min: vec![0.0, 0.0],
        bounds_max: vec![2.0, 2.0],
        spacing: vec![1.0, 1.0],
        axis_grids: vec![vec![0.0, 1.0, 2.0], vec![0.0, 1.0, 2.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![1.0; 9],
        oob_emitted: AtomicBool::new(false),
    }
}
