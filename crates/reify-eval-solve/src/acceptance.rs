//! Acceptance (docs/prds/solve-on-the-core.md section 5.5 step 5;
//! specification 2.1): the one module that judges a trial. Every search's
//! proposal and the last trial are judged here and nowhere else.
//!
//! One walk of the part through the trial reads every constraint that
//! counts, with its measure, never stopping early: a blocking failure or a
//! cycle outranks a violation and may be read after one, and the order the
//! constraints are written in never enters specification 2.1. Each is one
//! of five things:
//! - absent or satisfied: no objection (a satisfied one's measure gives the
//!   candidate's closeness);
//! - left out: undetermined, or of undetermined presence, where the part
//!   can affect no place its gap starts at;
//! - turning the candidate down: violated; undetermined where the part can
//!   affect a place its gap starts at, an inner unknown whose solve decided
//!   nothing included (2.1); failed where the part can affect where the
//!   failure starts, a fault the candidate causes; a structure read the
//!   part depends on that failed, a level too deep for the depth limit
//!   included (2.1's ruled limit rule);
//! - showing nothing (C4): its gap starts at an inner unknown whose solve
//!   found none, or it failed for a solve's own failure inside;
//! - blocking the solve: it failed for a cause no unknown of the part can
//!   affect, named by where the failure starts (decision D10).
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

use reify_core::PathStep;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::trial_walk::{
    self, Asks, DecisionSeen, FailedSeen, Fate, InnerDecision, Measure, Reading, Seen, TermSeen,
    Walked,
};
use reify_eval_instances::{
    ConstraintName, Decision, InnerReason, MeasureTree, PlaceName, Reason, TermValue, Trial,
    UnknownName,
};

use crate::answers::ShowsNothing;
use crate::closeness::Closeness;
use crate::ranks::{TermRead, TermReading, UsedTerm};

/// Whether a judgement reads the terms the part uses. A search's proposal
/// needs them, for the ranks; the stretch finder's trials and the last
/// trial need only whether the candidate fits, so the walk reads no term
/// cell and follows no term's gap for them.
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
        /// The constraints that turned it down, in the order read.
        by: Vec<ConstraintName>,
        /// The inner solve that decided nothing, where it was a cause.
        inner: Option<InnerReason>,
    },
    ShowsNothing(ShowsNothing),
    /// The solve is blocked by what failed, by typed steps below its
    /// instance.
    Blocked(Vec<PathStep>),
    /// A read is on a ring of waits.
    Cycle,
}

/// The judgement of `trial` for `part`, of `problem`'s own unknowns, its
/// used terms read where `terms` says so.
pub(crate) async fn judge(
    trial: &Trial<'_>,
    problem: &OwnProblem,
    part: &[OwnUnknown<'_>],
    terms: Terms,
) -> Judgement {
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
    for reading in walked.readings() {
        match reading {
            Reading::Verdict(verdict) => match &verdict.seen {
                Seen::Satisfied => {
                    if let Some(Measure::Of(tree)) = &verdict.measure {
                        judged.satisfied.push(tree.clone());
                    }
                }
                Seen::Absent => {}
                Seen::Violated => judged.turn_down(&verdict.constraint),
                Seen::Undetermined { .. } | Seen::PresenceUndetermined(_) => {
                    let Some(gap) = &verdict.gap else {
                        judged.turn_down(&verdict.constraint);
                        continue;
                    };
                    for start in gap.starts() {
                        let decision = inner_decision(trial, &walked, &mut inner, start).await;
                        judged.undetermined_at(&walked, &verdict.constraint, start, decision);
                    }
                }
                Seen::Failed(failed) => judged.failed(&walked, &verdict.constraint, failed),
            },
            Reading::Structure(read) => {
                if read.depended
                    && matches!(read.fate, Fate::Failed(_) | Fate::PresenceUndetermined(_))
                {
                    judged.turned_down_unnamed = true;
                }
            }
        }
    }
    let terms = walked
        .terms()
        .iter()
        .map(|term| digested(&walked, term))
        .collect();
    judged.judgement(terms)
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
    turned_down: Vec<ConstraintName>,
    turned_down_unnamed: bool,
    inner: Option<InnerReason>,
    nothing: Option<ShowsNothing>,
    blocked: Option<Vec<PathStep>>,
    cycle: bool,
}

impl Judged {
    fn turn_down(&mut self, constraint: &ConstraintName) {
        if !self.turned_down.contains(constraint) {
            self.turned_down.push(constraint.clone());
        }
    }

    fn shows(&mut self, nothing: ShowsNothing) {
        self.nothing.get_or_insert(nothing);
    }

    /// A failed verdict of `constraint`, `failed`: showing nothing where it
    /// failed for a solve's own failure inside (C4); a cycle; turning the
    /// candidate down where the part can affect where the failure starts,
    /// a fault the candidate causes (2.1); otherwise blocking the solve,
    /// named by where the failure starts (D10), the first such verdict
    /// read naming it.
    fn failed(&mut self, walked: &Walked, constraint: &ConstraintName, failed: &FailedSeen) {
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
        } else if self.blocked.is_none() {
            self.blocked = Some(
                failed
                    .starts()
                    .first()
                    .map_or_else(Vec::new, PlaceName::typed),
            );
        }
    }

    /// An undetermined verdict of `constraint` whose gap starts at `start`,
    /// where `decision` is the inner unknown there, if it is one.
    fn undetermined_at(
        &mut self,
        walked: &Walked,
        constraint: &ConstraintName,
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
                tie: vec![constraint.clone()],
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
            Judgement::Blocked(by)
        } else if self.cycle {
            Judgement::Cycle
        } else if !self.turned_down.is_empty() || self.turned_down_unnamed {
            Judgement::TurnedDown {
                by: self.turned_down,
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
