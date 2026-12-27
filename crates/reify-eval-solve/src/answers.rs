//! A part's answer (specification 2.3; docs/prds/solve-on-the-core.md
//! section 5.5 step 6), from what acceptance made of each candidate tried:
//! the fitting candidates with their closeness and the terms the part
//! uses, the candidates turned down with the verdicts that turned them
//! down, the inner solve's reason where one was the cause, and whether a
//! trial showed nothing, each with every verdict its trial read. Pure.
//! Which candidates are best points, and what "no value fits" names, is
//! [`best_points`]'s; this module only calls it.
//!
//! C4 is judged first, conservatively: where any trial showed nothing, the
//! part answers what one such trial showed, "none found" or the inner
//! solve's own failure, whatever fits. The outer solve may not count that
//! candidate as not fitting, and its closeness is unknown, so it could be
//! the sole best. Specification Part 3 lets the answer be settled where it
//! can be settled without that candidate; that check is not built, so the
//! reference never settles it. That is never wrong, since "none found" is
//! always allowed, but it is less precise than the definition.
//!
//! Which trial that is never rests on the order the trials ran (C5; built
//! by #13046, the check's reading 2, while gate θ₁ #11844 has not ruled):
//! a failure inside outranks a "none found" inside
//! ([`ShowsNothing::outranks`]); between two of one kind, the trial whose
//! candidate comes first in the part's value order
//! ([`NothingShown::stronger`]): values compared unknown by unknown in the
//! part's order, each by its SI number where both have one, a number
//! before a value that has none, then by content hash. The kept trial's
//! candidate and verdicts are the point its "none found" carries, so the
//! answer and its point always come from one trial
//! ([`NothingShown::answer`]). The default's trials are kept by the same
//! rule: where a part's open unknowns are shown by the default under
//! several holdings, every holding's ask runs and the stronger of their
//! trials that showed nothing is answered ([`ShownAsk::shown_nothing`]).
//!
//! Then the stop: where the search stopped before it proposed every
//! candidate it has, a setting having run out (section 5.10), every unknown
//! of the part answers "none found", naming what stopped it, whatever fits:
//! a candidate not tried could have been the best, so the part claims none
//! (5.5 step 3), and no rank or default runs; it carries the best point it
//! reached ([`best_points::BestPoints::best`]). C4's "none found" carries
//! the kept trial's candidate. Otherwise, with no
//! fitting candidate, each unknown answers "no value fits", a value and
//! never a failure (2.7), naming each constraint that turned a best point
//! down with its verdict at that trial.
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
//!   [`DefaultAsk::answered`] gives the part its decisions. Each value the
//!   finder checked, a midpoint it would give, judged whole, is put beside
//!   the candidates the first two comparisons left, and given only where
//!   the `==` comparison and the ranks keep every such value with no rank
//!   stopping (built by #13047); otherwise the values left stand, one
//!   decided as listed, several not unique.
//!
//! A part answered before the ranks (C4, the stop, no fit) records each
//! rank its fitting candidates' terms show as not reached, so a report can
//! tell a part with no objective from one whose objectives a stop left
//! unreached; with no fitting candidate it records none.

use std::cmp::Ordering;

use reify_eval_instances::{
    BestPoint, ConstraintName, Decision, Edge, InnerReason, RankRecord, Reason, SettledBy, Side,
    SolveFailure, StoppedBy, TrialVerdict, UnbuiltSolve, UnknownName, UnknownSort,
};
use reify_ir::Value;

use crate::best_points::{BestPoints, Point};
use crate::closeness::Closeness;
use crate::ranks::{self, Candidate, Ranked, TermReading};
use crate::si_number::{real, si_number};
use crate::stretch::StretchAnswer;

/// An unknown of a part, as the part's answer names it: by equality, and,
/// in a best point, by the name [`PartUnknown::best_point`] gives it.
pub(crate) trait PartUnknown: Clone + PartialEq {
    /// The best point holding `values`, one per unknown of `unknowns`, the
    /// part's, in its order, its trial reading `verdicts`.
    fn best_point(unknowns: &[Self], values: Vec<Value>, verdicts: Vec<TrialVerdict>) -> BestPoint;
}

impl PartUnknown for UnknownName {
    fn best_point(unknowns: &[Self], values: Vec<Value>, verdicts: Vec<TrialVerdict>) -> BestPoint {
        BestPoint {
            values: unknowns.iter().cloned().zip(values).collect(),
            verdicts,
        }
    }
}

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
    /// The best points of the candidates tried, and what they show.
    best: BestPoints<TrialVerdict>,
    /// The inner solve that decided nothing, where it turned one down.
    inner: Option<InnerReason>,
    /// The trial that showed nothing the part answers: of all such, the
    /// stronger by [`NothingShown::stronger`], whatever order they ran in.
    /// Any such trial makes it the part's answer (C4), as the reference
    /// does not check whether the answer can be settled without that
    /// candidate.
    shows_nothing: Option<NothingShown>,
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
            best: BestPoints::new(),
            inner: None,
            shows_nothing: None,
            stopped,
        }
    }

    /// A trial whose candidate fits, after every one tried before.
    pub(crate) fn fits(&mut self, fitting: Fitting<U>) {
        self.best.fits(
            fitting.values.clone(),
            &fitting.closeness,
            fitting.verdicts.clone(),
        );
        self.fitting.push(fitting);
    }

    /// A trial whose candidate `values` the verdicts `by`, one per
    /// constraint, in the order read, turned down, and a structure read
    /// where `unnamed`, its trial reading `verdicts`; `inner` is the inner
    /// solve that decided nothing where it was a cause, the first kept.
    pub(crate) fn turned_down(
        &mut self,
        values: Vec<Value>,
        by: Vec<TrialVerdict>,
        unnamed: bool,
        verdicts: Vec<TrialVerdict>,
        inner: Option<InnerReason>,
    ) {
        self.best.turned_down(values, by, unnamed, verdicts);
        if self.inner.is_none() {
            self.inner = inner;
        }
    }

    /// A trial of the candidate `values` that showed `nothing`, reading
    /// `verdicts`: kept where it is stronger than the one kept so far
    /// ([`NothingShown::stronger`]), so the order trials run in never
    /// decides which is kept (C4 with C5).
    pub(crate) fn showed_nothing(
        &mut self,
        values: Vec<Value>,
        nothing: ShowsNothing,
        verdicts: Vec<TrialVerdict>,
    ) {
        let shown = NothingShown {
            values,
            nothing,
            verdicts,
        };
        self.shows_nothing = Some(match self.shows_nothing.take() {
            Some(kept) => kept.stronger(shown),
            None => shown,
        });
    }
}

/// A fitting candidate: its values in the part's order, how close it meets
/// its `==`s, each term the part uses as its trial read it, and every
/// verdict its trial read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fitting<U> {
    pub(crate) values: Vec<Value>,
    pub(crate) closeness: Closeness,
    pub(crate) terms: Vec<TermReading<U>>,
    pub(crate) verdicts: Vec<TrialVerdict>,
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

impl ShowsNothing {
    /// Whether this outranks `other`, whatever order the two were read
    /// in: a failure inside outranks a "none found" inside, within one
    /// trial and across the trials of a part (the check's reading 2, built
    /// by #13046 while gate θ₁ #11844 has not ruled). Two of one kind
    /// outrank neither the other. The one statement of the rule: the
    /// trial's judgement (`acceptance`) and the part's fold
    /// ([`NothingShown::stronger`]) both ask it.
    pub(crate) fn outranks(&self, other: &ShowsNothing) -> bool {
        matches!(
            (self, other),
            (ShowsNothing::Failure(_), ShowsNothing::NoneFound { .. })
        )
    }
}

/// A trial that showed nothing: its candidate's values in the part's
/// order, what it showed, and every verdict it read, in the order read.
/// Kept whole, so the answer a part gives for it and the point that answer
/// carries come from one trial.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NothingShown {
    pub(crate) values: Vec<Value>,
    pub(crate) nothing: ShowsNothing,
    pub(crate) verdicts: Vec<TrialVerdict>,
}

impl NothingShown {
    /// The stronger of this and `other`, whichever was tried first (C5):
    /// the one whose nothing outranks the other's
    /// ([`ShowsNothing::outranks`]); between two of one kind, the one whose
    /// candidate comes first in the part's value order; with equal values,
    /// this one.
    pub(crate) fn stronger(self, other: Self) -> Self {
        if other.nothing.outranks(&self.nothing) {
            return other;
        }
        if self.nothing.outranks(&other.nothing) {
            return self;
        }
        match value_order(&other.values, &self.values) {
            Ordering::Less => other,
            Ordering::Equal | Ordering::Greater => self,
        }
    }

    /// The answer of a part whose unknowns are `unknowns`, in the order of
    /// this trial's values, where this is the trial it answers (C4): the
    /// inner solve's own failure, or "none found" for every unknown
    /// carrying this trial as its point. The one path from a kept trial to
    /// an answer, for a part's trials and the default's alike.
    pub(crate) fn answer<U: PartUnknown>(self, unknowns: &[U]) -> PartAnswer<U> {
        let point = U::best_point(unknowns, self.values, self.verdicts);
        shown_nothing(unknowns, self.nothing, Some(point))
    }
}

/// The part's value order of two candidates' values, each in the part's
/// order: the first unknown at which they differ decides, a value read by
/// its SI number ([`si_number`], the one reading every comparison of the
/// solve takes of a number) where both are numbers, a number before a
/// value that is none, and otherwise, or at equal numbers, by content
/// hash. A total order that no list order enters.
fn value_order(a: &[Value], b: &[Value]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(left, right)| {
            let by_number = match (si_number(left), si_number(right)) {
                (Some((x, _)), Some((y, _))) => x.total_cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            by_number.then_with(|| left.content_hash().0.cmp(&right.content_hash().0))
        })
        .find(|order| order.is_ne())
        .unwrap_or_else(|| a.len().cmp(&b.len()))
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
    /// Not unique for each unknown still open, where some of them are real
    /// unknowns the default would choose were the others decided: the solve
    /// drives the default for each such unknown with each value the
    /// candidates left give the others held ([`ShownAsk::answered`]).
    Shown(ShownAsk<U>),
}

/// A part whose open unknowns are not unique, each real one the default
/// would choose shown by what the default takes with the others held: the
/// default never ranks across another unknown left open (entries
/// `default-never-ranks-candidates-that-differ-in-an-integer` and
/// `default-never-ranks-across-a-real-unknown-an-objective-leaves-tied`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShownAsk<U> {
    /// The part's decisions, each open unknown not unique by the first two
    /// differing values among the candidates left.
    decisions: Vec<(U, Decision)>,
    /// Each such real unknown's place in the part's order, with the
    /// default's ask for each distinct holding of the other unknowns among
    /// the candidates left, in their order.
    pub(crate) asks: Vec<(usize, Vec<DefaultAsk<U>>)>,
}

impl<U> ShownAsk<U> {
    /// The part's answer where `kept`, of the trials the default asked for
    /// under every holding, is the stronger that showed nothing (C4, by
    /// [`NothingShown::stronger`]): that trial is the point it carries.
    pub(crate) fn shown_nothing(&self, kept: NothingShown) -> PartAnswer<U>
    where
        U: PartUnknown,
    {
        let unknowns: Vec<U> = self
            .decisions
            .iter()
            .map(|(unknown, _)| unknown.clone())
            .collect();
        kept.answer(&unknowns)
    }

    /// The part's decisions, the default having taken `found[i][j]` for
    /// the unknown of `asks[i]` under its `j`-th holding, where it took a
    /// value: each such unknown shown by the first two differing values it
    /// took, or, where it took fewer, by the candidates left as before.
    pub(crate) fn answered(self, found: Vec<Vec<Option<Value>>>) -> PartAnswer<U> {
        let mut decisions = self.decisions;
        for ((at, _), taken) in self.asks.iter().zip(found) {
            let mut values: Vec<Value> = Vec::new();
            for value in taken.into_iter().flatten() {
                if !values
                    .iter()
                    .any(|seen| seen.content_hash() == value.content_hash())
                {
                    values.push(value);
                }
            }
            if let [first, other, ..] = &values[..] {
                decisions[*at].1 = Decision::NotDecided(Reason::NotUnique {
                    shown: Box::new([first.clone(), other.clone()]),
                });
            }
        }
        PartAnswer::Decisions(decisions)
    }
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
    /// Each listed value where that candidate fits, with every verdict its
    /// trial read.
    fitting_trials: Vec<(Value, Vec<TrialVerdict>)>,
    /// Its values among the candidates the comparisons before it left.
    pub(crate) left: Vec<Value>,
    /// The candidates the comparisons before it left, as acceptance judged
    /// them: what a value the finder checked is put beside.
    beside: Vec<Fitting<U>>,
}

/// What the stretch finder found for a [`DefaultAsk`], through the trials
/// it asked for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FinderRun<U> {
    /// Its answer.
    pub(crate) answer: StretchAnswer,
    /// Each value of the default's unknown it tried, with every verdict its
    /// trial read, in the order tried.
    pub(crate) tried: Vec<(Value, Vec<TrialVerdict>)>,
    /// Each value it checked (a value it would give) that fit, judged
    /// whole: its candidate, closeness and the terms the part uses, in the
    /// order asked. Where the answer gives values it checked
    /// ([`StretchAnswer::checked`]), one for each, which
    /// [`DefaultAsk::standing`] asserts.
    pub(crate) checked: Vec<Fitting<U>>,
}

impl<U: PartUnknown> DefaultAsk<U> {
    /// The candidate with the default's unknown at `value`, every other
    /// held.
    pub(crate) fn candidate(&self, value: Value) -> Vec<Value> {
        let mut candidate = self.held.clone();
        candidate[self.at] = value;
        candidate
    }

    /// The part's unknowns, in its order.
    fn unknowns(&self) -> Vec<U> {
        self.decisions
            .iter()
            .map(|(unknown, _)| unknown.clone())
            .collect()
    }

    /// The part's answer where `shown`, a trial the default asked for, its
    /// values the whole candidate ([`DefaultAsk::candidate`]), showed
    /// nothing (C4): that trial is the point it carries.
    pub(crate) fn shown_nothing(&self, shown: NothingShown) -> PartAnswer<U> {
        shown.answer(&self.unknowns())
    }

    /// The point at the default's unknown's `value`, every other held, where
    /// one of `trials` (each such value with the verdicts its trial read)
    /// tried it; none where none did.
    fn point_at(&self, value: &Value, trials: &[(Value, Vec<TrialVerdict>)]) -> Option<BestPoint> {
        let (_, verdicts) = trials
            .iter()
            .find(|(tried, _)| tried.content_hash() == value.content_hash())?;
        Some(U::best_point(
            &self.unknowns(),
            self.candidate(value.clone()),
            verdicts.clone(),
        ))
    }

    /// The part's decisions, the default having found `run`. Where a value
    /// it checked is not kept beside the candidates left
    /// ([`DefaultAsk::standing`]), the values left stand. A run reaching a
    /// range edge carries the fitting listed value at that edge as its
    /// point, and a midpoint that did not fit its own trial.
    pub(crate) fn answered(self, run: FinderRun<U>) -> Vec<(U, Decision)> {
        if let Some(standing) = self.standing(&run) {
            return self.with_default(standing);
        }
        let tried = &run.tried;
        let defaulted = match run.answer {
            StretchAnswer::Midpoint { value, stretch }
            | StretchAnswer::MostRoom { value, stretch } => Decision::decided(
                value,
                SettledBy::Default {
                    stretch: Box::new(stretch),
                },
            ),
            StretchAnswer::TiedMidpoints(shown) | StretchAnswer::NotUnique(shown) => {
                Decision::NotDecided(Reason::NotUnique {
                    shown: Box::new(shown),
                })
            }
            StretchAnswer::NoneFound {
                missing_bound,
                edge,
            } => none_found(
                StoppedBy::RangeEdge {
                    edge: match missing_bound {
                        Side::Below => Edge::Lower,
                        Side::Above => Edge::Upper,
                    },
                    missing_bound,
                },
                self.point_at(&edge, &self.fitting_trials),
            ),
            StretchAnswer::MidpointDoesNotFit { midpoint } => none_found(
                StoppedBy::MidpointDoesNotFit,
                self.point_at(&midpoint, tried),
            ),
        };
        self.with_default(defaulted)
    }

    /// The value the default takes for its unknown from `run`, under this
    /// ask's holding of the others: the value it gives where the values it
    /// checked are kept, the one value left where they stand with one;
    /// none where several stand or the finder claims no value.
    pub(crate) fn taken(&self, run: &FinderRun<U>) -> Option<Value> {
        if let Some(standing) = self.standing(run) {
            return match standing {
                Decision::Decided(decided) => Some(decided.value().clone()),
                Decision::NotDecided(_) => None,
            };
        }
        match &run.answer {
            StretchAnswer::Midpoint { value, .. } | StretchAnswer::MostRoom { value, .. } => {
                Some(value.clone())
            }
            StretchAnswer::TiedMidpoints(_)
            | StretchAnswer::NotUnique(_)
            | StretchAnswer::NoneFound { .. }
            | StretchAnswer::MidpointDoesNotFit { .. } => None,
        }
    }

    /// The decision the values left give the default's unknown as they
    /// stand, where `run`'s answer gives values it checked
    /// ([`StretchAnswer::checked`]: the midpoint, or two tied midpoints)
    /// and, put beside the candidates left, the `==` comparison and the
    /// ranks do not keep every one of them, or a rank stops (specification
    /// 2.2: the default chooses only among the values the comparisons
    /// before it leave equally good). One value left is decided as listed,
    /// pinned; several are not unique, the first two shown. None where the
    /// answer gives no value it checked: most room gives listed values, and
    /// a midpoint that does not fit is "none found" whatever was checked
    /// before it.
    ///
    /// # Panics
    ///
    /// Where the run does not carry, in the order asked, one check judged
    /// whole for each value its answer gives that it checked: the solve
    /// keeps every check that fits, and the answer gives a checked value
    /// only where it fit, so a missing check is a fault of the solve, never
    /// a value to give unjudged.
    fn standing(&self, run: &FinderRun<U>) -> Option<Decision> {
        let claimed = run.answer.checked();
        if claimed.is_empty() {
            return None;
        }
        let carried: Vec<Option<&Value>> = run
            .checked
            .iter()
            .map(|fit| fit.values.get(self.at))
            .collect();
        assert!(
            claimed.len() == carried.len()
                && claimed.iter().zip(&carried).all(|(value, carried)| {
                    carried.is_some_and(|at| at.content_hash() == value.content_hash())
                }),
            "the finder's answer {:?} gives {} value(s) it checked, and the run carries {} \
             check(s) judged whole, at the default's unknown {:?}",
            run.answer,
            claimed.len(),
            carried.len(),
            carried,
        );
        if self.keeps(&run.checked) {
            return None;
        }
        Some(match &self.left[..] {
            [value] => Decision::decided(value.clone(), SettledBy::Pinned),
            [first, other, ..] => Decision::NotDecided(Reason::NotUnique {
                shown: Box::new([first.clone(), other.clone()]),
            }),
            [] => unreachable!("the default is asked only with values left"),
        })
    }

    /// Whether the first two comparisons of 2.2, over the candidates left
    /// with `checked` beside them, leave every one of `checked` with no rank
    /// stopping: a checked value as good as those left is kept, as is one
    /// strictly better.
    fn keeps(&self, checked: &[Fitting<U>]) -> bool {
        let together: Vec<Fitting<U>> = self.beside.iter().chain(checked).cloned().collect();
        let Some(FirstTwo { best, ranked, .. }) = first_two(&together) else {
            unreachable!("the candidates checked are some")
        };
        ranked.stop.is_none()
            && checked.iter().all(|fit| {
                ranked
                    .left
                    .iter()
                    .any(|&at| same(&best[at].values, &fit.values))
            })
    }

    /// The part's decisions, the default's unknown given `defaulted`.
    fn with_default(self, defaulted: Decision) -> Vec<(U, Decision)> {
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

/// "None found", stopped by `stopped_by`, carrying the point `best`.
fn none_found(stopped_by: StoppedBy, best: Option<BestPoint>) -> Decision {
    Decision::NotDecided(Reason::NoneFound {
        stopped_by,
        tie: Vec::new(),
        best: best.map(Box::new),
    })
}

/// The answer of a part whose unknowns are `unknowns` where a trial showed
/// `nothing` (C4), at the point `best`: the inner solve's own failure, or
/// "none found" for every unknown, carrying that point.
fn shown_nothing<U: Clone>(
    unknowns: &[U],
    nothing: ShowsNothing,
    best: Option<BestPoint>,
) -> PartAnswer<U> {
    match nothing {
        ShowsNothing::Failure(failure) => PartAnswer::Failure(failure),
        ShowsNothing::NoneFound { stopped_by, tie } => {
            let reason = Reason::NoneFound {
                stopped_by,
                tie,
                best: best.map(Box::new),
            };
            PartAnswer::Decisions(
                unknowns
                    .iter()
                    .map(|unknown| (unknown.clone(), Decision::NotDecided(reason.clone())))
                    .collect(),
            )
        }
    }
}

/// What the comparisons make of the part `outcome` describes, and what
/// each of its ranks did. A part answered before the ranks (C4, a setting's
/// stop, no fit) records the ranks its fitting candidates' terms show, each
/// not reached; with no fitting candidate, none.
pub(crate) fn answer<U: PartUnknown>(outcome: PartOutcome<U>) -> Answered<U> {
    let PartOutcome {
        unknowns,
        listed,
        fitting,
        best,
        inner,
        shows_nothing,
        stopped,
    } = outcome;
    let names: Vec<U> = unknowns
        .iter()
        .map(|(unknown, _)| unknown.clone())
        .collect();
    let named = |point: Point<TrialVerdict>| U::best_point(&names, point.values, point.verdicts);
    if let Some(kept) = shows_nothing {
        return before_the_ranks(&fitting, kept.answer(&names));
    }
    if let Some(stopped_by) = stopped {
        let reason = Reason::NoneFound {
            stopped_by,
            tie: Vec::new(),
            best: best.best().map(|point| Box::new(named(point))),
        };
        return before_the_ranks(&fitting, every(&unknowns, &reason));
    }
    let Some(FirstTwo {
        closest,
        best,
        ranked,
    }) = first_two(&fitting)
    else {
        let reason = Reason::NoValueFits {
            turned_down: best.named(),
            inner,
        };
        return before_the_ranks(&fitting, every(&unknowns, &reason));
    };
    let left: Vec<&Candidate<U>> = ranked.left.iter().map(|&at| &best[at]).collect();
    let answer = compared(&unknowns, &listed, &fitting, closest, &left, &ranked);
    Answered {
        answer,
        ranks: ranked.ranks,
    }
}

/// What the first two comparisons of 2.2 make of fitting candidates.
struct FirstTwo<'f, U> {
    /// The closest closeness among them.
    closest: &'f Closeness,
    /// The candidates no fitting one is closer than (the `==` comparison),
    /// in their order.
    best: Vec<Candidate<U>>,
    /// What the written objectives, rank by rank, make of `best`.
    ranked: Ranked,
}

/// The first two comparisons of 2.2 over `fitting`: the `==` comparison,
/// then the ranks; none where nothing fits. The one home of both, for a
/// part's candidates ([`answer`]) and for the values the default checked
/// beside the candidates left ([`DefaultAsk::keeps`]).
fn first_two<U: Clone>(fitting: &[Fitting<U>]) -> Option<FirstTwo<'_, U>> {
    let closest = fitting.iter().map(|fit| &fit.closeness).min()?;
    let best: Vec<Candidate<U>> = fitting
        .iter()
        .filter(|fit| fit.closeness == *closest)
        .map(Fitting::candidate)
        .collect();
    let ranked = ranks::rank(&best);
    Some(FirstTwo {
        closest,
        best,
        ranked,
    })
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
    if let ([], [at]) = (&open[..], &bracketed_alone(unknowns, listed, fitting, closest, left, ranked)[..]) {
        let decisions = unknowns
            .iter()
            .enumerate()
            .map(|(place, (unknown, _))| {
                (unknown.clone(), (place != *at).then(|| settled_at(place)).flatten())
            })
            .collect();
        return Compared::Default(default_ask(decisions, &listed[*at], fitting, left, *at));
    }
    let never_the_defaults = open.iter().any(|&at| {
        let (unknown, sort) = &unknowns[at];
        *sort != UnknownSort::Real
            || read_directly(left, unknown)
            || equality_separates(fitting, closest, left, at)
    });
    match open[..] {
        [_, _, ..] if never_the_defaults => {
            let shown: Vec<usize> = open
                .iter()
                .copied()
                .filter(|&at| {
                    let (unknown, sort) = &unknowns[at];
                    *sort == UnknownSort::Real
                        && !read_directly(left, unknown)
                        && !equality_separates(fitting, closest, left, at)
                })
                .collect();
            let Compared::Answer(PartAnswer::Decisions(decisions)) =
                each(&|at| not_unique(left, at))
            else {
                unreachable!("each open unknown is given a decision")
            };
            if shown.is_empty() {
                return Compared::Answer(PartAnswer::Decisions(decisions));
            }
            let asks = shown
                .into_iter()
                .map(|at| (at, held_asks(&decisions, &listed[at], fitting, left, at)))
                .collect();
            Compared::Shown(ShownAsk { decisions, asks })
        }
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
/// holding the others fits there (one of `fitting`), the unknown's values
/// among `left`, each once, and each of `left` as acceptance judged it.
fn default_ask<U: Clone>(
    decisions: Vec<(U, Option<Decision>)>,
    listed: &[Value],
    fitting: &[Fitting<U>],
    left: &[&Candidate<U>],
    at: usize,
) -> DefaultAsk<U> {
    let held = left[0].values.clone();
    let mut fitting_trials = Vec::new();
    let listed = listed
        .iter()
        .map(|value| {
            let mut candidate = held.clone();
            candidate[at] = value.clone();
            let fit = fitting.iter().find(|fit| same(&fit.values, &candidate));
            if let Some(fit) = fit {
                fitting_trials.push((value.clone(), fit.verdicts.clone()));
            }
            (value.clone(), fit.is_some())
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
    let beside = left
        .iter()
        .map(|candidate| {
            fitting
                .iter()
                .find(|fit| same(&fit.values, &candidate.values))
                .cloned()
                .expect("a candidate left fits")
        })
        .collect();
    DefaultAsk {
        decisions,
        at,
        held,
        listed,
        fitting_trials,
        left: values,
        beside,
    }
}

/// The default's ask for the unknown at `at`, listed `listed`, under each
/// distinct holding of the other unknowns among the candidates `left`, in
/// the order first held: each ask's candidates left those of `left` that
/// hold the others so.
fn held_asks<U: Clone>(
    decisions: &[(U, Decision)],
    listed: &[Value],
    fitting: &[Fitting<U>],
    left: &[&Candidate<U>],
    at: usize,
) -> Vec<DefaultAsk<U>> {
    let holds_as = |a: &Candidate<U>, b: &Candidate<U>| {
        a.values
            .iter()
            .zip(&b.values)
            .enumerate()
            .all(|(place, (a, b))| place == at || a.content_hash() == b.content_hash())
    };
    let mut holdings: Vec<Vec<&Candidate<U>>> = Vec::new();
    for &candidate in left {
        match holdings
            .iter_mut()
            .find(|holding| holds_as(holding[0], candidate))
        {
            Some(holding) => holding.push(candidate),
            None => holdings.push(vec![candidate]),
        }
    }
    holdings
        .into_iter()
        .map(|holding| {
            let held = decisions
                .iter()
                .enumerate()
                .map(|(place, (unknown, _))| {
                    let decided = (place != at).then(|| {
                        Decision::decided(holding[0].values[place].clone(), SettledBy::Pinned)
                    });
                    (unknown.clone(), decided)
                })
                .collect();
            default_ask(held, listed, fitting, &holding, at)
        })
        .collect()
}

/// The real unknowns of `unknowns`, listed `listed`, that the candidates
/// `left` leave at one value only because one listed value fits, between
/// listed values that do not: the ranks settled each as pinned, yet the
/// closest candidates read no `==` comparison (`closest` misses nothing)
/// and none separated it (none of `fitting` less close than `closest`
/// agrees with a candidate left on every other unknown), no term the part
/// uses reads it directly, and, every other unknown held, its
/// lowest and highest listed values do not fit. Such a value is not
/// pinned: only an `==` pins a value (the default's smaller points of
/// 2026-12-14, point 1), and the default finds the stretch the listed
/// values bracket around it (specification 2.2, "Third"; a list "by
/// halving" brackets each stretch, PRD 12.5). A lone fitting value at an
/// end of its list brackets no stretch, and stays decided as listed.
fn bracketed_alone<U: PartialEq>(
    unknowns: &[(U, UnknownSort)],
    listed: &[Vec<Value>],
    fitting: &[Fitting<U>],
    closest: &Closeness,
    left: &[&Candidate<U>],
    ranked: &Ranked,
) -> Vec<usize> {
    let held = &left[0].values;
    let fits_at = |at: usize, value: &Value| {
        let mut candidate = held.clone();
        candidate[at] = value.clone();
        fitting.iter().any(|fit| same(&fit.values, &candidate))
    };
    let bracketed = |at: usize| {
        let mut numbered: Vec<(f64, &Value)> = listed[at]
            .iter()
            .filter_map(|value| real(value).map(|(number, _)| (number, value)))
            .collect();
        numbered.sort_by(|a, b| a.0.total_cmp(&b.0));
        match (numbered.first(), numbered.last()) {
            (Some((_, lowest)), Some((_, highest))) => {
                !fits_at(at, lowest) && !fits_at(at, highest)
            }
            _ => false,
        }
    };
    (0..unknowns.len())
        .filter(|&at| {
            let (unknown, sort) = &unknowns[at];
            ranked.settled[at] == Some(SettledBy::Pinned)
                && *sort == UnknownSort::Real
                && closest.misses().is_empty()
                && !read_directly(left, unknown)
                && !equality_separates(fitting, closest, left, at)
                && bracketed(at)
        })
        .collect()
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
mod tests;
