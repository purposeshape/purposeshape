//! Single source of the paired Rust/C++ degeneracy floors.
//!
//! Each guarded quantity has a Rust-layer floor (`RUST_*`), checked first by
//! the kernel's validators, and a C++ defense-in-depth floor (`CPP_*`),
//! checked in `cpp/occt_wrapper.cpp` for any path that reaches the FFI
//! directly. The order assert beside each pair states how the two layers
//! relate, and so which layer's message a user sees.
//!
//! `build.rs` compiles this file through `#[path]` (evaluating the asserts a
//! second time) and writes every `CPP_*` value, under its Rust name, into
//! `$OUT_DIR/floor_constants.h`, which `occt_wrapper.cpp` includes;
//! `cargo:rerun-if-changed=src/floor_constants.rs` regenerates it whenever this
//! file changes.

/// Minimum squared length (m²) for `make_line_wire` endpoints — primary Rust-layer floor.
///
/// Line segments with squared point-to-point distance below this threshold are rejected
/// before the FFI call, catching sub-micrometer degenerate wires early.
///
/// This guard is the primary/early check. The C++ layer applies a higher
/// defense-in-depth floor (`CPP_LINE_WIRE_MIN_LENGTH_SQ`) so that any input
/// that bypasses Rust still gets rejected at the FFI boundary.
///
/// The invariant `RUST_LINE_WIRE_MIN_LENGTH_SQ < CPP_LINE_WIRE_MIN_LENGTH_SQ`
/// is enforced at compile time beside `CPP_LINE_WIRE_MIN_LENGTH_SQ` below.
///
/// See the constant value below for the exact threshold; the corresponding
/// minimum segment length is its square root.
pub(crate) const RUST_LINE_WIRE_MIN_LENGTH_SQ: f64 = 1e-12;

/// Rust-layer length guard for `make_line_wire`.
///
/// Returns `Err(detail)` when `dx²+dy²+dz² < RUST_LINE_WIRE_MIN_LENGTH_SQ`,
/// otherwise `Ok(())`.
///
/// The caller wraps the `String` detail as `GeometryError::ContractViolation`,
/// which tells this guard apart from the C++ floor's `KernelFailure`. Returning
/// `String` here keeps this file free of external crate references so that
/// `build.rs` (which includes this file via `#[path]`) can compile it without
/// `reify_ir` as a build-dependency.
///
/// Called by the `GeometryOp::LineSegment` arm in `execute.rs` before the FFI call.
/// Factored out here so non-OCCT unit tests can exercise the guard directly
/// without constructing an `OcctKernel`.
// `build.rs` includes this file via `#[path]` and does not call this fn;
// allow dead_code so the build-script path compiles cleanly.
#[allow(dead_code)]
pub(crate) fn line_segment_rust_guard(dx: f64, dy: f64, dz: f64) -> Result<(), String> {
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if dist_sq < RUST_LINE_WIRE_MIN_LENGTH_SQ {
        return Err("line_segment endpoints are coincident (zero length)".to_owned());
    }
    Ok(())
}

/// Minimum squared length (m²) for `make_line_wire` endpoints — C++ defense-in-depth floor.
///
/// Rejects degenerate wires whose squared length is below this threshold.
/// Sits between the Rust primary floor (`RUST_LINE_WIRE_MIN_LENGTH_SQ`) and OCCT's
/// own `Precision::Confusion` guard, catching inputs that bypass the Rust layer
/// without colliding with axis-vector guard sites.
///
/// See the constant value below for the exact threshold; the corresponding
/// minimum segment length is its square root.
pub(crate) const CPP_LINE_WIRE_MIN_LENGTH_SQ: f64 = 1e-10;

// Rust floor strictly below the C++ floor: a segment between the two passes the
// Rust guard and is refused by the C++ floor.
const _: () = assert!(RUST_LINE_WIRE_MIN_LENGTH_SQ < CPP_LINE_WIRE_MIN_LENGTH_SQ);

/// Minimum squared magnitude of an axis/direction vector — primary Rust-layer
/// floor, applied by `op_args::validate_axis` to every axis, direction and
/// plane normal it validates: revolve, extrude_infinite, rotate, rotate_around,
/// arc, mirror, draft and half_space.
///
/// Bounded extrude and extrude_symmetric do NOT apply it: their Rust check is
/// `validate_extrude_distance` (finite, non-zero) alone, so a tiny non-zero
/// distance reaches the C++ floor in `make_prism` / `make_prism_with_history`.
///
/// Rejects sub-micrometer, physically meaningless axes: the minimum magnitude
/// is its square root.
pub(crate) const RUST_AXIS_MAG_SQ_MIN: f64 = 1e-12;

/// Minimum squared magnitude of an axis/direction vector — C++
/// defense-in-depth floor in `make_prism*` / `make_revolve*`, catching true
/// zeros and denormals.
pub(crate) const CPP_AXIS_MAG_SQ_MIN: f64 = 1e-30;

// Rust floor strictly tighter: on revolve and extrude_infinite, every axis the
// C++ floor would reject is rejected first by Rust, so the Rust message is the
// one a user sees. Bounded extrude has no Rust axis floor (see
// RUST_AXIS_MAG_SQ_MIN), so there a sub-floor distance gets the C++ message.
const _: () = assert!(CPP_AXIS_MAG_SQ_MIN < RUST_AXIS_MAG_SQ_MIN);

/// Minimum absolute revolve angle (radians) — primary Rust-layer floor;
/// smaller angles are treated as zero.
pub(crate) const RUST_ANGLE_ABS_MIN: f64 = 1e-30;

/// Minimum absolute revolve angle (radians) — C++ defense-in-depth floor in
/// `make_revolve*`.
pub(crate) const CPP_ANGLE_ABS_MIN: f64 = 1e-30;

// Equal by intent: both layers reject the same angles and Rust, running first,
// is the one a user sees.
const _: () = assert!(RUST_ANGLE_ABS_MIN == CPP_ANGLE_ABS_MIN);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_floor_rejects() {
        // Derive a below-floor dx so that dist_sq = dx² < RUST_LINE_WIRE_MIN_LENGTH_SQ.
        // Using 0.9 × floor gives a 10% margin that survives fp round-trip.
        let below_dx = (0.9 * RUST_LINE_WIRE_MIN_LENGTH_SQ).sqrt();
        debug_assert!(
            below_dx * below_dx < RUST_LINE_WIRE_MIN_LENGTH_SQ,
            "below_dx² must be strictly < RUST_LINE_WIRE_MIN_LENGTH_SQ after fp round-trip"
        );

        let result = line_segment_rust_guard(below_dx, 0.0, 0.0);
        assert!(
            result.is_err(),
            "below-floor case (dist_sq = 0.9 × RUST_LINE_WIRE_MIN_LENGTH_SQ) \
             should return Err, got Ok"
        );
    }

    #[test]
    fn above_floor_passes() {
        // Derive an above-floor dx so that dist_sq = dx² > RUST_LINE_WIRE_MIN_LENGTH_SQ.
        // Using 1.1 × floor gives a 10% margin that survives fp round-trip.
        let above_dx = (1.1 * RUST_LINE_WIRE_MIN_LENGTH_SQ).sqrt();
        debug_assert!(
            above_dx * above_dx > RUST_LINE_WIRE_MIN_LENGTH_SQ,
            "above_dx² must be strictly > RUST_LINE_WIRE_MIN_LENGTH_SQ after fp round-trip"
        );

        let result = line_segment_rust_guard(above_dx, 0.0, 0.0);
        assert!(
            result.is_ok(),
            "above-floor (1.1 × RUST_LINE_WIRE_MIN_LENGTH_SQ) must not trip the Rust guard, got: {:?}",
            result
        );
    }
}
