//! Reads of a Regular3D SDF grid that more than one extraction stage shares:
//! `φ` at a grid node, and a gradient's unit direction.
//!
//! A leaf: it imports only `reify_ir`, so the medial, walk-direction and
//! mid-surface stages read the grid without importing one another.

use reify_ir::value::SampledField;

/// Floor on `‖∇φ‖` below which the voxel's gradient is treated as
/// degenerate and the voxel is skipped. Catches the central-difference
/// zero at exact-medial points (where the SDF gradient is genuinely
/// undefined) and at flat-interior voxels far from the surface.
pub(crate) const GRADIENT_EPSILON: f64 = 1e-6;

/// Look up `φ` at integer voxel indices `[i, j, k]`, in the order
/// [`SampledField::flat_index_3d`] defines.
pub(crate) fn sample_at_index(sdf: &SampledField, idx: [usize; 3]) -> f64 {
    sdf.at_3d(idx)
}

pub(crate) fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n < GRADIENT_EPSILON {
        None
    } else {
        Some([v[0] / n, v[1] / n, v[2] / n])
    }
}
