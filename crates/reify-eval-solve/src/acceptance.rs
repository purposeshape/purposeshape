//! Acceptance (docs/prds/solve-on-the-core.md section 5.5 step 5;
//! specification 2.1): the one module that judges a trial. Every search's
//! proposal and the last trial are judged here and nowhere else.
//!
//! One walk of the part through the trial reads every constraint that
//! counts, with its measure, never stopping early: a blocking failure or a
//! cycle outranks a violation and may be read after one, and the order the
//! constraints are written in never enters specification 2.1. Each
//! verdict, and each structure read the walk made to find what to read, is
//! one of five things. A structure read that gave no value is followed to
//! where it starts, as a verdict is, and judged as a verdict is, naming no
//! constraint:
//! - absent, satisfied or read: no objection (a satisfied verdict's
//!   measure gives the candidate's closeness);
//! - left out: undetermined, or of undetermined presence, where the part
//!   can affect no place its gap starts at;
//! - turning the candidate down: a violated verdict; undetermined where
//!   the part can affect a place its gap starts at, an inner unknown whose
//!   solve decided nothing included (2.1); failed where the part can affect
//!   where the failure starts, a fault the candidate causes. A level too
//!   deep for the depth limit fails a structure read whose failure starts
//!   at a node the part reaches, so it turns the candidate down (2.1's
//!   ruled limit rule);
//! - showing nothing (C4): its gap starts at an inner unknown whose solve
//!   found none, or it failed for a solve's own failure inside. Where a
//!   trial reads both, a failure inside outranks a "none found" inside,
//!   whichever the walk read first, as across a part's trials
//!   ([`ShowsNothing::outranks`], since #13046); of two of one kind the
//!   first read is kept, the candidate being the same;
//! - blocking the solve: it failed for a cause no unknown of the part can
//!   affect, named by where the failure starts (decision D10), a depth
//!   limit whose start no unknown can affect included.
//!
//! A trial's judgement takes the first that applies, in this order: the
//! solve blocked (or on a cycle), the candidate turned down, the trial
//! showing nothing, the candidate fitting. Nothing here ranks candidates:
//! a fitting candidate carries each term the part uses as the walk read
//! it, digested for the ranks (leaf ζ #11842). A term undefined through
//! the trial has a cause the part can affect where it can affect a start
//! of its gap, as a verdict's is judged; one whose read failed or whose
//! presence is undetermined has no cause to follow, so whether its read
//! depended on the trial decides it.
//!
//! Beside its judgement, a trial gives every verdict it read, in the order
//! read, as a reason reports one ([`TrialVerdict`]); a structure read names
//! no constraint, so it gives none. A candidate turned down carries the
//! verdicts that turned it down, one per constraint, and whether a
//! structure read did too, for its part's best points (leaf η #11843).

use reify_core::PathStep;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::trial_walk::{
    self, Asks, DecisionSeen, FailedSeen, Fate, Gap, InnerDecision, Measure, Reading, Seen,
    TermSeen, VerdictSeen, Walked,
};
use reify_eval_instances::{
    Decision, InnerReason, MeasureTree, PlaceName, Reason, TermValue, Trial, TrialVerdict,
    UnknownName,
};

use crate::answers::ShowsNothing;
use crate::closeness::Closeness;
use crate::ranks::{TermRead, TermReading, UsedTerm};

/// Whether a judgement reads the terms the part uses. A search's proposal
/// needs them, for the ranks, and so does a value the stretch finder
/// checks, which is put beside the candidates left; the stretch finder's
/// halving trials and the last trial need only whether the candidate fits,
/// so the walk reads no term cell and follows no term's gap for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Terms {
    Read,
    Skipped,
}

/// What a trial shows of its candidate.
#[derive(Debug, Clone)]
pub(crate) enum Judgement {
    /// It fits: how close it meets its `==`s, and each term the part uses
    /// as the walk read it, in that order; none where the terms were
    /// [`Terms::Skipped`].
    Fits {
        closeness: Closeness,
        terms: Vec<TermReading<UnknownName>>,
    },
    TurnedDown {
        /// The verdicts that turned it down, one per constraint, in the
        /// order read.
        by: Vec<TrialVerdict>,
        /// Whether a structure read, which names no constraint, turned it
        /// down too.
        unnamed: bool,
        /// The inner solve that decided nothing, where it was a cause.
        inner: Option<InnerReason>,
    },
    ShowsNothing(ShowsNothing),
    /// The solve is blocked by what failed, `by`, by typed steps below its
    /// instance, and `constraints` names, by the same steps, the counting
    /// constraints whose failure started there, in the order first read.
    Blocked {
        by: Vec<PathStep>,
        constraints: Vec<Vec<PathStep>>,
    },
    /// A read is on a ring of waits.
    Cycle,
}

/// A trial's judgement, and every verdict it read, in the order read.
#[derive(Debug, Clone)]
pub(crate) struct JudgedTrial {
    pub(crate) judgement: Judgement,
    pub(crate) verdicts: Vec<TrialVerdict>,
}

/// The judgement of `trial` for `part`, of `problem`'s own unknowns, its
/// used terms read where `terms` says so, with the verdicts it read.
pub(crate) async fn judge(
    trial: &Trial<'_>,
    problem: &OwnProblem,
    part: &[OwnUnknown<'_>],
    terms: Terms,
) -> JudgedTrial {
    let asks = Asks {
        measures: true,
        terms: terms == Terms::Read,
    };
    let walked = trial_walk::walk_part(
        trial,
        problem,
        part,
        asks,
        // Every counting verdict is read: a failure that blocks the solve
        // (D10) or a cycle outranks a violation, and either may be read
        // after one, so stopping at a violation would make the answer
        // depend on the order the constraints are written in.
        |_| false,
    )
    .await;
    let mut judged = Judged::default();
    let mut inner: Option<Vec<InnerDecision>> = None;
    let mut verdicts = Vec::new();
    for reading in walked.readings() {
        match reading {
            Reading::Verdict(verdict) => {
                verdicts.push(TrialVerdict::of(verdict));
                let constraint = Some(verdict);
                match &verdict.seen {
                    Seen::Satisfied => {
                        if let Some(Measure::Of(tree)) = &verdict.measure {
                            judged.satisfied.push(tree.clone());
                        }
                    }
                    Seen::Absent => {}
                    Seen::Violated => judged.turn_down(constraint),
                    Seen::Undetermined { .. } | Seen::PresenceUndetermined(_) => {
                        let gap = verdict.gap.as_ref();
                        judged
                            .undetermined(trial, &walked, &mut inner, constraint, gap)
                            .await;
                    }
                    Seen::Failed(failed) => judged.failed_at(&walked, constraint, failed),
                }
            }
            // A structure read names no constraint: it is judged as a
            // verdict is, unnamed.
            Reading::Structure(read) => match &read.fate {
                Fate::Read | Fate::Absent => {}
                Fate::PresenceUndetermined(_) => {
                    let gap = read.gap.as_ref();
                    judged
                        .undetermined(trial, &walked, &mut inner, None, gap)
                        .await;
                }
                Fate::Failed(failed) => judged.failed_at(&walked, None, failed),
            },
        }
    }
    let terms = walked
        .terms()
        .iter()
        .map(|term| digested(&walked, term))
        .collect();
    JudgedTrial {
        judgement: judged.judgement(terms),
        verdicts,
    }
}

/// `term` as the ranks need it, of the part `walked` walked.
fn digested(walked: &Walked, term: &TermSeen) -> TermReading<UnknownName> {
    let lacking = |cause: Vec<PlaceName>| {
        if term.depended {
            TermRead::Affectable
        } else {
            TermRead::Undetermined { cause }
        }
    };
    let read = match &term.value {
        TermValue::Value(value) => TermRead::Value(value.clone()),
        TermValue::Absent => TermRead::Absent,
        TermValue::Undefined { .. } => match &term.gap {
            Some(gap)
                if gap
                    .starts()
                    .iter()
                    .any(|start| walked.part_can_affect(start)) =>
            {
                TermRead::Affectable
            }
            Some(gap) => TermRead::Undetermined {
                cause: gap.starts().to_vec(),
            },
            None => lacking(Vec::new()),
        },
        TermValue::PresenceUndetermined(_) | TermValue::Failed => lacking(Vec::new()),
    };
    TermReading {
        used: UsedTerm {
            objective: term.objective.clone(),
            objective_at: term.term.objective(),
            term: term.term.term(),
            text: term.text.clone(),
        },
        read,
        read_directly_by: term.read_directly_by.clone(),
    }
}

/// The inner unknown a gap starts at, with its decision, where it starts
/// at one; the inner decisions are read once, and only when a gap needs
/// them.
async fn inner_decision(
    trial: &Trial<'_>,
    walked: &Walked,
    inner: &mut Option<Vec<InnerDecision>>,
    start: &PlaceName,
) -> Option<InnerDecision> {
    if inner.is_none() {
        *inner = Some(trial_walk::inner_decisions(trial, walked).await);
    }
    let typed = start.typed();
    inner
        .as_ref()
        .expect("read above")
        .iter()
        .find(|decision| decision.unknown.typed() == typed)
        .cloned()
}

/// What a trial's readings showed so far.
#[derive(Debug, Default)]
struct Judged {
    satisfied: Vec<MeasureTree>,
    turned_down: Vec<TrialVerdict>,
    turned_down_unnamed: bool,
    inner: Option<InnerReason>,
    nothing: Option<ShowsNothing>,
    blocked: Option<Vec<PathStep>>,
    /// The constraints whose failure started where `blocked` names, each
    /// once, in the order first read.
    blocking: Vec<Vec<PathStep>>,
    cycle: bool,
}

impl Judged {
    /// The candidate turned down by `verdict`, the first of its constraint
    /// kept; unnamed for a structure read (none), so "no value fits" names
    /// no constraint for it.
    fn turn_down(&mut self, verdict: Option<&VerdictSeen>) {
        match verdict {
            Some(verdict)
                if !self
                    .turned_down
                    .iter()
                    .any(|seen| seen.constraint == verdict.constraint) =>
            {
                self.turned_down.push(TrialVerdict::of(verdict));
            }
            Some(_) => {}
            None => self.turned_down_unnamed = true,
        }
    }

    /// The trial showing `nothing`: kept where nothing was kept yet or it
    /// outranks the one kept ([`ShowsNothing::outranks`]), so the walk's
    /// read order never decides the kind; within one kind the first read,
    /// its tie included, stays.
    fn shows(&mut self, nothing: ShowsNothing) {
        match &self.nothing {
            Some(kept) if !nothing.outranks(kept) => {}
            _ => self.nothing = Some(nothing),
        }
    }

    /// A failed reading, `failed`, a verdict of `constraint` or a structure
    /// read (none): showing nothing where it failed for a solve's own
    /// failure inside (C4); a cycle; turning the candidate down where the
    /// part can affect where the failure starts, a fault the candidate
    /// causes (2.1); otherwise blocking the solve, named by where the
    /// failure starts (D10), the first such reading naming it, and each
    /// verdict whose failure starts there naming its constraint, so a
    /// reader of a blocked unknown tells the constraints that blocked its
    /// solve from those that only read it (esc-11843-1).
    fn failed_at(
        &mut self,
        walked: &Walked,
        constraint: Option<&VerdictSeen>,
        failed: &FailedSeen,
    ) {
        if let Some(own) = failed.solves_own() {
            self.shows(ShowsNothing::Failure(own));
        } else if failed.is_cycle() {
            self.cycle = true;
        } else if failed
            .starts()
            .iter()
            .any(|start| walked.part_can_affect(start))
        {
            self.turn_down(constraint);
        } else {
            let start = failed
                .starts()
                .first()
                .map_or_else(Vec::new, PlaceName::typed);
            let by = self.blocked.get_or_insert_with(|| start.clone());
            if *by == start
                && let Some(verdict) = constraint
            {
                let constraint = verdict.constraint.typed();
                if !self.blocking.contains(&constraint) {
                    self.blocking.push(constraint);
                }
            }
        }
    }

    /// A reading of undetermined state or presence, a verdict of
    /// `constraint` or a structure read (none), whose gap is `gap`:
    /// turning the candidate down where it has none; otherwise judged at
    /// each place its gap starts at, with the inner unknown there, read
    /// from `inner` when first needed.
    async fn undetermined(
        &mut self,
        trial: &Trial<'_>,
        walked: &Walked,
        inner: &mut Option<Vec<InnerDecision>>,
        constraint: Option<&VerdictSeen>,
        gap: Option<&Gap>,
    ) {
        let Some(gap) = gap else {
            self.turn_down(constraint);
            return;
        };
        for start in gap.starts() {
            let decision = inner_decision(trial, walked, inner, start).await;
            self.undetermined_at(walked, constraint, start, decision);
        }
    }

    /// An undetermined reading, a verdict of `constraint` or a structure
    /// read (none), whose gap starts at `start`, where `decision` is the
    /// inner unknown there, if it is one. An inner "none found" ties the
    /// constraint, where there is one.
    fn undetermined_at(
        &mut self,
        walked: &Walked,
        constraint: Option<&VerdictSeen>,
        start: &PlaceName,
        decision: Option<InnerDecision>,
    ) {
        let (unknown, read) = match decision {
            Some(InnerDecision { unknown, read }) => (Some(unknown), Some(read)),
            None => (None, None),
        };
        match read {
            Some(DecisionSeen::Decision(Decision::NotDecided(Reason::NoneFound {
                stopped_by,
                ..
            }))) => self.shows(ShowsNothing::NoneFound {
                stopped_by,
                tie: constraint
                    .map(|verdict| verdict.constraint.clone())
                    .into_iter()
                    .collect(),
            }),
            Some(DecisionSeen::SolvesOwn(failure)) => self.shows(ShowsNothing::Failure(failure)),
            Some(DecisionSeen::Cycle) => self.cycle = true,
            Some(DecisionSeen::Decision(Decision::NotDecided(reason)))
                if walked.part_can_affect(start) =>
            {
                self.turn_down(constraint);
                if let Some(unknown) = unknown {
                    self.inner.get_or_insert_with(|| InnerReason {
                        unknown,
                        reason: Box::new(reason),
                    });
                }
            }
            _ if walked.part_can_affect(start) => self.turn_down(constraint),
            _ => {}
        }
    }

    fn judgement(self, terms: Vec<TermReading<UnknownName>>) -> Judgement {
        if let Some(by) = self.blocked {
            Judgement::Blocked {
                by,
                constraints: self.blocking,
            }
        } else if self.cycle {
            Judgement::Cycle
        } else if !self.turned_down.is_empty() || self.turned_down_unnamed {
            Judgement::TurnedDown {
                by: self.turned_down,
                unnamed: self.turned_down_unnamed,
                inner: self.inner,
            }
        } else if let Some(nothing) = self.nothing {
            Judgement::ShowsNothing(nothing)
        } else {
            Judgement::Fits {
                closeness: Closeness::of(self.satisfied.iter()),
                terms,
            }
        }
    }
}
