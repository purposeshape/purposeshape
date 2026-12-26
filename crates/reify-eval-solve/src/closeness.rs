//! How close a fitting candidate meets its `==`s (specification 2.2,
//! "First"; docs/prds/solve-on-the-core.md section 5.5 step 5): among
//! fitting candidates, one that brings the two sides of an `==` that counts
//! closer together is better, before any objective. A part's `==`s are
//! read from the measures of the counting constraints a trial satisfied:
//! each comparison `==` reached from a measure's root through `and` alone,
//! since an `==` under `or`, `not` or an implication need not hold. Each
//! miss is a fraction of its own `==`'s tolerance, the language's band
//! around its right side (`reify_core::scalar_tolerance::equality_band`),
//! and an `Int` `==` is exact. Candidates compare by their misses sorted
//! largest first, then the next (PROPOSED in 2.2, for a part with several
//! such constraints); a candidate with fewer misses compares as if its
//! others were exact.
//!
//! A miss within the rounding of the sides' arithmetic is no miss: it is
//! not a distance the design shows (`100mm - 60mm` is not `40mm` in binary,
//! and without this `owner-constraint-on-child-decision-counts` would take
//! the listed value whose subtraction happens to round exactly over the one
//! its objective prefers; leaf ζ, #11842). A miss is that rounding where it
//! is under [`ROUNDING_RESOLUTION`] of its own tolerance, or within
//! [`ROUNDING_ULPS`] units in the last place of the larger side, whichever
//! forgives more. The first covers a length, whose tolerance has a
//! micrometre floor, and a side that lost its digits to a cancellation
//! there; the second covers every other dimension, whose tolerance is only
//! a billionth of the value, so that a millionth of it is some five units
//! in the last place, fewer than a few operations round by.

use std::cmp::Ordering;

use reify_core::scalar_tolerance::equality_band;
use reify_eval_instances::{Comparison, MeasureTree};
use reify_eval_source::Comparing;
use reify_ir::Value;

use crate::si_number::si_number;

/// The fraction of an `==`'s tolerance below which a miss is the rounding
/// of the sides' arithmetic and counts as exact. The tolerance is at least
/// a micrometre for a length (`reify_core::scalar_tolerance`), so this is a
/// picometre for a length of design size, far above the rounding of its
/// arithmetic in `f64` and far below any distance a listed value or the
/// stated tolerance separates. For any other dimension the tolerance is
/// 1e-9 of the value, so this is about five units in the last place, and
/// [`ROUNDING_ULPS`] forgives more.
const ROUNDING_RESOLUTION: f64 = 1e-6;

/// The units in the last place of an `==`'s larger side within which a
/// miss is the rounding of the sides' arithmetic and counts as exact,
/// whatever the dimension: a few operations, each rounding by half a unit,
/// stay within it, and it is at most 3.6e-15 of the value, under a hundred
/// thousandth of any `==`'s tolerance.
const ROUNDING_ULPS: f64 = 16.0;

/// A candidate's misses, largest first. Less is closer.
#[derive(Debug, Clone)]
pub(crate) struct Closeness {
    misses: Vec<f64>,
}

impl Closeness {
    /// The closeness the satisfied constraints' measures `satisfied` show.
    pub(crate) fn of<'m>(satisfied: impl IntoIterator<Item = &'m MeasureTree>) -> Self {
        let mut misses = Vec::new();
        for tree in satisfied {
            each_eq(tree, &mut misses);
        }
        misses.sort_by(|a: &f64, b: &f64| b.total_cmp(a));
        Self { misses }
    }

    /// A closeness with `misses`, in any order.
    #[cfg(test)]
    pub(crate) fn missing(misses: &[f64]) -> Self {
        let mut misses = misses.to_vec();
        misses.sort_by(|a: &f64, b: &f64| b.total_cmp(a));
        Self { misses }
    }

    /// Its misses, largest first, each a fraction of its own tolerance: one
    /// per `==` the candidate's trial read, none where it read no `==`.
    pub(crate) fn misses(&self) -> &[f64] {
        &self.misses
    }
}

/// The miss of each `==` of `tree` reached through `and` alone.
fn each_eq(tree: &MeasureTree, misses: &mut Vec<f64>) {
    match tree {
        MeasureTree::Comparison(comparison) => {
            if let Some(miss) = miss(comparison) {
                misses.push(miss);
            }
        }
        MeasureTree::And(left, right) => {
            each_eq(left, misses);
            each_eq(right, misses);
        }
        MeasureTree::Not(_) | MeasureTree::Or(..) | MeasureTree::Implies(..) => {}
    }
}

/// How far an `==`'s sides are apart, as a fraction of its tolerance; none
/// for any other comparison, or sides that are no numbers of one
/// dimension. An `Int` `==` is exact: no miss where it holds.
fn miss(comparison: &Comparison) -> Option<f64> {
    if comparison.op != Comparing::Eq {
        return None;
    }
    if let (Value::Int(left), Value::Int(right)) = (&comparison.left, &comparison.right) {
        return Some(if left == right { 0.0 } else { f64::INFINITY });
    }
    let (left, left_dimension) = si_number(&comparison.left)?;
    let (right, dimension) = si_number(&comparison.right)?;
    if left_dimension != dimension || !left.is_finite() || !right.is_finite() {
        return None;
    }
    if left == right {
        return Some(0.0);
    }
    let (_, upper) = equality_band(right, right, dimension);
    let apart = (left - right).abs();
    let fraction = apart / (upper - right);
    let larger = left.abs().max(right.abs());
    let rounded =
        fraction < ROUNDING_RESOLUTION || apart <= ROUNDING_ULPS * (larger.next_up() - larger);
    Some(if rounded { 0.0 } else { fraction })
}

impl Ord for Closeness {
    fn cmp(&self, other: &Self) -> Ordering {
        let length = self.misses.len().max(other.misses.len());
        let at = |misses: &[f64], index: usize| misses.get(index).copied().unwrap_or(0.0);
        (0..length)
            .map(|index| at(&self.misses, index).total_cmp(&at(&other.misses, index)))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for Closeness {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Closeness {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Closeness {}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use reify_core::DimensionVector;
    use reify_eval_instances::{Comparison, MeasureTree};
    use reify_eval_source::Comparing;
    use reify_ir::Value;

    use super::Closeness;

    fn compared(op: Comparing, left: Value, right: Value) -> MeasureTree {
        MeasureTree::Comparison(Box::new(Comparison { op, left, right }))
    }

    fn eq(left: Value, right: Value) -> MeasureTree {
        compared(Comparing::Eq, left, right)
    }

    fn mm(value: f64) -> Value {
        Value::length(value / 1000.0)
    }

    /// 20 mm and `micrometres` more.
    fn near_20mm(micrometres: f64) -> Value {
        Value::length(0.02 + micrometres * 1e-6)
    }

    fn and(left: MeasureTree, right: MeasureTree) -> MeasureTree {
        MeasureTree::And(Box::new(left), Box::new(right))
    }

    fn of(trees: &[MeasureTree]) -> Closeness {
        Closeness::of(trees.iter())
    }

    /// A miss is a fraction of its own `==`'s tolerance, a micrometre for a
    /// length of 20 mm.
    #[test]
    fn a_miss_is_a_fraction_of_its_own_tolerance() {
        let misses = of(&[eq(near_20mm(0.5), mm(20.0))]).misses().to_vec();
        assert_eq!(misses.len(), 1);
        assert!((0.49..0.51).contains(&misses[0]), "{misses:?}");
        let real = Value::Real(1000.0 + 0.9e-6);
        let misses = of(&[eq(real, Value::Real(1000.0))]).misses().to_vec();
        assert!((0.89..0.91).contains(&misses[0]), "{misses:?}");
        let dimensioned = Value::Scalar {
            si_value: 2.0 + 1e-12,
            dimension: DimensionVector::MASS,
        };
        let misses = of(&[eq(
            dimensioned,
            Value::Scalar {
                si_value: 2.0,
                dimension: DimensionVector::MASS,
            },
        )])
        .misses()
        .to_vec();
        assert!(misses[0] > 0.0 && misses[0] < 1.0, "{misses:?}");
    }

    #[test]
    fn exact_beats_a_miss_within_tolerance() {
        let exact = of(&[eq(mm(20.0), mm(20.0))]);
        let missed = of(&[eq(near_20mm(0.5), mm(20.0))]);
        assert_eq!(exact.misses(), &[0.0]);
        assert_eq!(exact.cmp(&missed), Ordering::Less);
        assert!(exact < missed);
    }

    /// A miss no larger than the floating-point rounding of the sides is
    /// exact: `100mm - 60mm` is not `40mm` in binary, though it is in real
    /// numbers. A miss of a thousandth of the tolerance is still a miss.
    #[test]
    fn a_miss_within_the_rounding_of_the_arithmetic_is_exact() {
        let rounded = Value::length(0.1 - 0.06);
        assert_ne!(rounded, mm(40.0), "the premise: the sides differ in binary");
        let misses = of(&[eq(rounded, mm(40.0))]);
        assert_eq!(misses.misses(), &[0.0]);
        assert_eq!(misses, of(&[eq(mm(40.0), mm(40.0))]));
        let missed = of(&[eq(near_20mm(0.001), mm(20.0))]);
        assert!(missed.misses()[0] > 0.0, "{:?}", missed.misses());
        assert!(of(&[eq(mm(20.0), mm(20.0))]) < missed);
    }

    /// `value` and `ulps` units in its last place more.
    fn ulps_above(value: f64, ulps: u32) -> f64 {
        (0..ulps).fold(value, |at, _| at.next_up())
    }

    fn kg(kilograms: f64) -> Value {
        Value::Scalar {
            si_value: kilograms,
            dimension: DimensionVector::MASS,
        }
    }

    /// Outside a length, an `==`'s tolerance is a billionth of the value,
    /// so a millionth of it is some five units in the last place: a miss of
    /// eight, which a few operations round by, is still exact, for a
    /// dimensionless and a mass `==` alike. A miss of a thousandth of the
    /// tolerance is still a miss.
    #[test]
    fn a_miss_of_a_few_units_in_the_last_place_is_exact_in_any_dimension() {
        let real = |value: f64| Value::Real(value);
        let rounded = of(&[eq(real(ulps_above(1.0, 8)), real(1.0))]);
        assert_eq!(rounded.misses(), &[0.0]);
        let rounded = of(&[eq(kg(ulps_above(2.0, 8)), kg(2.0))]);
        assert_eq!(rounded.misses(), &[0.0]);
        for (left, right) in [(real(1.0 + 1e-12), real(1.0)), (kg(2.0 + 2e-12), kg(2.0))] {
            let missed = of(&[eq(left, right)]);
            assert!(missed.misses()[0] > 0.0, "{:?}", missed.misses());
        }
    }

    #[test]
    fn an_int_miss_is_exact() {
        let ints = of(&[eq(Value::Int(3), Value::Int(3))]);
        assert_eq!(ints.misses(), &[0.0]);
        assert_eq!(ints, of(&[]));
    }

    /// The misses are compared largest first, then the next: a candidate
    /// whose largest miss is smaller is better, whatever its others are.
    #[test]
    fn misses_are_compared_largest_first() {
        let one_large = of(&[eq(near_20mm(0.6), mm(20.0)), eq(mm(5.0), mm(5.0))]);
        let two_middling = of(&[eq(near_20mm(0.5), mm(20.0)), eq(near_20mm(0.5), mm(20.0))]);
        assert_eq!(two_middling.cmp(&one_large), Ordering::Less);
        let same_largest_smaller_next =
            of(&[eq(near_20mm(0.6), mm(20.0)), eq(near_20mm(0.1), mm(20.0))]);
        let same_largest_larger_next =
            of(&[eq(near_20mm(0.2), mm(20.0)), eq(near_20mm(0.6), mm(20.0))]);
        assert_eq!(
            same_largest_smaller_next.cmp(&same_largest_larger_next),
            Ordering::Less
        );
    }

    #[test]
    fn equal_vectors_are_equally_good() {
        let first = of(&[eq(near_20mm(0.5), mm(20.0)), eq(mm(5.0), mm(5.0))]);
        let second = of(&[eq(mm(5.0), mm(5.0)), eq(near_20mm(0.5), mm(20.0))]);
        assert_eq!(first.cmp(&second), Ordering::Equal);
        assert_eq!(first, second);
    }

    /// An `==` is compared where it is reached from the measure's root
    /// through `and` alone; other comparisons are not `==`s.
    #[test]
    fn only_an_eq_reached_through_and_alone_is_compared() {
        let missed = || eq(near_20mm(0.5), mm(20.0));
        let bound = || compared(Comparing::Le, mm(1.0), mm(20.0));
        assert_eq!(
            of(&[and(bound(), and(missed(), bound()))]).misses().len(),
            1
        );
        for unreached in [
            MeasureTree::Or(Box::new(missed()), Box::new(bound())),
            MeasureTree::Not(Box::new(compared(Comparing::Eq, mm(1.0), mm(2.0)))),
            MeasureTree::Implies(Box::new(bound()), Box::new(missed())),
            and(
                bound(),
                MeasureTree::Or(Box::new(bound()), Box::new(missed())),
            ),
            compared(Comparing::Ne, mm(1.0), mm(2.0)),
            bound(),
        ] {
            assert_eq!(
                of(std::slice::from_ref(&unreached)),
                of(&[]),
                "{unreached:?}"
            );
        }
    }
}
