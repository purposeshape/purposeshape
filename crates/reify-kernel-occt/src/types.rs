//! Plain-Rust value types the public API uses in place of cxx-bridge types.
//!
//! Re-exported from the crate root.

/// Rigid-body transform encoding a unit-quaternion rotation and translation.
///
/// Mirrors `Value::Transform { rotation: Orientation { w, x, y, z }, translation: Vector }`
/// from `crates/reify-types/src/value.rs`.
///
/// Field order: `{ qw, qx, qy, qz, tx, ty, tz }` — quaternion scalar-first
/// (`qw + qx·i + qy·j + qz·k`); translation last.
///
/// **Invariant**: the quaternion `(qw, qx, qy, qz)` must be a unit quaternion
/// (`|q|² ∈ [1-1e-6, 1+1e-6]`). The C++ `build_trsf` helper validates this and
/// throws (surfacing as a `QueryError::Kernel` fault) if the norm deviates — passing a non-unit
/// quaternion (e.g. from accumulated float drift in a kinematic chain) silently
/// produces a non-rigid `gp_Trsf`, so callers must normalise before constructing
/// a `Transform3`.
///
/// On the C++ side, OCCT's `gp_Quaternion` constructor takes `(x, y, z, w)`, so the
/// single point of field-order translation is the explicit `gp_Quaternion(t.qx, t.qy,
/// t.qz, t.qw)` line in `build_trsf` (`cpp/transform_ops.cpp`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform3 {
    /// Quaternion scalar (w) component.
    pub qw: f64,
    /// Quaternion x component.
    pub qx: f64,
    /// Quaternion y component.
    pub qy: f64,
    /// Quaternion z component.
    pub qz: f64,
    /// Translation x component (SI metres, same unit as Reify geometry).
    ///
    /// Reify model space is SI METRES throughout; only the
    /// declaration-carrying export writers (STEP, 3MF) convert to millimetres
    /// at the file boundary. This comment previously claimed millimetres,
    /// which was never true of reify geometry.
    pub tx: f64,
    /// Translation y component (SI metres).
    pub ty: f64,
    /// Translation z component (SI metres).
    pub tz: f64,
}

/// Curvature properties at a parametric point on a face surface.
///
/// Returned by [`crate::OcctKernel::curvature_at`]. All direction vectors
/// are unit-length tangent vectors lying in the tangent plane at `(u, v)`.
///
/// A plain Rust struct rather than a cxx-bridge type, so the public API
/// exposes nothing internal to the FFI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curvature {
    /// Gaussian curvature K = κ₁·κ₂. Invariant under normal-direction reversal.
    pub gaussian: f64,
    /// Mean curvature H = (κ₁ + κ₂) / 2. Sign follows the outward normal
    /// convention (negated for `TopAbs_REVERSED` faces).
    pub mean: f64,
    /// Minimum principal curvature κ_min ≤ κ_max.
    pub kappa_min: f64,
    /// Maximum principal curvature κ_max ≥ κ_min.
    pub kappa_max: f64,
    /// Principal direction corresponding to κ_min (unit tangent vector).
    pub dir_min: [f64; 3],
    /// Principal direction corresponding to κ_max (unit tangent vector).
    pub dir_max: [f64; 3],
}
