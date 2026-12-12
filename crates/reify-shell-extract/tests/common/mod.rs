//! Analytic slab-SDF fixtures shared by this crate's integration tests.
//!
//! Extracted from `medial_alignment_invariance.rs` (task #6566) so the
//! resolution-window sweep can reuse the builders rather than copy them. The
//! crate already carries several near-identical private `slab_sdf_3d` copies in
//! its unit-test modules (`medial.rs`, `mesher.rs`, `mid_surface.rs`,
//! `segmentation.rs`, `pruning.rs`, …); these are the integration-side
//! builders, and they are shared rather than duplicated a further time.
//!
//! # Grid-layout discipline
//!
//! `SampledField::flat_index_3d` defines the order of `SampledField::data`,
//! and the builder below fills it through `SampledField::from_fn_3d`, so it
//! never restates that order.

// Each Rust integration-test file is its own crate and takes only the helpers
// it needs, so an unused-here helper is expected rather than dead.
#![allow(dead_code)]

use reify_ir::value::SampledField;

/// The eight sub-voxel alignments swept by every alignment test here: the
/// medial surface placed at `offset × h` past a sample plane. `0.0` is the
/// coincident alignment that #7527 fixes; the other seven already worked and
/// are kept so a regression in either direction is visible.
pub const SUB_VOXEL_OFFSETS: [f64; 8] = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];

/// Build an isotropic `voxel_count³` Regular3D [`SampledField`] whose value at
/// each grid point is `phi(x, y, z)`, with grid point `(i, j, k)` at world
/// `(bounds_min + i·h, bounds_min + j·h, bounds_min + k·h)`.
pub fn regular3d_field(
    name: &str,
    h: f64,
    voxel_count: usize,
    bounds_min: f64,
    phi: impl Fn(f64, f64, f64) -> f64,
) -> SampledField {
    regular3d_field_with_counts(name, h, [voxel_count; 3], bounds_min, phi)
}

/// [`regular3d_field`] with a per-axis voxel count: axis `a` holds
/// `counts[a]` samples at `bounds_min + i·h`. A count of 1 makes a
/// single-sample (zero-extent) axis, which `compute_medial_mask` accepts.
pub fn regular3d_field_with_counts(
    name: &str,
    h: f64,
    counts: [usize; 3],
    bounds_min: f64,
    phi: impl Fn(f64, f64, f64) -> f64,
) -> SampledField {
    SampledField::from_fn_3d(name, [bounds_min; 3], [h; 3], counts, |[x, y, z]| {
        phi(x, y, z)
    })
}

/// Analytic Z-slab `φ = |z − mid_plane_world| − thickness/2`: a wall of the
/// given thickness whose medial surface is exactly the plane
/// `z = mid_plane_world`, placeable anywhere relative to the sample planes.
pub fn slab_field(
    mid_plane_world: f64,
    thickness: f64,
    h: f64,
    voxel_count: usize,
    bounds_min: f64,
) -> SampledField {
    regular3d_field(
        &format!("slab-mid{mid_plane_world}-t{thickness}"),
        h,
        voxel_count,
        bounds_min,
        |_x, _y, z| (z - mid_plane_world).abs() - 0.5 * thickness,
    )
}

/// Index of the sample plane nearest `world` on an axis starting at
/// `bounds_min` with spacing `h`.
pub fn nearest_index(world: f64, bounds_min: f64, h: f64) -> i32 {
    ((world - bounds_min) / h).round() as i32
}
