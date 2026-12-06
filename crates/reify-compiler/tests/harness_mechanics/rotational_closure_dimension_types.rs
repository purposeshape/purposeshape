//! Compiler-side pins for the rotational-closure algebra: PRD
//! `docs/prds/v0_6/angle-dimension-completion.md` leaf δ (task #6182, §9 B3).
//!
//! `AngularAcceleration` resolves by name and folds; the identities it closes
//! with `MomentOfInertia` (kg·m²/rad²) and `Torque` (N·m/rad) are pinned at the
//! reify-core seam by the `angular_acceleration_*` tests in
//! `reify_core::dimension`.

use crate::common;

use reify_core::DimensionVector;

/// `2rad/s^2` folds to si_value 2 on the rad·s⁻² vector.
#[test]
fn angular_acceleration_param_resolves_and_folds() {
    let (si, dim) = common::stdlib_param_si_value("AngularAcceleration", "2rad/s^2");
    assert_eq!(si, 2.0, "2 rad/s² should fold to si_value 2");
    assert_eq!(
        dim,
        DimensionVector::ANGULAR_ACCELERATION,
        "`param x : AngularAcceleration` must resolve to ANGULAR_ACCELERATION (rad·s⁻²)"
    );
}
