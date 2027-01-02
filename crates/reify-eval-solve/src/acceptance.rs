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
//! constraint, but for one: it stands for the constraints inside what it did
//! not find, so where it found the presence of an instance undetermined that
//! the source says can hold none, at any depth, it turns no candidate down
//! (introduced by #13325). Any constraint is asked for, not one the part's
//! unknowns are read by: a candidate is turned down only where the part can
//! affect where the gap starts, and so whether the instance is there, and then
//! every constraint inside counts (specification 1, "Counts"):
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
//!   ruled limit rule), whatever the source says is inside;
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
//! depended on the trial decides it. The terms inside an instance a structure
//! read did not find, which turned the candidate down for none, were not read
//! at all: the candidate carries where they are, and the ranks take each as
//! one with no value for a cause the part can affect.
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
use reify_eval_instances::unread::{Unread, UnreadTerms as TermsInside};
use reify_eval_instances::{
    BlockedAt, Decision, InnerReason, MeasureTree, PlaceName, Reason, TermValue, Trial,
    TrialVerdict, UnknownName,
};

use crate::answers::ShowsNothing;
use crate::closeness::Closeness;
use crate::ranks::{TermRead, TermReading, UnreadTerms, UsedTerm, UsedTerms};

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
    /// It fits: how close it meets its `==`s, and what the walk gave of the
    /// terms the part uses; nothing where the terms were [`Terms::Skipped`].
    Fits {
        closeness: Closeness,
        terms: UsedTerms<UnknownName>,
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
    /// The solve is blocked by what failed, `by`, which says whether its
    /// typed steps are below the solve's instance or below the instance
    /// that wrote it; and `constraints` names, by typed steps below the
    /// solve's instance, the counting constraints whose failure started
    /// there, in the order first read.
    Blocked {
        by: BlockedAt,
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
    let mut verdicts = Vec::new();
    for reading in walked.readings() {
        match reading {
            Reading::Verdict(verdict) => {
                verdicts.push(TrialVerdict::of(verdict));
                let about = About::Constraint(verdict);
                match &verdict.seen {
                    Seen::Satisfied => {
                        if let Some(Measure::Of(tree)) = &verdict.measure {
                            judged.satisfied.push(tree.clone());
                        }
                    }
                    Seen::Absent => {}
                    Seen::Violated => judged.turn_down(about),
                    Seen::Undetermined { .. } | Seen::PresenceUndetermined(_) => {
                        let gap = verdict.gap.as_ref();
                        judged.undetermined(trial, &walked, about, gap).await;
                    }
                    Seen::Failed(failed) => judged.failed_at(&walked, about, failed),
                }
            }
            Reading::Structure(read) => match &read.fate {
                Fate::Read | Fate::Absent => {}
                Fate::PresenceUndetermined(_) => {
                    let about = About::not_found(read.unread.as_ref());
                    let gap = read.gap.as_ref();
                    judged.undetermined(trial, &walked, about, gap).await;
                }
                Fate::Failed(failed) => judged.failed_at(&walked, About::Hidden, failed),
            },
        }
    }
    let read = walked
        .terms()
        .iter()
        .map(|term| digested(&walked, term))
        .collect();
    let unread = match terms {
        Terms::Read => std::mem::take(&mut judged.unread),
        Terms::Skipped => Vec::new(),
    };
    let terms = UsedTerms { read, unread };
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

/// What a reading that may turn the candidate down is about.
#[derive(Debug, Clone, Copy)]
enum About<'r> {
    /// A constraint, by its verdict.
    Constraint(&'r VerdictSeen),
    /// What a structure read did not find, where a constraint may be: it
    /// names none.
    Hidden,
    /// What a structure read did not find, where the source says no constraint
    /// can be: what it tells of the terms there.
    TermsAlone(&'r TermsInside),
}

impl<'r> About<'r> {
    /// A structure read of undetermined presence, of whose inside the source
    /// says `unread`; a constraint may be there where the read carries nothing
    /// of it.
    fn not_found(unread: Option<&'r Unread>) -> Self {
        match unread {
            Some(unread) if !unread.may_hold_constraint => About::TermsAlone(&unread.terms),
            _ => About::Hidden,
        }
    }

    /// Whether it can turn a candidate down: a constraint does, or may be
    /// there.
    fn turns_down(self) -> bool {
        !matches!(self, About::TermsAlone(_))
    }

    /// The constraint it is about, where it names one.
    fn constraint(self) -> Option<&'r VerdictSeen> {
        match self {
            About::Constraint(verdict) => Some(verdict),
            About::Hidden | About::TermsAlone(_) => None,
        }
    }
}

/// What a trial's readings showed so far.
#[derive(Debug, Default)]
struct Judged {
    satisfied: Vec<MeasureTree>,
    turned_down: Vec<TrialVerdict>,
    turned_down_unnamed: bool,
    /// Each place the walk could not enter that turned the candidate down for
    /// no constraint, once, in the order read.
    unread: Vec<UnreadTerms<UnknownName>>,
    inner: Option<InnerReason>,
    nothing: Option<ShowsNothing>,
    blocked: Option<BlockedAt>,
    /// The constraints whose failure started where `blocked` names, each
    /// once, in the order first read.
    blocking: Vec<Vec<PathStep>>,
    cycle: bool,
}

impl Judged {
    /// The candidate turned down for what a reading is `about`, the first
    /// verdict of its constraint kept; unnamed where a constraint may be
    /// hidden, so "no value fits" names none for it. Where there can be none
    /// ([`About::turns_down`]), nothing is turned down: the terms there are
    /// left unread, each place once.
    fn turn_down(&mut self, about: About<'_>) {
        match about {
            About::Constraint(verdict)
                if !self
                    .turned_down
                    .iter()
                    .any(|seen| seen.constraint == verdict.constraint) =>
            {
                self.turned_down.push(TrialVerdict::of(verdict));
            }
            About::Constraint(_) => {}
            About::Hidden => self.turned_down_unnamed = true,
            About::TermsAlone(terms) => {
                if !self.unread.iter().any(|unread| unread.at == terms.at) {
                    self.unread.push(UnreadTerms {
                        at: terms.at.clone(),
                        writer: terms.writer.clone(),
                        read_directly_by: terms.read_directly_by.clone(),
                    });
                }
            }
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

    /// A failed reading, `failed`, of what it is `about`: showing nothing
    /// where it failed for a solve's own failure inside (C4); a cycle; turning
    /// the candidate down where the part can affect where the failure starts,
    /// a fault the candidate causes (2.1); otherwise blocking the solve, named
    /// by where the failure starts (D10), the first such reading naming it, and
    /// each verdict whose failure starts there naming its constraint, so a
    /// reader of a blocked unknown tells the constraints that blocked its
    /// solve from those that only read it (esc-11843-1).
    fn failed_at(&mut self, walked: &Walked, about: About<'_>, failed: &FailedSeen) {
        if let Some(own) = failed.solves_own() {
            self.shows(ShowsNothing::Failure(own));
        } else if failed.is_cycle() {
            self.cycle = true;
        } else if failed
            .starts()
            .iter()
            .any(|start| walked.part_can_affect(start))
        {
            self.turn_down(about);
        } else {
            let start = failed
                .starts()
                .first()
                .map_or_else(|| BlockedAt::Below(Vec::new()), BlockedAt::of);
            let by = self.blocked.get_or_insert_with(|| start.clone());
            if *by == start
                && let Some(verdict) = about.constraint()
            {
                let constraint = verdict.constraint.typed();
                if !self.blocking.contains(&constraint) {
                    self.blocking.push(constraint);
                }
            }
        }
    }

    /// A reading of undetermined state or presence, of what it is `about`,
    /// whose gap is `gap`: turning the candidate down where it has none;
    /// otherwise judged at each place its gap starts at, with the inner
    /// unknown there, the one inner decision read for it.
    async fn undetermined(
        &mut self,
        trial: &Trial<'_>,
        walked: &Walked,
        about: About<'_>,
        gap: Option<&Gap>,
    ) {
        let Some(gap) = gap else {
            self.turn_down(about);
            return;
        };
        for start in gap.starts() {
            let decision = trial_walk::inner_decision(trial, walked, start).await;
            self.undetermined_at(walked, about, start, decision);
        }
    }

    /// An undetermined reading, of what it is `about`, whose gap starts at
    /// `start`, where `decision` is the inner unknown there, if it is one. An
    /// inner "none found" ties the constraint, where it names one. An inner
    /// unknown with no answer is a cause of "no value fits" only where the
    /// reading turns the candidate down.
    fn undetermined_at(
        &mut self,
        walked: &Walked,
        about: About<'_>,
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
                tie: about
                    .constraint()
                    .map(|verdict| verdict.constraint.clone())
                    .into_iter()
                    .collect(),
            }),
            Some(DecisionSeen::SolvesOwn(failure)) => self.shows(ShowsNothing::Failure(failure)),
            Some(DecisionSeen::Cycle) => self.cycle = true,
            Some(DecisionSeen::Decision(Decision::NotDecided(reason)))
                if walked.part_can_affect(start) =>
            {
                self.turn_down(about);
                if about.turns_down()
                    && let Some(unknown) = unknown
                {
                    self.inner.get_or_insert_with(|| InnerReason {
                        unknown,
                        reason: Box::new(reason),
                    });
                }
            }
            _ if walked.part_can_affect(start) => self.turn_down(about),
            _ => {}
        }
    }

    fn judgement(self, terms: UsedTerms<UnknownName>) -> Judgement {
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
