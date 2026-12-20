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
        assert_eq!(of(&[and(bound(), and(missed(), bound()))]).misses().len(), 1);
        for unreached in [
            MeasureTree::Or(Box::new(missed()), Box::new(bound())),
            MeasureTree::Not(Box::new(compared(Comparing::Eq, mm(1.0), mm(2.0)))),
            MeasureTree::Implies(Box::new(bound()), Box::new(missed())),
            and(bound(), MeasureTree::Or(Box::new(bound()), Box::new(missed()))),
            compared(Comparing::Ne, mm(1.0), mm(2.0)),
            bound(),
        ] {
            assert_eq!(of(&[unreached.clone()]), of(&[]), "{unreached:?}");
        }
    }
}
