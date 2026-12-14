use super::*;
use crate::value::test_fixtures::sample_field_1d_fixture;
use crate::value::Value;

/// Two `SampledField` values with identical semantic content compare equal,
/// even if their `oob_emitted` AtomicBools have observed different writes.
/// (AtomicBool is a runtime-mutability slot and is intentionally excluded from PartialEq.)
#[test]
fn sampled_field_value_partial_eq() {
    use std::sync::atomic::Ordering;
    let a = Value::SampledField(sample_field_1d_fixture());
    let b = Value::SampledField(sample_field_1d_fixture());
    assert_eq!(a, b);

    // After flipping b's oob_emitted, the values must STILL compare equal —
    // the runtime-only flag is not part of the PartialEq contract.
    if let Value::SampledField(sf) = &b {
        sf.oob_emitted.store(true, Ordering::Release);
    }
    assert_eq!(
        a, b,
        "AtomicBool oob_emitted must be excluded from PartialEq"
    );
}

// --- SampledField::grid_metadata_eq unit tests (task 3515) ---

/// Identical fixtures compare as equal via `grid_metadata_eq`.
#[test]
fn sampled_field_grid_metadata_eq_identical_returns_true() {
    let a = sample_field_1d_fixture();
    let b = sample_field_1d_fixture();
    assert!(
        a.grid_metadata_eq(&b),
        "identical SampledFields must return true from grid_metadata_eq"
    );
}

/// Mutating `name` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_name_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.name = "g".to_string();
    assert!(
        !a.grid_metadata_eq(&b),
        "different name must return false from grid_metadata_eq"
    );
}

/// Mutating `kind` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_kind_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.kind = SampledGridKind::Regular2D;
    assert!(
        !a.grid_metadata_eq(&b),
        "different kind must return false from grid_metadata_eq"
    );
}

/// Mutating `bounds_min[0]` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_bounds_min_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.bounds_min[0] = -1.0;
    assert!(
        !a.grid_metadata_eq(&b),
        "different bounds_min must return false from grid_metadata_eq"
    );
}

/// Mutating `bounds_max[0]` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_bounds_max_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.bounds_max[0] = 2.0;
    assert!(
        !a.grid_metadata_eq(&b),
        "different bounds_max must return false from grid_metadata_eq"
    );
}

/// Mutating `spacing[0]` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_spacing_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.spacing[0] = 0.25;
    assert!(
        !a.grid_metadata_eq(&b),
        "different spacing must return false from grid_metadata_eq"
    );
}

/// Mutating `axis_grids[0][1]` alone must yield false.
#[test]
fn sampled_field_grid_metadata_eq_axis_grids_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.axis_grids[0][1] = 0.75;
    assert!(
        !a.grid_metadata_eq(&b),
        "different axis_grids must return false from grid_metadata_eq"
    );
}

/// Changing `interpolation` (Linear → NearestNeighbor) must yield false.
#[test]
fn sampled_field_grid_metadata_eq_interpolation_change_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.interpolation = InterpolationKind::NearestNeighbor;
    assert!(
        !a.grid_metadata_eq(&b),
        "different interpolation must return false from grid_metadata_eq"
    );
}

/// Replacing `data` (same length, different values) must still return true —
/// `grid_metadata_eq` deliberately skips the value payload.
#[test]
fn sampled_field_grid_metadata_eq_data_change_returns_true() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.data = vec![9.0, 8.0, 7.0];
    assert!(
        a.grid_metadata_eq(&b),
        "different data must still return true from grid_metadata_eq (data is skipped)"
    );
}

/// Flipping `oob_emitted` must still return true —
/// `grid_metadata_eq` deliberately skips the runtime-mutability flag,
/// mirroring the AtomicBool exclusion in PartialEq.
#[test]
fn sampled_field_grid_metadata_eq_oob_emitted_change_returns_true() {
    use std::sync::atomic::Ordering;
    let a = sample_field_1d_fixture();
    let b = sample_field_1d_fixture();
    b.oob_emitted.store(true, Ordering::Release);
    assert!(
        a.grid_metadata_eq(&b),
        "different oob_emitted must still return true from grid_metadata_eq (flag is skipped)"
    );
}

/// A length mismatch in a `Vec<f64>` geometry field must yield false.
///
/// Pins the `xs.len() == ys.len()` length-prefix check inside the
/// `vecs_bit_eq` closure.  A 1D vs 2D field (different number of dimension
/// coordinates) must not compare as equal even if the shorter prefix matches.
#[test]
fn sampled_field_grid_metadata_eq_bounds_min_length_mismatch_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.bounds_min.push(0.0); // now length 2 vs. a's length 1
    assert!(
        !a.grid_metadata_eq(&b),
        "bounds_min length mismatch must return false from grid_metadata_eq"
    );
}

/// An outer-length mismatch in `axis_grids` must yield false.
///
/// Pins the `self.axis_grids.len() != other.axis_grids.len()` early return.
/// A field with one axis vs. two axes must not compare as equal.
#[test]
fn sampled_field_grid_metadata_eq_axis_grids_length_mismatch_returns_false() {
    let a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    b.axis_grids.push(vec![0.0, 1.0]); // outer length 2 vs. a's outer length 1
    assert!(
        !a.grid_metadata_eq(&b),
        "axis_grids outer length mismatch must return false from grid_metadata_eq"
    );
}

/// `+0.0` and `-0.0` must compare as **different** via `grid_metadata_eq`.
///
/// Pins the bit-equality semantics documented on the method: `f64::to_bits()`
/// distinguishes `+0.0` (bit pattern 0x0000…) from `-0.0` (bit pattern
/// 0x8000…), so a spacing of `+0.0` is treated as a physically distinct grid
/// from `-0.0`.  If a future contributor replaces `to_bits()` with plain `==`,
/// this test will catch the regression.
#[test]
fn sampled_field_grid_metadata_eq_positive_zero_vs_negative_zero_returns_false() {
    let mut a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    a.spacing[0] = 0.0_f64; // +0.0
    b.spacing[0] = -0.0_f64; // -0.0  (different bit pattern)
    assert!(
        !a.grid_metadata_eq(&b),
        "+0.0 and -0.0 must compare as different (bit-equality semantics)"
    );
}

// --- SampledField::grid_metadata_eq comprehensive contract tests (task 3650) ---

/// Two NaN values with **identical** bit patterns must compare as equal via
/// `grid_metadata_eq`, while two NaN values with **different** bit patterns
/// must compare as unequal.
///
/// Pins the bidirectional NaN bit-equality contract documented on the method:
/// the impl uses `f64::to_bits()` comparison, so same-bit-pattern NaNs are
/// equal and distinct-bit-pattern NaNs are not.
///
/// Both halves are needed:
/// - Same-bits-equal: fails if a contributor replaces `to_bits()==to_bits()`
///   with plain `==` (NaN != NaN always, so the result would flip to false).
/// - Different-bits-unequal: fails if a contributor introduces NaN
///   canonicalisation (all NaNs would be treated as equal).
#[test]
fn sampled_field_grid_metadata_eq_nan_bits_equal_returns_true() {
    // Half 1: same bit-pattern NaN → equal.
    let mut a = sample_field_1d_fixture();
    let mut b = sample_field_1d_fixture();
    a.spacing[0] = f64::NAN;
    b.spacing[0] = f64::from_bits(f64::NAN.to_bits()); // identical bit pattern
    assert!(
        a.grid_metadata_eq(&b),
        "same-bit-pattern NaN values must compare as equal (NaN bit-equality contract)"
    );

    // Half 2: distinct bit-pattern NaN → not equal.
    let mut c = sample_field_1d_fixture();
    let mut d = sample_field_1d_fixture();
    c.spacing[0] = f64::NAN;
    d.spacing[0] = f64::from_bits(f64::NAN.to_bits() | 1); // different payload bit
    assert!(
        !c.grid_metadata_eq(&d),
        "distinct-bit-pattern NaN values must compare as unequal (NaN bit-equality contract)"
    );
}
