//! A part's answer (specification 2.3; docs/prds/solve-on-the-core.md
//! section 5.5 step 6), from what acceptance made of each candidate tried:
//! the fitting candidates with their closeness, the constraints that turned
//! candidates down, the inner solve's reason where one was the cause, and
//! whether a trial showed nothing. Pure.
//!
//! The **best** candidates are the fitting ones no fitting one is better
//! than, by closeness alone (2.2, "First"); the objectives' ranks are leaf
//! ζ's (#11842). An unknown with one value across the best is decided; a
//! discrete one, or one of another sort, that differs is not unique, judged
//! unknown by unknown; a real one that differs is the default's to choose
//! (2.2, "Third"), which is not built yet.
//!
//! C4 is judged first: where any trial showed nothing, the part answers
//! what the first such trial showed, "none found" or the inner solve's own
//! failure, whatever fits. The outer solve may not count that candidate as
//! not fitting, and its closeness is unknown, so it could be the sole best;
//! the answer could be settled without it only if it were the best
//! combination itself, which no search proposes twice.
//!
//! Then the stop: where the search stopped before it proposed every
//! candidate it has, a setting having run out (section 5.10), every unknown
//! of the part answers "none found", naming what stopped it, whatever fits:
//! a candidate not tried could have been the best, so the part claims none
//! (5.5 step 3). The best point it reached is leaf η's (#11843) to report.
//! Otherwise, with no fitting candidate, each unknown answers "no value
//! fits", a value and never a failure (2.7).

use reify_eval_instances::{
    ConstraintName, Decision, InnerReason, Reason, SettledBy, SolveFailure, StoppedBy,
    UnbuiltSolve, UnknownSort,
};
use reify_ir::Value;

use crate::closeness::Closeness;

/// What acceptance made of a part's candidates.
#[derive(Debug, Clone)]
pub(crate) struct PartOutcome<U> {
    /// The part's unknowns, in the order of each candidate's values, each
    /// with its sort.
    pub(crate) unknowns: Vec<(U, UnknownSort)>,
    /// Each candidate that fits, in the order tried.
    pub(crate) fitting: Vec<Fitting>,
    /// The constraints that turned a candidate down, in first-read order,
    /// each once.
    pub(crate) turned_down: Vec<ConstraintName>,
    /// The inner solve that decided nothing, where it turned one down.
    pub(crate) inner: Option<InnerReason>,
    /// What the first trial that showed nothing showed. The first alone is
    /// kept: any such trial makes it the part's answer (C4), since no
    /// candidate whose trial showed nothing can be settled away.
    pub(crate) shows_nothing: Option<ShowsNothing>,
    /// What stopped the search before it proposed every candidate it has.
    pub(crate) stopped: Option<StoppedBy>,
}

/// A fitting candidate: its values in the part's order, and how close it
/// meets its `==`s.
#[derive(Debug, Clone)]
pub(crate) struct Fitting {
    pub(crate) values: Vec<Value>,
    pub(crate) closeness: Closeness,
}

/// Why a trial showed nothing about its candidate (specification 2.1, C4).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ShowsNothing {
    /// A solve inside answered "none found".
    NoneFound {
        stopped_by: StoppedBy,
        tie: Vec<ConstraintName>,
    },
    /// A solve inside answered a failure of its own, the cycle aside.
    Failure(SolveFailure),
}

/// A part's answer: a decision for each of its unknowns, in its order; or
/// a failure that covers the solve.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PartAnswer<U> {
    Decisions(Vec<(U, Decision)>),
    Failure(SolveFailure),
}

/// The answer `outcome` gives its part.
pub(crate) fn answer<U: Clone>(outcome: PartOutcome<U>) -> PartAnswer<U> {
    let PartOutcome {
        unknowns,
        fitting,
        turned_down,
        inner,
        shows_nothing,
        stopped,
    } = outcome;
    let every = |reason: Reason| {
        PartAnswer::Decisions(
            unknowns
                .iter()
                .map(|(unknown, _)| (unknown.clone(), Decision::NotDecided(reason.clone())))
                .collect(),
        )
    };
    match shows_nothing {
        Some(ShowsNothing::Failure(failure)) => return PartAnswer::Failure(failure),
        Some(ShowsNothing::NoneFound { stopped_by, tie }) => {
            return every(Reason::NoneFound { stopped_by, tie });
        }
        None => {}
    }
    if let Some(stopped_by) = stopped {
        return every(Reason::NoneFound {
            stopped_by,
            tie: Vec::new(),
        });
    }
    let Some(closest) = fitting.iter().map(|fit| &fit.closeness).min() else {
        return every(Reason::NoValueFits { turned_down, inner });
    };
    let best: Vec<&[Value]> = fitting
        .iter()
        .filter(|fit| fit.closeness == *closest)
        .map(|fit| fit.values.as_slice())
        .collect();
    let mut decisions = Vec::with_capacity(unknowns.len());
    for (at, (unknown, sort)) in unknowns.into_iter().enumerate() {
        let first = &best[0][at];
        let differing = best[1..]
            .iter()
            .map(|values| &values[at])
            .find(|value| value.content_hash() != first.content_hash());
        let decision = match differing {
            None => Decision::decided(first.clone(), SettledBy::Pinned),
            Some(_) if sort == UnknownSort::Real => {
                return PartAnswer::Failure(SolveFailure::NotBuiltYet {
                    kind: UnbuiltSolve::WrittenObjectiveOrDefault,
                });
            }
            Some(other) => Decision::NotDecided(Reason::NotUnique {
                shown: Box::new([first.clone(), other.clone()]),
            }),
        };
        decisions.push((unknown, decision));
    }
    PartAnswer::Decisions(decisions)
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::{
        Decision, Reason, SettledBy, SolveFailure, StoppedBy, UnbuiltSolve, UnknownSort,
    };
    use reify_ir::Value;

    use super::{Fitting, PartAnswer, PartOutcome, ShowsNothing, answer};
    use crate::closeness::Closeness;

    const D: UnknownSort = UnknownSort::Discrete;
    const R: UnknownSort = UnknownSort::Real;

    /// `value` decided where fit and the `==` comparison left it one value.
    fn pinned(value: Value) -> Decision {
        Decision::decided(value, SettledBy::Pinned)
    }

    fn outcome(unknowns: &[(&'static str, UnknownSort)]) -> PartOutcome<&'static str> {
        PartOutcome {
            unknowns: unknowns.to_vec(),
            fitting: Vec::new(),
            turned_down: Vec::new(),
            inner: None,
            shows_nothing: None,
            stopped: None,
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
                ("a", pinned(Value::Int(3))),
                ("b", pinned(Value::length(0.005))),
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
            vec![("x", pinned(Value::length(0.02)))]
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
                ("wall", pinned(Value::Int(2))),
                ("n", not_unique([Value::Int(1), Value::Int(3)])),
            ]
        );
    }

    /// A candidate the best beats takes no part in the judgement.
    #[test]
    fn a_fitting_candidate_that_is_not_best_makes_nothing_not_unique() {
        let mut part = outcome(&[("n", D)]);
        part.fitting = vec![fits(ints(&[1]), &[0.5]), fits(ints(&[2]), &[])];
        assert_eq!(decisions(answer(part)), vec![("n", pinned(Value::Int(2)))]);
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
                ("x", pinned(Value::length(0.004))),
            ]
        );
    }

    /// C4: a trial that showed nothing gives "none found", whatever other
    /// candidates were turned down.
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

    // Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
    /// C4: the outer solve may not count a candidate whose trial showed
    /// nothing as not fitting. Its closeness is unknown, so it could be the
    /// sole best, and deciding the candidate that fits could break C3: the
    /// part answers the inner solve's own failure whatever fits.
    #[test]
    fn a_trial_that_showed_an_inner_failure_answers_that_failure_though_another_candidate_fits() {
        let mut part = outcome(&[("n", D)]);
        part.fitting = vec![fits(ints(&[2]), &[])];
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        part.shows_nothing = Some(ShowsNothing::Failure(inner.clone()));
        let PartAnswer::Failure(failure) = answer(part) else {
            panic!("the inner solve's own failure, whatever fits");
        };
        assert_eq!(failure, inner);
    }

    // Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
    /// C4: a trial whose inner solve answered "none found" shows nothing,
    /// so every unknown of the part answers "none found" whatever fits.
    #[test]
    fn a_trial_that_showed_none_found_answers_none_found_though_another_candidate_fits() {
        let mut part = outcome(&[("a", D), ("b", R)]);
        part.fitting = vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])];
        part.shows_nothing = Some(ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
        let none_found = Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: vec![],
        });
        assert_eq!(
            decisions(answer(part)),
            vec![("a", none_found.clone()), ("b", none_found)]
        );
    }

    fn stopped_at(limit: u64) -> StoppedBy {
        StoppedBy::Setting {
            key: "discrete_combinations",
            value: limit,
        }
    }

    /// A search that stopped has not tried every candidate, so it cannot
    /// claim a best: every unknown of the part answers "none found",
    /// naming what stopped it, whatever fits.
    #[test]
    fn a_stopped_part_answers_none_found_naming_the_setting_whatever_fits() {
        let mut part = outcome(&[("a", D), ("b", R)]);
        part.fitting = vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])];
        part.stopped = Some(stopped_at(4));
        let none_found = Decision::NotDecided(Reason::NoneFound {
            stopped_by: stopped_at(4),
            tie: Vec::new(),
        });
        assert_eq!(
            decisions(answer(part)),
            vec![("a", none_found.clone()), ("b", none_found)]
        );
    }

    /// C4 is judged first: a trial that showed nothing gives the part its
    /// answer though the search also stopped.
    #[test]
    fn a_trial_that_showed_nothing_outranks_the_stop() {
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        let mut part = outcome(&[("n", D)]);
        part.fitting = vec![fits(ints(&[2]), &[])];
        part.shows_nothing = Some(ShowsNothing::Failure(inner.clone()));
        part.stopped = Some(stopped_at(4));
        let PartAnswer::Failure(failure) = answer(part) else {
            panic!("the inner solve's own failure, though the search stopped");
        };
        assert_eq!(failure, inner);

        let mut part = outcome(&[("n", D)]);
        part.shows_nothing = Some(ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
        part.stopped = Some(stopped_at(4));
        assert_eq!(
            decisions(answer(part)),
            vec![(
                "n",
                Decision::NotDecided(Reason::NoneFound {
                    stopped_by: StoppedBy::NoCandidates,
                    tie: Vec::new(),
                })
            )]
        );
    }
}
