//! The reference's stretch finder (docs/prds/solve-on-the-core.md section
//! 5.6 step 1, decision D15, leaf ζ #11842; specification 2.2, "Third",
//! PROPOSED in Part 5 points 17 and 19): the default for one real unknown,
//! the others held, found through trials alone. Pure: it asks for each
//! trial it needs and is told whether the value fits; the solve's body
//! makes the trials.

#[cfg(test)]
mod tests {
    use reify_eval_instances::{Side, Stretch};
    use reify_ir::Value;

    use super::{Next, StretchAnswer, StretchFinder};
    use crate::stated_tolerance::stated_tolerance;

    const MM: f64 = 1e-3;
    /// The `==` tolerance of a length, within which `!=` fails.
    const UM: f64 = 1e-6;

    fn mm(millimetres: f64) -> Value {
        Value::length(millimetres * MM)
    }

    fn si(value: &Value) -> f64 {
        match value {
            Value::Scalar { si_value, .. } => *si_value,
            other => panic!("a length, not {other:?}"),
        }
    }

    /// What the finder answers for `listed` (millimetres), each with the
    /// verdict `fits` gives, `left` the values the earlier comparisons left
    /// (every fitting listed value where none are named), and each value it
    /// asked to try, in SI.
    fn found(
        listed: &[f64],
        left: Option<&[f64]>,
        fits: impl Fn(f64) -> bool,
    ) -> (StretchAnswer, Vec<f64>) {
        let listed: Vec<(Value, bool)> = listed
            .iter()
            .map(|&value| (mm(value), fits(value * MM)))
            .collect();
        let left: Vec<Value> = match left {
            Some(left) => left.iter().map(|&value| mm(value)).collect(),
            None => listed
                .iter()
                .filter(|(_, fits)| *fits)
                .map(|(value, _)| value.clone())
                .collect(),
        };
        let mut finder = StretchFinder::new(listed, &left);
        let mut tried = Vec::new();
        loop {
            match finder.next() {
                Next::Try(value) => {
                    let at = si(&value);
                    tried.push(at);
                    finder.tell(fits(at));
                }
                Next::End(answer) => return (answer, tried),
            }
            assert!(
                tried.len() < 1000,
                "the finder asks for finitely many trials"
            );
        }
    }

    /// Whether `value` is within its stated tolerance of `millimetres`.
    fn near(value: &Value, millimetres: f64) -> bool {
        let tolerance = stated_tolerance(value).expect("a length");
        (si(value) - millimetres * MM).abs() <= tolerance
    }

    fn assert_stretch(stretch: &Stretch, low: f64, high: f64, fits: impl Fn(f64) -> bool) {
        assert!(
            near(&stretch.low, low),
            "low end {:?} is not {low} mm",
            stretch.low
        );
        assert!(
            near(&stretch.high, high),
            "high end {:?} is not {high} mm",
            stretch.high
        );
        assert!(
            fits(si(&stretch.low)),
            "an end is the fitting side of its bracket"
        );
        assert!(
            fits(si(&stretch.high)),
            "an end is the fitting side of its bracket"
        );
    }

    fn midpoint(answer: StretchAnswer) -> (Value, Stretch) {
        match answer {
            StretchAnswer::Midpoint { value, stretch } => (value, stretch),
            other => panic!("a midpoint, not {other:?}"),
        }
    }

    fn plain(at: f64) -> bool {
        (3.0 * MM..=12.0 * MM).contains(&at)
    }

    /// `t >= 3mm`, `t <= 12mm`, listed around it: 7.5 mm, its stretch's
    /// ends halved to within the tolerance of 3 and 12 mm; the midpoint
    /// tried once, last.
    #[test]
    fn the_default_is_the_midpoint_of_the_stretch_halved_to_the_tolerance() {
        let (answer, tried) = found(&[2.0, 3.0, 7.5, 12.0, 13.0], None, plain);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 7.5), "{value:?} is not 7.5 mm");
        assert_stretch(&stretch, 3.0, 12.0, plain);
        assert_eq!(
            tried.last(),
            Some(&si(&value)),
            "the midpoint is tried last"
        );
        assert_eq!(
            tried.iter().filter(|at| **at == si(&value)).count(),
            1,
            "the midpoint is tried once"
        );
    }

    /// The listed values come in any order.
    #[test]
    fn the_listed_values_are_sorted_first() {
        let (answer, _) = found(&[12.0, 2.0, 13.0, 7.5, 3.0], None, plain);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 7.5));
        assert_stretch(&stretch, 3.0, 12.0, plain);
    }

    /// A strict and a non-strict bound give the same default: `StrictPlain`
    /// listed 3, 7.5 and 12 mm, its ends not fitting.
    #[test]
    fn a_strict_bound_gives_the_same_default() {
        let strict = |at: f64| at > 3.0 * MM && at < 12.0 * MM;
        let (answer, _) = found(&[3.0, 7.5, 12.0], None, strict);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 7.5), "{value:?} is not 7.5 mm");
        assert_stretch(&stretch, 3.0, 12.0, strict);
    }

    /// The purpose model: 1 mm to 2 mm, listed 0.5, 1 and 3 mm, gives the
    /// midpoint 1.5 mm, which is not listed.
    #[test]
    fn a_midpoint_that_is_not_listed_is_found() {
        let purpose = |at: f64| (1.0 * MM..=2.0 * MM).contains(&at);
        let (answer, _) = found(&[0.5, 1.0, 3.0], None, purpose);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 1.5), "{value:?} is not 1.5 mm");
        assert_stretch(&stretch, 1.0, 2.0, purpose);
    }

    /// `NotFive`: `t != 5mm` in 3 to 12 mm ends a stretch, so the wider is
    /// 5 to 12 mm and the default 8.5 mm (the `!=` fails within 1 µm of
    /// 5 mm, so exactly 8.5005 mm).
    #[test]
    fn a_not_equal_ends_a_stretch() {
        let not_five = |at: f64| plain(at) && (at - 5.0 * MM).abs() > UM;
        let listed = [2.0, 3.0, 4.0, 5.0, 6.0, 8.5, 12.0, 13.0];
        let (answer, _) = found(&listed, None, not_five);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 8.5), "{value:?} is not 8.5 mm");
        assert_stretch(&stretch, 5.0, 12.0, not_five);
    }

    /// `Slot`: a gap from 5 to 9 mm in 3 to 12 mm; the wider stretch is 9
    /// to 12 mm, so 10.5 mm.
    #[test]
    fn the_widest_stretch_is_chosen() {
        let slot = |at: f64| plain(at) && (at <= 5.0 * MM || at >= 9.0 * MM);
        let listed = [2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 10.5, 12.0, 13.0];
        let (answer, _) = found(&listed, None, slot);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, 10.5), "{value:?} is not 10.5 mm");
        assert_stretch(&stretch, 9.0, 12.0, slot);
    }

    /// `NotMiddle`: `t != 7.5mm` in 3 to 12 mm leaves two stretches whose
    /// widths agree within twice the tolerance: not unique, both midpoints
    /// shown, lower first.
    #[test]
    fn two_widest_stretches_of_equal_width_are_not_unique() {
        let not_middle = |at: f64| plain(at) && (at - 7.5 * MM).abs() > UM;
        let listed = [2.0, 3.0, 5.25, 7.0, 7.5, 8.0, 9.75, 12.0, 13.0];
        let (answer, _) = found(&listed, None, not_middle);
        let StretchAnswer::NotUnique([first, second]) = answer else {
            panic!("not unique, not {answer:?}");
        };
        assert!(near(&first, 5.25), "{first:?} is not 5.25 mm");
        assert!(near(&second, 9.75), "{second:?} is not 9.75 mm");
    }

    /// `SplitOpen`: a run of fitting values reaching the last listed value
    /// answers "none found", naming the missing bound above, whatever
    /// other stretches exist; no trial is asked for.
    #[test]
    fn a_run_reaching_the_last_listed_value_is_none_found_above() {
        let split_open = |at: f64| at >= 3.0 * MM && (at <= 5.0 * MM || at >= 9.0 * MM);
        let listed = [2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 100.0];
        let (answer, tried) = found(&listed, None, split_open);
        assert_eq!(
            answer,
            StretchAnswer::NoneFound {
                missing_bound: Side::Above
            }
        );
        assert!(tried.is_empty(), "no trial is needed: {tried:?}");
    }

    #[test]
    fn a_run_reaching_the_first_listed_value_is_none_found_below() {
        let at_most_five = |at: f64| at <= 5.0 * MM;
        let (answer, _) = found(&[1.0, 3.0, 7.0], None, at_most_five);
        assert_eq!(
            answer,
            StretchAnswer::NoneFound {
                missing_bound: Side::Below
            }
        );
    }

    /// A midpoint whose own trial does not fit shows the stretch was not
    /// unbroken: none found, never a value (C1).
    #[test]
    fn a_midpoint_that_does_not_fit_gives_no_value() {
        let gap_unlisted =
            |at: f64| (3.0 * MM..=5.0 * MM).contains(&at) || (10.0 * MM..=12.0 * MM).contains(&at);
        let (answer, tried) = found(&[2.0, 3.0, 12.0, 13.0], None, gap_unlisted);
        let StretchAnswer::MidpointDoesNotFit { midpoint } = answer else {
            panic!("the midpoint does not fit, not {answer:?}");
        };
        assert!(near(&midpoint, 7.5), "{midpoint:?} is not 7.5 mm");
        assert_eq!(tried.last(), Some(&si(&midpoint)));
    }

    /// `AsmK` (PROPOSED, Part 5 point 17): where the earlier comparisons
    /// left only some fitting listed values, the one whose smaller distance
    /// to its stretch's ends is largest: 40 mm of 10, 25 and 40 mm in 10 to
    /// 100 mm.
    #[test]
    fn where_only_some_fitting_values_are_left_the_one_with_most_room() {
        let asm_k = |at: f64| (10.0 * MM..=100.0 * MM).contains(&at);
        let listed = [5.0, 10.0, 25.0, 40.0, 55.0, 100.0, 105.0];
        let (answer, _) = found(&listed, Some(&[10.0, 25.0, 40.0]), asm_k);
        let StretchAnswer::MostRoom { value, stretch } = answer else {
            panic!("most room, not {answer:?}");
        };
        assert_eq!(value, mm(40.0), "a listed value already tried");
        assert_stretch(&stretch, 10.0, 100.0, asm_k);
    }

    /// Two values left with equal room are not unique, both shown.
    #[test]
    fn two_values_left_with_equal_room_are_not_unique() {
        let asm_k = |at: f64| (10.0 * MM..=100.0 * MM).contains(&at);
        let listed = [5.0, 10.0, 25.0, 85.0, 100.0, 105.0];
        let (answer, _) = found(&listed, Some(&[25.0, 85.0]), asm_k);
        assert_eq!(answer, StretchAnswer::NotUnique([mm(25.0), mm(85.0)]));
    }
}
