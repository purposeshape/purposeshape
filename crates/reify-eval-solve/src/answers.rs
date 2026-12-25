//! A part's answer (specification 2.3; docs/prds/solve-on-the-core.md
//! section 5.5 step 6), from what acceptance made of each candidate tried:
//! the fitting candidates with their closeness and the terms the part
//! uses, the constraints that turned candidates down, the inner solve's
//! reason where one was the cause, and whether a trial showed nothing.
//! Pure.
//!
//! C4 is judged first, conservatively: where any trial showed nothing, the
//! part answers what the first such trial showed, "none found" or the inner
//! solve's own failure, whatever fits. The outer solve may not count that
//! candidate as not fitting, and its closeness is unknown, so it could be
//! the sole best. Specification Part 3 lets the answer be settled where it
//! can be settled without that candidate; that check is not built, so the
//! reference never settles it. That is never wrong, since "none found" is
//! always allowed, but it is less precise than the definition.
//!
//! Then the stop: where the search stopped before it proposed every
//! candidate it has, a setting having run out (section 5.10), every unknown
//! of the part answers "none found", naming what stopped it, whatever fits:
//! a candidate not tried could have been the best, so the part claims none
//! (5.5 step 3), and no rank or default runs. The best point it reached is
//! leaf η's (#11843) to report. Otherwise, with no fitting candidate, each
//! unknown answers "no value fits", a value and never a failure (2.7).
//!
//! Then the three comparisons of 2.2, in order (leaf ζ #11842): the
//! fitting candidates no fitting one is closer than (the `==`s), then the
//! written objectives rank by rank ([`ranks`]), which may stop with a
//! reason for every unknown still open. An unknown with one value among
//! the candidates left is decided, saying what settled it. For the others:
//! - where one is discrete, or real and read directly by a used term, or
//!   real and left separate values by the `==` comparison (a fitting
//!   candidate agreeing with one left on every other unknown is less
//!   close), each unknown still open is not unique, two values shown: the
//!   default never ranks across such an unknown;
//! - otherwise two or more real unknowns are the rooms search's, not built
//!   yet (#12086), a failure that covers the solve;
//! - and one is the default's ([`Compared::Default`], [`DefaultAsk`]): the
//!   solve drives the stretch finder's trials, and
//!   [`DefaultAsk::answered`] gives the part its decisions.
//!
//! A part answered before the ranks (C4, the stop, no fit) records each
//! rank its fitting candidates' terms show as not reached, so a report can
//! tell a part with no objective from one whose objectives a stop left
//! unreached; with no fitting candidate it records none.

use reify_eval_instances::{
    ConstraintName, Decision, Edge, InnerReason, RankRecord, Reason, SettledBy, Side, SolveFailure,
    StoppedBy, UnbuiltSolve, UnknownSort,
};
use reify_ir::Value;

use crate::closeness::Closeness;
use crate::ranks::{self, Candidate, Ranked, TermReading};
use crate::stretch::StretchAnswer;

/// What acceptance made of a part's candidates, gathered one trial at a
/// time ([`PartOutcome::new`], then one call per trial).
#[derive(Debug, Clone)]
pub(crate) struct PartOutcome<U> {
    /// The part's unknowns, in the order of each candidate's values, each
    /// with its sort.
    unknowns: Vec<(U, UnknownSort)>,
    /// Each unknown's listed values, in the part's order.
    listed: Vec<Vec<Value>>,
    /// Each candidate that fits, in the order tried.
    fitting: Vec<Fitting<U>>,
    /// The constraints that turned a candidate down, in first-read order,
    /// each once.
    turned_down: Vec<ConstraintName>,
    /// The inner solve that decided nothing, where it turned one down.
    inner: Option<InnerReason>,
    /// What the first trial that showed nothing showed. The first alone is
    /// kept: any such trial makes it the part's answer (C4), as the
    /// reference does not check whether the answer can be settled without
    /// that candidate.
    shows_nothing: Option<ShowsNothing>,
    /// What stopped the search before it proposed every candidate it has.
    stopped: Option<StoppedBy>,
}

impl<U> PartOutcome<U> {
    /// The outcome of a part whose unknowns are `unknowns`, in the order
    /// of each candidate's values, each with its sort, listed `listed`,
    /// before any trial; `stopped` is what stopped its search before it
    /// proposed every candidate it has.
    pub(crate) fn new(
        unknowns: Vec<(U, UnknownSort)>,
        listed: Vec<Vec<Value>>,
        stopped: Option<StoppedBy>,
    ) -> Self {
        Self {
            unknowns,
            listed,
            fitting: Vec::new(),
            turned_down: Vec::new(),
            inner: None,
            shows_nothing: None,
            stopped,
        }
    }

    /// A trial whose candidate fits, after every one tried before.
    pub(crate) fn fits(&mut self, fitting: Fitting<U>) {
        self.fitting.push(fitting);
    }

    /// A trial whose candidate the constraints `by`, in the order read,
    /// turned down, and `inner`, the inner solve that decided nothing where
    /// it was a cause: each constraint kept once, in first-read order, and
    /// the first inner reason.
    pub(crate) fn turned_down(&mut self, by: Vec<ConstraintName>, inner: Option<InnerReason>) {
        for constraint in by {
            if !self.turned_down.contains(&constraint) {
                self.turned_down.push(constraint);
            }
        }
        if self.inner.is_none() {
            self.inner = inner;
        }
    }

    /// A trial that showed `nothing`: the first such is kept (C4).
    pub(crate) fn showed_nothing(&mut self, nothing: ShowsNothing) {
        self.shows_nothing.get_or_insert(nothing);
    }
}

/// A fitting candidate: its values in the part's order, how close it meets
/// its `==`s, and each term the part uses as its trial read it.
#[derive(Debug, Clone)]
pub(crate) struct Fitting<U> {
    pub(crate) values: Vec<Value>,
    pub(crate) closeness: Closeness,
    pub(crate) terms: Vec<TermReading<U>>,
}

impl<U: Clone> Fitting<U> {
    /// The candidate the ranks compare.
    fn candidate(&self) -> Candidate<U> {
        Candidate {
            values: self.values.clone(),
            terms: self.terms.clone(),
        }
    }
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

/// A part's answer: a decision for each of its unknowns, in its order, or a
/// failure that covers the solve.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PartAnswer<U> {
    Decisions(Vec<(U, Decision)>),
    Failure(SolveFailure),
}

/// What the comparisons make of a part: its answer, or its one real unknown
/// left to the default, which the solve drives through trials into an
/// answer ([`DefaultAsk::answered`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Compared<U> {
    Answer(PartAnswer<U>),
    Default(DefaultAsk<U>),
}

/// What the comparisons make of a part, with what each of its ranks did.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answered<U> {
    pub(crate) answer: Compared<U>,
    pub(crate) ranks: Vec<RankRecord>,
}

/// The one real unknown of a part left for the default (PRD 5.6 step 1),
/// every other unknown decided.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DefaultAsk<U> {
    /// The part's unknowns, in its order, each with its decision; none for
    /// the default's.
    decisions: Vec<(U, Option<Decision>)>,
    /// The default's unknown's place in the part's order.
    at: usize,
    /// A candidate left: every other unknown holds its value.
    held: Vec<Value>,
    /// Each listed value of the default's unknown, with whether the
    /// candidate holding every other unknown fits there.
    pub(crate) listed: Vec<(Value, bool)>,
    /// Its values among the candidates the comparisons before it left.
    pub(crate) left: Vec<Value>,
}

impl<U: Clone> DefaultAsk<U> {
    /// The candidate with the default's unknown at `value`, every other
    /// held.
    pub(crate) fn candidate(&self, value: Value) -> Vec<Value> {
        let mut candidate = self.held.clone();
        candidate[self.at] = value;
        candidate
    }

    /// The part's answer where a trial the default asked for showed
    /// `nothing` (C4).
    pub(crate) fn shown_nothing(&self, nothing: ShowsNothing) -> PartAnswer<U> {
        shown_nothing(self.decisions.iter().map(|(unknown, _)| unknown), nothing)
    }

    /// The part's decisions, the default having found `found`.
    pub(crate) fn answered(self, found: StretchAnswer) -> Vec<(U, Decision)> {
        let defaulted = match found {
            StretchAnswer::Midpoint { value, stretch }
            | StretchAnswer::MostRoom { value, stretch } => Decision::decided(
                value,
                SettledBy::Default {
                    stretch: Box::new(stretch),
                },
            ),
            StretchAnswer::NotUnique(shown) => Decision::NotDecided(Reason::NotUnique {
                shown: Box::new(shown),
            }),
            StretchAnswer::NoneFound { missing_bound } => none_found(StoppedBy::RangeEdge {
                edge: match missing_bound {
                    Side::Below => Edge::Lower,
                    Side::Above => Edge::Upper,
                },
                missing_bound,
            }),
            StretchAnswer::MidpointDoesNotFit { .. } => none_found(StoppedBy::MidpointDoesNotFit),
        };
        let mut defaulted = Some(defaulted);
        self.decisions
            .into_iter()
            .map(|(unknown, decision)| {
                let decision = decision
                    .or_else(|| defaulted.take())
                    .expect("one unknown is the default's");
                (unknown, decision)
            })
            .collect()
    }
}

fn none_found(stopped_by: StoppedBy) -> Decision {
    Decision::NotDecided(Reason::NoneFound {
        stopped_by,
        tie: Vec::new(),
    })
}

/// The answer of a part whose unknowns are `unknowns` where a trial showed
/// `nothing` (C4): the inner solve's own failure, or "none found" for
/// every unknown.
fn shown_nothing<'u, U: Clone + 'u>(
    unknowns: impl Iterator<Item = &'u U>,
    nothing: ShowsNothing,
) -> PartAnswer<U> {
    match nothing {
        ShowsNothing::Failure(failure) => PartAnswer::Failure(failure),
        ShowsNothing::NoneFound { stopped_by, tie } => PartAnswer::Decisions(
            unknowns
                .map(|unknown| {
                    let reason = Reason::NoneFound {
                        stopped_by: stopped_by.clone(),
                        tie: tie.clone(),
                    };
                    (unknown.clone(), Decision::NotDecided(reason))
                })
                .collect(),
        ),
    }
}

/// What the comparisons make of the part `outcome` describes, and what
/// each of its ranks did. A part answered before the ranks (C4, a setting's
/// stop, no fit) records the ranks its fitting candidates' terms show, each
/// not reached; with no fitting candidate, none.
pub(crate) fn answer<U: Clone + PartialEq>(outcome: PartOutcome<U>) -> Answered<U> {
    let PartOutcome {
        unknowns,
        listed,
        fitting,
        turned_down,
        inner,
        shows_nothing,
        stopped,
    } = outcome;
    if let Some(nothing) = shows_nothing {
        let answer = shown_nothing(unknowns.iter().map(|(unknown, _)| unknown), nothing);
        return before_the_ranks(&fitting, answer);
    }
    if let Some(stopped_by) = stopped {
        let reason = Reason::NoneFound {
            stopped_by,
            tie: Vec::new(),
        };
        return before_the_ranks(&fitting, every(&unknowns, &reason));
    }
    let Some(closest) = fitting.iter().map(|fit| &fit.closeness).min() else {
        let reason = Reason::NoValueFits { turned_down, inner };
        return before_the_ranks(&fitting, every(&unknowns, &reason));
    };
    let best: Vec<Candidate<U>> = fitting
        .iter()
        .filter(|fit| fit.closeness == *closest)
        .map(Fitting::candidate)
        .collect();
    let ranked = ranks::rank(&best);
    let left: Vec<&Candidate<U>> = ranked.left.iter().map(|&at| &best[at]).collect();
    let answer = compared(&unknowns, &listed, &fitting, closest, &left, &ranked);
    Answered {
        answer,
        ranks: ranked.ranks,
    }
}

/// `answer`, given before any rank was reached, with each rank the terms
/// of `fitting` show recorded as not reached.
fn before_the_ranks<U: Clone>(fitting: &[Fitting<U>], answer: PartAnswer<U>) -> Answered<U> {
    let candidates: Vec<Candidate<U>> = fitting.iter().map(Fitting::candidate).collect();
    Answered {
        answer: Compared::Answer(answer),
        ranks: ranks::not_reached(&candidates),
    }
}

/// Every unknown of `unknowns` not decided, for `reason`.
fn every<U: Clone>(unknowns: &[(U, UnknownSort)], reason: &Reason) -> PartAnswer<U> {
    PartAnswer::Decisions(
        unknowns
            .iter()
            .map(|(unknown, _)| (unknown.clone(), Decision::NotDecided(reason.clone())))
            .collect(),
    )
}

/// What the ranks `ranked` leave of a part whose unknowns are `unknowns`,
/// listed `listed`, of which `fitting` fit, the closest `closest`, the
/// candidates left `left`: each unknown with one value among them decided,
/// saying what settled it; the others given the rank's reason where a rank
/// stopped, else not unique, else left to the default where one real
/// unknown is open, else the rooms search's, not built yet (#12086).
fn compared<U: Clone + PartialEq>(
    unknowns: &[(U, UnknownSort)],
    listed: &[Vec<Value>],
    fitting: &[Fitting<U>],
    closest: &Closeness,
    left: &[&Candidate<U>],
    ranked: &Ranked,
) -> Compared<U> {
    let first = &left[0].values;
    let settled_at = |at: usize| {
        ranked.settled[at]
            .as_ref()
            .map(|settled| Decision::decided(first[at].clone(), settled.clone()))
    };
    let each = |open: &dyn Fn(usize) -> Decision| {
        Compared::Answer(PartAnswer::Decisions(
            unknowns
                .iter()
                .enumerate()
                .map(|(at, (unknown, _))| {
                    (unknown.clone(), settled_at(at).unwrap_or_else(|| open(at)))
                })
                .collect(),
        ))
    };
    if let Some(reason) = &ranked.stop {
        return each(&|_| Decision::NotDecided(reason.clone()));
    }
    let open: Vec<usize> = (0..unknowns.len())
        .filter(|&at| ranked.settled[at].is_none())
        .collect();
    let never_the_defaults = open.iter().any(|&at| {
        let (unknown, sort) = &unknowns[at];
        *sort != UnknownSort::Real
            || read_directly(left, unknown)
            || equality_separates(fitting, closest, left, at)
    });
    match open[..] {
        _ if never_the_defaults || open.is_empty() => each(&|at| not_unique(left, at)),
        [at] => {
            let decisions = unknowns
                .iter()
                .enumerate()
                .map(|(place, (unknown, _))| (unknown.clone(), settled_at(place)))
                .collect();
            Compared::Default(default_ask(decisions, &listed[at], fitting, left, at))
        }
        _ => Compared::Answer(PartAnswer::Failure(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::SeveralTiedRealUnknowns,
        })),
    }
}

/// The default's ask for the unknown at `at`, listed `listed`, the one the
/// candidates `left` leave open, every unknown with its decision in
/// `decisions` (none for that one): every other unknown held at the first
/// candidate left's value, each listed value with whether the candidate
/// holding the others fits there (one of `fitting`), and the unknown's
/// values among `left`, each once.
fn default_ask<U>(
    decisions: Vec<(U, Option<Decision>)>,
    listed: &[Value],
    fitting: &[Fitting<U>],
    left: &[&Candidate<U>],
    at: usize,
) -> DefaultAsk<U> {
    let held = left[0].values.clone();
    let listed = listed
        .iter()
        .map(|value| {
            let mut candidate = held.clone();
            candidate[at] = value.clone();
            let fits = fitting.iter().any(|fit| same(&fit.values, &candidate));
            (value.clone(), fits)
        })
        .collect();
    let mut values: Vec<Value> = Vec::new();
    for candidate in left {
        let value = &candidate.values[at];
        if !values
            .iter()
            .any(|seen| seen.content_hash() == value.content_hash())
        {
            values.push(value.clone());
        }
    }
    DefaultAsk {
        decisions,
        at,
        held,
        listed,
        left: values,
    }
}

/// Not unique, showing the first candidate of `left` and the first after
/// it that differs at `at`.
fn not_unique<U>(left: &[&Candidate<U>], at: usize) -> Decision {
    let first = &left[0].values[at];
    let other = left[1..]
        .iter()
        .map(|candidate| &candidate.values[at])
        .find(|value| value.content_hash() != first.content_hash())
        .expect("an open unknown has several values among the candidates left");
    Decision::NotDecided(Reason::NotUnique {
        shown: Box::new([first.clone(), other.clone()]),
    })
}

/// Whether a term the part uses reads `unknown` directly, under any
/// candidate left.
fn read_directly<U: PartialEq>(left: &[&Candidate<U>], unknown: &U) -> bool {
    left.iter()
        .flat_map(|candidate| &candidate.terms)
        .any(|reading| reading.read_directly_by.contains(unknown))
}

/// Whether the `==` comparison leaves the unknown at `at` separate values:
/// some fitting candidate less close than `closest` agrees with a
/// candidate left on every other unknown.
fn equality_separates<U>(
    fitting: &[Fitting<U>],
    closest: &Closeness,
    left: &[&Candidate<U>],
    at: usize,
) -> bool {
    fitting
        .iter()
        .filter(|fit| fit.closeness != *closest)
        .any(|fit| {
            left.iter().any(|candidate| {
                fit.values
                    .iter()
                    .zip(&candidate.values)
                    .enumerate()
                    .all(|(place, (a, b))| place == at || a.content_hash() == b.content_hash())
            })
        })
}

/// Whether two candidates hold the same values.
fn same(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.content_hash() == b.content_hash())
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::{
        Decision, Reason, SettledBy, SolveFailure, StoppedBy, UnbuiltSolve, UnknownSort,
    };
    use reify_ir::Value;

    use reify_core::{PathName, PathStep};
    use reify_eval_instances::{Edge, ObjectiveLine, Side, Stretch, Writer};
    use reify_eval_source::Sense;

    use super::{Answered, Compared, Fitting, PartAnswer, PartOutcome, ShowsNothing, answer};
    use crate::closeness::Closeness;
    use crate::ranks::{TermRead, TermReading, UsedTerm};
    use crate::stretch::StretchAnswer;

    const D: UnknownSort = UnknownSort::Discrete;
    const R: UnknownSort = UnknownSort::Real;

    /// `value` decided where fit and the `==` comparison left it one value.
    fn pinned(value: Value) -> Decision {
        Decision::decided(value, SettledBy::Pinned)
    }

    /// The outcome of a part of `unknowns`, none listed, whose search was
    /// not stopped, before any trial.
    fn outcome(unknowns: &[(&'static str, UnknownSort)]) -> PartOutcome<&'static str> {
        PartOutcome::new(unknowns.to_vec(), vec![Vec::new(); unknowns.len()], None)
    }

    /// The outcome of a part of `unknowns` listed `listed`, before any
    /// trial.
    fn listed(
        unknowns: &[(&'static str, UnknownSort)],
        listed: Vec<Vec<Value>>,
    ) -> PartOutcome<&'static str> {
        PartOutcome::new(unknowns.to_vec(), listed, None)
    }

    /// The outcome of a part of `unknowns`, none listed, whose search
    /// `stopped_by` stopped, before any trial.
    fn stopped(
        unknowns: &[(&'static str, UnknownSort)],
        stopped_by: StoppedBy,
    ) -> PartOutcome<&'static str> {
        PartOutcome::new(
            unknowns.to_vec(),
            vec![Vec::new(); unknowns.len()],
            Some(stopped_by),
        )
    }

    /// `part` after one trial for each of `fitting`, in order, whose
    /// candidate fits.
    fn fit_all(part: &mut PartOutcome<&'static str>, fitting: Vec<Fitting<&'static str>>) {
        for candidate in fitting {
            part.fits(candidate);
        }
    }

    fn fits(values: Vec<Value>, misses: &[f64]) -> Fitting<&'static str> {
        Fitting {
            values,
            closeness: Closeness::missing(misses),
            terms: Vec::new(),
        }
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn decisions(answered: Answered<&'static str>) -> Vec<(&'static str, Decision)> {
        match answered.answer {
            Compared::Answer(PartAnswer::Decisions(decisions)) => decisions,
            other => panic!("decisions, not {other:?}"),
        }
    }

    fn failure(answered: Answered<&'static str>) -> SolveFailure {
        match answered.answer {
            Compared::Answer(PartAnswer::Failure(failure)) => failure,
            other => panic!("a failure that covers the solve, not {other:?}"),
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
        fit_all(
            &mut part,
            vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
        );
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
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::length(0.01)], &[0.5]),
                fits(vec![Value::length(0.02)], &[]),
                fits(vec![Value::length(0.03)], &[0.9]),
            ],
        );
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
        fit_all(
            &mut part,
            vec![
                fits(ints(&[2, 1]), &[]),
                fits(ints(&[2, 1]), &[]),
                fits(ints(&[2, 3]), &[]),
            ],
        );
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
        fit_all(
            &mut part,
            vec![fits(ints(&[1]), &[0.5]), fits(ints(&[2]), &[])],
        );
        assert_eq!(decisions(answer(part)), vec![("n", pinned(Value::Int(2)))]);
    }

    #[test]
    fn an_unknown_of_other_sort_differing_across_the_best_is_not_unique() {
        let mut part = outcome(&[("label", UnknownSort::Other)]);
        let text = |text: &str| Value::String(text.to_owned());
        fit_all(
            &mut part,
            vec![fits(vec![text("a")], &[]), fits(vec![text("b")], &[])],
        );
        assert_eq!(
            decisions(answer(part)),
            vec![("label", not_unique([text("a"), text("b")]))]
        );
    }

    /// A real unknown that differs across the best, no objective reading
    /// it and no `==` separating its values, is the default's to choose
    /// (spec 2.2, "Third"): its listed values with whether the candidate
    /// holding every other unknown fits there, and its values left.
    #[test]
    fn a_real_unknown_differing_across_the_best_is_the_defaults() {
        let mut part = listed(
            &[("n", D), ("x", R)],
            vec![
                ints(&[1, 2]),
                [0.002, 0.004, 0.006, 0.008].map(Value::length).to_vec(),
            ],
        );
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::Int(1), Value::length(0.004)], &[]),
                fits(vec![Value::Int(1), Value::length(0.006)], &[]),
                fits(vec![Value::Int(2), Value::length(0.008)], &[0.5]),
            ],
        );
        let Compared::Default(ask) = answer(part).answer else {
            panic!("the default's to choose");
        };
        assert_eq!(
            ask.listed,
            vec![
                (Value::length(0.002), false),
                (Value::length(0.004), true),
                (Value::length(0.006), true),
                (Value::length(0.008), false),
            ]
        );
        assert_eq!(ask.left, vec![Value::length(0.004), Value::length(0.006)]);
        assert_eq!(
            ask.candidate(Value::length(0.005)),
            vec![Value::Int(1), Value::length(0.005)]
        );

        let stretch = Stretch {
            low: Value::length(0.003),
            high: Value::length(0.007),
        };
        let found = StretchAnswer::Midpoint {
            value: Value::length(0.005),
            stretch: stretch.clone(),
        };
        assert_eq!(
            ask.clone().answered(found),
            vec![
                ("n", pinned(Value::Int(1))),
                (
                    "x",
                    Decision::decided(
                        Value::length(0.005),
                        SettledBy::Default {
                            stretch: Box::new(stretch)
                        }
                    )
                ),
            ]
        );
        let above = StretchAnswer::NoneFound {
            missing_bound: Side::Above,
        };
        assert_eq!(
            ask.clone().answered(above)[1].1,
            Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::RangeEdge {
                    edge: Edge::Upper,
                    missing_bound: Side::Above,
                },
                tie: Vec::new(),
            })
        );
        let broken = StretchAnswer::MidpointDoesNotFit {
            midpoint: Value::length(0.005),
        };
        assert_eq!(
            ask.answered(broken)[1].1,
            Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::MidpointDoesNotFit,
                tie: Vec::new(),
            })
        );
    }

    /// Two real unknowns left open are the rooms search's (#12086), a
    /// failure that covers the solve.
    #[test]
    fn two_real_unknowns_left_open_are_not_built_yet() {
        let mut part = outcome(&[("a", R), ("b", R)]);
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::length(0.002), Value::length(0.002)], &[]),
                fits(vec![Value::length(0.004), Value::length(0.002)], &[]),
                fits(vec![Value::length(0.002), Value::length(0.004)], &[]),
            ],
        );
        let failure = failure(answer(part));
        assert_eq!(
            failure,
            SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::SeveralTiedRealUnknowns
            }
        );
        assert_eq!(failure.task(), Some(12086));
    }

    /// A discrete unknown left open makes every unknown still open not
    /// unique: the default never ranks candidates that differ in it.
    #[test]
    fn a_discrete_unknown_left_open_leaves_a_real_one_open_not_unique() {
        let mut part = outcome(&[("n", D), ("x", R)]);
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::Int(1), Value::length(0.004)], &[]),
                fits(vec![Value::Int(2), Value::length(0.006)], &[]),
            ],
        );
        assert_eq!(
            decisions(answer(part)),
            vec![
                ("n", not_unique([Value::Int(1), Value::Int(2)])),
                (
                    "x",
                    not_unique([Value::length(0.004), Value::length(0.006)])
                ),
            ]
        );
    }

    fn objective(text: &str) -> ObjectiveLine {
        ObjectiveLine {
            writer: Writer::Below(vec![PathStep::Member(
                PathName::new("a").expect("an identifier"),
            )]),
            line: text.into(),
            sense: Sense::Minimize,
            in_braces_of: None,
        }
    }

    /// A term with the same value under every candidate, read directly by
    /// `readers`.
    fn flat_term(readers: &[&'static str]) -> TermReading<&'static str> {
        TermReading {
            used: UsedTerm {
                objective: objective("minimize k"),
                objective_at: 0,
                term: 0,
            },
            read: TermRead::Value(Value::Real(1.0)),
            read_directly_by: readers.to_vec(),
        }
    }

    /// A real unknown a used term reads directly and leaves with several
    /// values is not unique (2.2, "Third"); one it does not read directly is
    /// the default's.
    #[test]
    fn a_real_unknown_an_objective_reads_directly_is_not_unique() {
        let with_readers = |readers: &[&'static str]| {
            let mut part = listed(
                &[("x", R)],
                vec![[0.002, 0.004, 0.006, 0.008].map(Value::length).to_vec()],
            );
            fit_all(
                &mut part,
                [0.004, 0.006]
                    .map(|x| Fitting {
                        values: vec![Value::length(x)],
                        closeness: Closeness::missing(&[]),
                        terms: vec![flat_term(readers)],
                    })
                    .to_vec(),
            );
            answer(part)
        };
        let answered = with_readers(&["x"]);
        assert_eq!(
            answered
                .ranks
                .iter()
                .map(|rank| rank.did)
                .collect::<Vec<_>>(),
            vec![reify_eval_instances::RankDid::Flat]
        );
        assert_eq!(
            decisions(answered),
            vec![(
                "x",
                not_unique([Value::length(0.004), Value::length(0.006)])
            )]
        );
        assert!(matches!(with_readers(&[]).answer, Compared::Default(_)));
    }

    /// The `==` comparison leaves a real unknown separate values where a
    /// fitting candidate agreeing on every other unknown is less close:
    /// not unique, and the default does not choose.
    #[test]
    fn a_real_unknown_the_equality_leaves_separate_values_is_not_unique() {
        let mut part = listed(
            &[("side", R)],
            vec![vec![
                Value::Real(-1.0),
                Value::Real(0.9999999999),
                Value::Real(1.0),
            ]],
        );
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::Real(-1.0)], &[]),
                fits(vec![Value::Real(0.9999999999)], &[0.5]),
                fits(vec![Value::Real(1.0)], &[]),
            ],
        );
        assert_eq!(
            decisions(answer(part)),
            vec![("side", not_unique([Value::Real(-1.0), Value::Real(1.0)]))]
        );
    }

    /// A rank that conflicts stops the comparison: what has one value among
    /// the candidates left is decided, the rest have the reason.
    #[test]
    fn a_rank_that_conflicts_gives_every_unknown_still_open_its_reason() {
        let mut part = outcome(&[("n", D), ("x", R)]);
        let low = objective("minimize len");
        let high = ObjectiveLine {
            sense: Sense::Maximize,
            ..objective("maximize h")
        };
        let reads = |line: &ObjectiveLine, value: f64| TermReading {
            used: UsedTerm {
                objective: line.clone(),
                objective_at: 0,
                term: 0,
            },
            read: TermRead::Value(Value::length(value)),
            read_directly_by: Vec::new(),
        };
        fit_all(
            &mut part,
            [(0.004, 0.004), (0.006, 0.006)]
                .map(|(len, h)| Fitting {
                    values: vec![Value::Int(1), Value::length(len)],
                    closeness: Closeness::missing(&[]),
                    terms: vec![reads(&low, len), reads(&high, h)],
                })
                .to_vec(),
        );
        let conflict = Decision::NotDecided(Reason::ObjectivesConflict {
            rank: 0,
            objectives: vec![low, high],
        });
        assert_eq!(
            decisions(answer(part)),
            vec![("n", pinned(Value::Int(1))), ("x", conflict)]
        );
    }

    /// A real unknown with one value across the best is decided though a
    /// discrete one differs.
    #[test]
    fn a_real_unknown_with_one_value_across_the_best_is_decided() {
        let mut part = outcome(&[("n", D), ("x", R)]);
        fit_all(
            &mut part,
            vec![
                fits(vec![Value::Int(1), Value::length(0.004)], &[]),
                fits(vec![Value::Int(2), Value::length(0.004)], &[]),
            ],
        );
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
        part.showed_nothing(ShowsNothing::NoneFound {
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
        part.showed_nothing(ShowsNothing::Failure(inner.clone()));
        assert_eq!(failure(answer(part)), inner);
    }

    // Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
    /// C4: the outer solve may not count a candidate whose trial showed
    /// nothing as not fitting. Its closeness is unknown, so it could be the
    /// sole best, and deciding the candidate that fits could break C3: the
    /// part answers the inner solve's own failure whatever fits.
    #[test]
    fn a_trial_that_showed_an_inner_failure_answers_that_failure_though_another_candidate_fits() {
        let mut part = outcome(&[("n", D)]);
        fit_all(&mut part, vec![fits(ints(&[2]), &[])]);
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        part.showed_nothing(ShowsNothing::Failure(inner.clone()));
        assert_eq!(failure(answer(part)), inner);
    }

    // Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
    /// C4: a trial whose inner solve answered "none found" shows nothing,
    /// so every unknown of the part answers "none found" whatever fits.
    #[test]
    fn a_trial_that_showed_none_found_answers_none_found_though_another_candidate_fits() {
        let mut part = outcome(&[("a", D), ("b", R)]);
        fit_all(
            &mut part,
            vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
        );
        part.showed_nothing(ShowsNothing::NoneFound {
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
        let mut part = stopped(&[("a", D), ("b", R)], stopped_at(4));
        fit_all(
            &mut part,
            vec![fits(vec![Value::Int(3), Value::length(0.005)], &[])],
        );
        let none_found = Decision::NotDecided(Reason::NoneFound {
            stopped_by: stopped_at(4),
            tie: Vec::new(),
        });
        assert_eq!(
            decisions(answer(part)),
            vec![("a", none_found.clone()), ("b", none_found)]
        );
    }

    /// A part answered before the ranks, by a setting's stop or by a trial
    /// that showed nothing (C4), records each rank its fitting candidates'
    /// terms show as not reached, so a report can tell it from a part with
    /// no objective; a part none of whose candidates fits records none.
    #[test]
    fn a_part_answered_before_the_ranks_records_them_not_reached() {
        let reading = |len: f64| Fitting {
            values: vec![Value::length(len)],
            closeness: Closeness::missing(&[]),
            terms: vec![flat_term(&[])],
        };
        let not_reached = vec![reify_eval_instances::RankRecord {
            terms: vec![objective("minimize k")],
            did: reify_eval_instances::RankDid::NotReached,
        }];

        let mut part = stopped(&[("x", R)], stopped_at(2));
        fit_all(&mut part, vec![reading(0.004), reading(0.006)]);
        assert_eq!(answer(part).ranks, not_reached);

        let mut shown_nothing = outcome(&[("x", R)]);
        fit_all(&mut shown_nothing, vec![reading(0.004)]);
        shown_nothing.showed_nothing(ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
        assert_eq!(answer(shown_nothing).ranks, not_reached);

        assert_eq!(answer(outcome(&[("x", R)])).ranks, Vec::new());
    }

    /// C4 is judged first: a trial that showed nothing gives the part its
    /// answer though the search also stopped.
    #[test]
    fn a_trial_that_showed_nothing_outranks_the_stop() {
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        let mut part = stopped(&[("n", D)], stopped_at(4));
        fit_all(&mut part, vec![fits(ints(&[2]), &[])]);
        part.showed_nothing(ShowsNothing::Failure(inner.clone()));
        assert_eq!(failure(answer(part)), inner);

        let mut part = stopped(&[("n", D)], stopped_at(4));
        part.showed_nothing(ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        });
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

    /// Of two trials that showed nothing, the first gives the part its
    /// answer (C4): a later one does not replace it, in either order.
    #[test]
    fn of_two_trials_that_showed_nothing_the_first_is_kept() {
        let inner = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        let none_found = ShowsNothing::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        };

        let mut part = outcome(&[("n", D)]);
        part.showed_nothing(ShowsNothing::Failure(inner.clone()));
        part.showed_nothing(none_found.clone());
        assert_eq!(failure(answer(part)), inner);

        let mut part = outcome(&[("n", D)]);
        part.showed_nothing(none_found);
        part.showed_nothing(ShowsNothing::Failure(inner));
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

    /// Fitting candidates are kept in the order their trials ran: an
    /// unknown left not unique shows the first fitting value first.
    #[test]
    fn fitting_candidates_are_kept_in_the_order_tried() {
        let in_order = |first: i64, second: i64| {
            let mut part = outcome(&[("n", D)]);
            part.fits(fits(ints(&[first]), &[]));
            part.fits(fits(ints(&[second]), &[]));
            decisions(answer(part))
        };
        assert_eq!(
            in_order(3, 1),
            vec![("n", not_unique([Value::Int(3), Value::Int(1)]))]
        );
        assert_eq!(
            in_order(1, 3),
            vec![("n", not_unique([Value::Int(1), Value::Int(3)]))]
        );
    }
}
