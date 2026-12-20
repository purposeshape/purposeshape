#[cfg(test)]
mod tests {
    use reify_eval_instances::{
        Decision, Reason, SolveFailure, StoppedBy, UnbuiltSolve, UnknownSort,
    };
    use reify_ir::Value;

    use super::{Fitting, PartAnswer, PartOutcome, ShowsNothing, answer};
    use crate::closeness::Closeness;

    const D: UnknownSort = UnknownSort::Discrete;
    const R: UnknownSort = UnknownSort::Real;

    fn outcome(unknowns: &[(&'static str, UnknownSort)]) -> PartOutcome<&'static str> {
        PartOutcome {
            unknowns: unknowns.to_vec(),
            fitting: Vec::new(),
            turned_down: Vec::new(),
            inner: None,
            shows_nothing: None,
        }
    }

    fn fits(values: Vec<Value>, misses: &[f64]) -> Fitting {
        Fitting {
            values,
            closeness: Closeness::missing(misses),
        }
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn decisions(answer: PartAnswer<&'static str>) -> Vec<(&'static str, Decision)> {
        match answer {
            PartAnswer::Decisions(decisions) => decisions,
            PartAnswer::Failure(failure) => panic!("decisions, not the failure {failure:?}"),
        }
    }

    fn not_unique(shown: [Value; 2]) -> Decision {
        Decision::NotDecided(Reason::NotUnique {
            shown: Box::new(shown),
        })
    }

    /// No candidate fits: each unknown has no value, a value and never a
    /// failure (spec 2.7), with the constraints that turned candidates
    /// down.
    #[test]
    fn none_fits_gives_each_unknown_no_value_fits() {
        let answered = decisions(answer(outcome(&[("a", D), ("b", R)])));
        let none_fits = Decision::NotDecided(Reason::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        });
        assert_eq!(answered, vec![("a", none_fits.clone()), ("b", none_fits)]);
    }

    #[test]
    fn with_one_best_candidate_every_unknown_is_decided() {
        let mut part = outcome(&[("a", D), ("b", R)]);
        part.fitting = vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])];
        assert_eq!(
            decisions(answer(part)),
            vec![
                ("a", Decision::decided(Value::Int(3))),
                ("b", Decision::decided(Value::length(0.005))),
            ]
        );
    }

    /// The best are the fitting candidates no fitting one beats: a closer
    /// `==` beats a looser one, so a real unknown is decided by it.
    #[test]
    fn the_closest_fitting_candidate_is_the_best() {
        let mut part = outcome(&[("x", R)]);
        part.fitting = vec![
            fits(vec![Value::length(0.01)], &[0.5]),
            fits(vec![Value::length(0.02)], &[]),
            fits(vec![Value::length(0.03)], &[0.9]),
        ];
        assert_eq!(
            decisions(answer(part)),
            vec![("x", Decision::decided(Value::length(0.02)))]
        );
    }

    /// `not-unique-is-judged-unknown-by-unknown`'s shape: an unknown with
    /// one value across the best is decided, one that differs is not unique
    /// showing two best candidates that differ in it.
    #[test]
    fn not_unique_is_judged_unknown_by_unknown() {
        let mut part = outcome(&[("wall", D), ("n", D)]);
        part.fitting = vec![
            fits(ints(&[2, 1]), &[]),
            fits(ints(&[2, 1]), &[]),
            fits(ints(&[2, 3]), &[]),
        ];
        assert_eq!(
            decisions(answer(part)),
            vec![
                ("wall", Decision::decided(Value::Int(2))),
                ("n", not_unique([Value::Int(1), Value::Int(3)])),
            ]
        );
    }

    /// A candidate the best beats takes no part in the judgement.
    #[test]
    fn a_fitting_candidate_that_is_not_best_makes_nothing_not_unique() {
        let mut part = outcome(&[("n", D)]);
        part.fitting = vec![fits(ints(&[1]), &[0.5]), fits(ints(&[2]), &[])];
        assert_eq!(
            decisions(answer(part)),
            vec![("n", Decision::decided(Value::Int(2)))]
        );
    }

    #[test]
    fn an_unknown_of_other_sort_differing_across_the_best_is_not_unique() {
        let mut part = outcome(&[("label", UnknownSort::Other)]);
        let text = |text: &str| Value::String(text.to_owned());
        part.fitting = vec![fits(vec![text("a")], &[]), fits(vec![text("b")], &[])];
        assert_eq!(
            decisions(answer(part)),
            vec![("label", not_unique([text("a"), text("b")]))]
        );
    }

    /// A real unknown that differs across the best is the default's to
    /// choose (spec 2.2, "Third"), which leaf ζ (#11842) builds.
    #[test]
    fn a_real_unknown_differing_across_the_best_is_not_built_yet_for_the_default() {
        let mut part = outcome(&[("n", D), ("x", R)]);
        part.fitting = vec![
            fits(vec![Value::Int(1), Value::length(0.004)], &[]),
            fits(vec![Value::Int(1), Value::length(0.006)], &[]),
        ];
        let PartAnswer::Failure(failure) = answer(part) else {
            panic!("a failure that covers the solve");
        };
        assert_eq!(
            failure,
            SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::WrittenObjectiveOrDefault
            }
        );
        assert_eq!(failure.task(), Some(11842));
    }

    /// A real unknown with one value across the best is decided though a
    /// discrete one differs.
    #[test]
    fn a_real_unknown_with_one_value_across_the_best_is_decided() {
        let mut part = outcome(&[("n", D), ("x", R)]);
        part.fitting = vec![
            fits(vec![Value::Int(1), Value::length(0.004)], &[]),
            fits(vec![Value::Int(2), Value::length(0.004)], &[]),
        ];
        assert_eq!(
            decisions(answer(part)),
            vec![
                ("n", not_unique([Value::Int(1), Value::Int(2)])),
                ("x", Decision::decided(Value::length(0.004))),
            ]
        );
    }

    /// C4: a trial that showed nothing, with no fitting candidate to settle
    /// the part, gives "none found", whatever other candidates were turned
    /// down.
    #[test]
    fn a_trial_that_showed_nothing_with_no_fit_gives_none_found() {
        let mut part = outcome(&[("u", R)]);
        part.shows_nothing = Some(ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
        let none_found = Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
        assert_eq!(decisions(answer(part)), vec![("u", none_found)]);
    }

    /// C4: an inner solve's own failure is the part's answer where nothing
    /// fits, not "no value fits".
    #[test]
    fn a_trial_that_showed_an_inner_failure_with_no_fit_gives_that_failure() {
        let mut part = outcome(&[("u", R)]);
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        part.shows_nothing = Some(ShowsNothing::Failure(inner.clone()));
        let PartAnswer::Failure(failure) = answer(part) else {
            panic!("the inner solve's own failure");
        };
        assert_eq!(failure, inner);
    }

    /// A fitting candidate settles the part though another trial showed
    /// nothing.
    #[test]
    fn a_fitting_candidate_settles_the_part_though_a_trial_showed_nothing() {
        let mut part = outcome(&[("u", D)]);
        part.fitting = vec![fits(ints(&[4]), &[])];
        part.shows_nothing = Some(ShowsNothing::Failure(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        }));
        assert_eq!(
            decisions(answer(part)),
            vec![("u", Decision::decided(Value::Int(4)))]
        );
    }
}
