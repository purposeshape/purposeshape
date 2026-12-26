//! How two floats of a value are told apart: by their bits, every NaN being
//! the canonical NaN, the quiet NaN of bits [`CANONICAL_NAN_BITS`]. The one
//! home of that rule. `Value`'s equality, order and content hash,
//! `SampledField`'s equality, order and `same_grid`, and the selector hash
//! all read a float through it, so for every float a value holds `a == b` ⇔
//! `a.cmp(&b) == Equal` ⇒ equal content hash, whichever NaN payload a kernel,
//! a sentinel or an operator made. `-0.0` and `+0.0` stay two values.

use std::cmp::Ordering;

/// The bits of the canonical NaN: the positive quiet NaN with an empty
/// payload. Spelled out rather than taken from `f64::NAN`, whose bit pattern
/// Rust does not promise across versions or targets, because content hashes
/// read it and they are a key that outlives one run.
pub(crate) const CANONICAL_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// `f`, with every NaN made the canonical NaN.
pub(crate) fn canonical(f: f64) -> f64 {
    if f.is_nan() {
        f64::from_bits(CANONICAL_NAN_BITS)
    } else {
        f
    }
}

/// The bits `f` is told apart by.
pub(crate) fn bits(f: f64) -> u64 {
    canonical(f).to_bits()
}

/// Whether `a` and `b` are one value.
pub(crate) fn same(a: f64, b: f64) -> bool {
    bits(a) == bits(b)
}

/// IEEE 754 totalOrder over the canonical floats: `-0.0` before `+0.0`, and
/// every NaN after `+Infinity`. `Equal` exactly when [`same`] holds, since
/// totalOrder is `Equal` only for identical bits.
pub(crate) fn order(a: f64, b: f64) -> Ordering {
    canonical(a).total_cmp(&canonical(b))
}

/// Whether two float slices are one value: equal length, and [`same`] at
/// every index.
pub(crate) fn same_slices(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(*x, *y))
}

/// The order of two float slices: by length, then lexicographically by
/// [`order`]. `Equal` exactly when [`same_slices`] holds.
pub(crate) fn order_slices(a: &[f64], b: &[f64]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| {
        a.iter()
            .zip(b)
            .map(|(x, y)| order(*x, *y))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNALLING_NAN: u64 = 0x7ff0_0000_0000_0001;

    /// Floats a value can hold, with NaNs of several payloads and both signs.
    fn sample() -> Vec<f64> {
        vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            -f64::NAN,
            f64::from_bits(CANONICAL_NAN_BITS ^ 1),
            f64::from_bits(0x7fff_ffff_ffff_ffff),
            f64::from_bits(0xfff8_0000_0000_0001),
            f64::from_bits(SIGNALLING_NAN),
        ]
    }

    #[test]
    fn the_canonical_nan_has_the_pinned_bits() {
        assert_eq!(CANONICAL_NAN_BITS, 0x7ff8_0000_0000_0000);
        let canonical_nan = f64::from_bits(CANONICAL_NAN_BITS);
        assert!(canonical_nan.is_nan());
        assert!(canonical_nan.is_sign_positive());
        for nan in sample().into_iter().filter(|f| f.is_nan()) {
            assert_eq!(bits(nan), CANONICAL_NAN_BITS, "{:#x}", nan.to_bits());
        }
        assert!(f64::from_bits(SIGNALLING_NAN).is_nan());
    }

    #[test]
    fn a_float_that_is_no_nan_keeps_its_bits() {
        for f in sample().into_iter().filter(|f| !f.is_nan()) {
            assert_eq!(bits(f), f.to_bits(), "{f:?}");
        }
        assert!(!same(0.0, -0.0), "+0.0 and -0.0 are two values");
    }

    #[test]
    fn two_floats_are_one_value_exactly_when_they_order_equal() {
        let sample = sample();
        for &a in &sample {
            for &b in &sample {
                assert_eq!(
                    same(a, b),
                    order(a, b) == Ordering::Equal,
                    "{:#x} vs {:#x}",
                    a.to_bits(),
                    b.to_bits()
                );
                assert_eq!(order(a, b), order(b, a).reverse());
                assert_eq!(
                    same(a, b),
                    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
                );
            }
        }
    }

    #[test]
    fn every_nan_sorts_after_positive_infinity_and_negative_zero_before_positive() {
        for nan in sample().into_iter().filter(|f| f.is_nan()) {
            assert_eq!(
                order(nan, f64::INFINITY),
                Ordering::Greater,
                "{:#x}",
                nan.to_bits()
            );
            assert_eq!(order(f64::INFINITY, nan), Ordering::Less);
        }
        assert_eq!(order(-0.0, 0.0), Ordering::Less);
        assert_eq!(order(f64::NEG_INFINITY, f64::MIN), Ordering::Less);
    }

    #[test]
    fn slices_of_different_lengths_are_two_values_ordered_by_length() {
        let short = [f64::INFINITY, f64::NAN];
        let long = [0.0, 0.0, 0.0];
        assert!(!same_slices(&short, &long));
        assert!(!same_slices(&long, &short));
        assert!(!same_slices(&[], &[0.0]));
        assert_eq!(order_slices(&short, &long), Ordering::Less);
        assert_eq!(order_slices(&long, &short), Ordering::Greater);
        assert_eq!(order_slices(&[], &[f64::NEG_INFINITY]), Ordering::Less);
    }

    #[test]
    fn slices_of_one_length_order_lexicographically_by_the_first_difference() {
        let nan_payload = f64::from_bits(CANONICAL_NAN_BITS ^ 1);
        assert!(same_slices(&[1.0, f64::NAN], &[1.0, nan_payload]));
        assert_eq!(
            order_slices(&[1.0, f64::NAN], &[1.0, nan_payload]),
            Ordering::Equal
        );
        assert!(same_slices(&[], &[]));
        assert_eq!(order_slices(&[], &[]), Ordering::Equal);

        assert_eq!(order_slices(&[1.0, 9.0], &[2.0, 0.0]), Ordering::Less);
        assert_eq!(order_slices(&[2.0, 0.0], &[1.0, 9.0]), Ordering::Greater);
        assert_eq!(order_slices(&[1.0, 0.0], &[1.0, f64::NAN]), Ordering::Less);
        assert_eq!(
            order_slices(&[1.0, -0.0, 5.0], &[1.0, 0.0, 0.0]),
            Ordering::Less
        );
        assert!(!same_slices(&[1.0, -0.0], &[1.0, 0.0]));
    }
}
