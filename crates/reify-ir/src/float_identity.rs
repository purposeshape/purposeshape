//! How two floats of a value are told apart: by their bits, every NaN being
//! the canonical NaN `f64::NAN`. The one home of that rule. `Value`'s
//! equality, order and content hash, `SampledField`'s equality, order and
//! `same_grid`, and the selector hash all read a float through it, so for
//! every float a value holds `a == b` ⇔ `a.cmp(&b) == Equal` ⇒ equal content
//! hash, whichever NaN payload a kernel, a sentinel or an operator made.
//! `-0.0` and `+0.0` stay two values.

use std::cmp::Ordering;

/// `f`, with every NaN made the canonical NaN.
pub(crate) fn canonical(f: f64) -> f64 {
    if f.is_nan() { f64::NAN } else { f }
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
