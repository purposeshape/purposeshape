//! What a walk reached, counted, so that a walk that passed because
//! nothing it names was ever met shows. These are the counts the shape of
//! the reference's trials shows for any family, those of what the core
//! held when the opener was asked, and those of a solve; the counts of the
//! shapes particular to other templates (a count or a guard the trial
//! changes, a child declared under the trial, a section under the view)
//! are not here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::Failure;

use crate::probe::{Log, Saw, Sight};
use crate::sequences::dependence::Trace;
use crate::sequences::design::{ModelPath, Part};
use crate::sequences::expected::Expect;
use crate::sequences::reference::Trial;

use super::openers::Decision;
use super::oracle::Truth;
use super::route::AskTold;
use super::solve_judge::Judged;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Count {
    Cases,
    Trials,
    ReadsJudged,
    ComparedByK1,
    LeftOutByK1,
    TrialsWithNoEdit,
    Depended,
    NotDepended,
    /// A read that did not depend, in a trial where another read differs
    /// from the surrounding state.
    NotDependedBesideAReadThatDiffers,
    /// A read that depended and gave the surrounding state's answer.
    DependedAsTheSurroundingState,
    /// A trial supposing a flag: every slot of a probe family holds an
    /// int.
    SupposedValueOfAnotherType,
    PlaceWhereNothingIsDeclared,
    RingUnderTheView,
    SupposedBelowAnAbsentParent,
    FailureByValueUnderTheTrial,
    /// A read that depended, of a place the work of an earlier read of its
    /// trial had answered.
    DependedOfAPlaceAnsweredEarlier,
    /// A read that depended, of a node declared like another an earlier
    /// read of its trial had worked out.
    DependedOfANodeDeclaredAlike,
    /// A run with each candidate twice that ran no more bodies than the
    /// run with each once.
    TwiceRanNoMoreBodiesThanOnce,
    /// A log told by an ask made while an earlier ask on its snapshot was
    /// live, so that the snapshot's answers were already there.
    LogToldWithTheSnapshotsAnswersThere,
    /// A log told on a snapshot an edit changed, with no body of the
    /// opener run: found in the store, or inherited and confirmed.
    LogToldOnAnEditWithNoRunOfTheOpener,
    /// A log told on a snapshot an edit changed, by a run of the opener.
    LogToldOnAnEditByARunOfTheOpener,
    /// A path of the real design compared, in a probe family, with what a
    /// fresh core answers on the same snapshot.
    ComparedForNoTrace,
    Decided,
    DecidedNotAtTheFirst,
    DecidedNotAtTheLast,
    NoCandidateHolds,
    /// A candidate up to the decision rejected, on its edited snapshot,
    /// by a deciding constraint that is not the first of its list.
    RejectedNotByTheFirstDeciding,
    K6NotJudged,
    ComparedByK8,
    ComparedByK9,
    RunsOfTheCoreUnderTest,
    RunsOfAnOracleCore,
}

impl Count {
    pub const EVERY: [Count; 32] = [
        Count::Cases,
        Count::Trials,
        Count::ReadsJudged,
        Count::ComparedByK1,
        Count::LeftOutByK1,
        Count::TrialsWithNoEdit,
        Count::Depended,
        Count::NotDepended,
        Count::NotDependedBesideAReadThatDiffers,
        Count::DependedAsTheSurroundingState,
        Count::SupposedValueOfAnotherType,
        Count::PlaceWhereNothingIsDeclared,
        Count::RingUnderTheView,
        Count::SupposedBelowAnAbsentParent,
        Count::FailureByValueUnderTheTrial,
        Count::DependedOfAPlaceAnsweredEarlier,
        Count::DependedOfANodeDeclaredAlike,
        Count::TwiceRanNoMoreBodiesThanOnce,
        Count::LogToldWithTheSnapshotsAnswersThere,
        Count::LogToldOnAnEditWithNoRunOfTheOpener,
        Count::LogToldOnAnEditByARunOfTheOpener,
        Count::ComparedForNoTrace,
        Count::Decided,
        Count::DecidedNotAtTheFirst,
        Count::DecidedNotAtTheLast,
        Count::NoCandidateHolds,
        Count::RejectedNotByTheFirstDeciding,
        Count::K6NotJudged,
        Count::ComparedByK8,
        Count::ComparedByK9,
        Count::RunsOfTheCoreUnderTest,
        Count::RunsOfAnOracleCore,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Count::Cases => "cases",
            Count::Trials => "trials",
            Count::ReadsJudged => "reads judged",
            Count::ComparedByK1 => "reads K1 compared",
            Count::LeftOutByK1 => "reads K1 left out",
            Count::TrialsWithNoEdit => "trials with no edit",
            Count::Depended => "reads flagged depended",
            Count::NotDepended => "reads flagged not depended",
            Count::NotDependedBesideAReadThatDiffers => {
                "not depended, beside a read that differs from the surrounding state"
            }
            Count::DependedAsTheSurroundingState => "depended, as the surrounding state",
            Count::SupposedValueOfAnotherType => "trials supposing a value of another type",
            Count::PlaceWhereNothingIsDeclared => "reads where nothing is declared",
            Count::RingUnderTheView => "reads of a ring under the view",
            Count::SupposedBelowAnAbsentParent => "trials supposing below an absent parent",
            Count::FailureByValueUnderTheTrial => "reads failing by value under the trial",
            Count::DependedOfAPlaceAnsweredEarlier => {
                "depended, of a place an earlier read answered"
            }
            Count::DependedOfANodeDeclaredAlike => {
                "depended, of a node declared like one an earlier read worked out"
            }
            Count::TwiceRanNoMoreBodiesThanOnce => "candidates twice ran no more bodies",
            Count::LogToldWithTheSnapshotsAnswersThere => {
                "logs told with the snapshot's answers already there"
            }
            Count::LogToldOnAnEditWithNoRunOfTheOpener => {
                "logs told on an edited snapshot with no run of the opener"
            }
            Count::LogToldOnAnEditByARunOfTheOpener => {
                "logs told on an edited snapshot by a run of the opener"
            }
            Count::ComparedForNoTrace => "real-design paths compared for no trace",
            Count::Decided => "solves decided",
            Count::DecidedNotAtTheFirst => "decided at a candidate not the first",
            Count::DecidedNotAtTheLast => "decided at a candidate not the last",
            Count::NoCandidateHolds => "solves where no candidate holds",
            Count::RejectedNotByTheFirstDeciding => {
                "candidates rejected by a deciding constraint not the first"
            }
            Count::K6NotJudged => "solves K6 did not judge",
            Count::ComparedByK8 => "paths K8 compared",
            Count::ComparedByK9 => "reads K9 compared",
            Count::RunsOfTheCoreUnderTest => "runs of the core under test",
            Count::RunsOfAnOracleCore => "runs of an oracle core",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reached(BTreeMap<Count, u64>);

impl Reached {
    pub fn add(&mut self, count: Count, by: u64) {
        *self.0.entry(count).or_default() += by;
    }

    pub fn of(&self, count: Count) -> u64 {
        self.0.get(&count).copied().unwrap_or(0)
    }

    /// The counts among `required` that are zero.
    pub fn unreached(&self, required: &[Count]) -> Vec<Count> {
        let zero = required.iter().filter(|count| self.of(**count) == 0);
        zero.copied().collect()
    }

    /// Counts what the core held when `ask` told the opener's log.
    pub fn held(&mut self, ask: &AskTold) {
        self.add(
            Count::LogToldWithTheSnapshotsAnswersThere,
            u64::from(ask.after_a_live_ask_on_it),
        );
        if !ask.on.is_the_snapshot_itself() {
            let ran = ask.opener_runs > 0;
            self.add(Count::LogToldOnAnEditWithNoRunOfTheOpener, u64::from(!ran));
            self.add(Count::LogToldOnAnEditByARunOfTheOpener, u64::from(ran));
        }
    }

    /// Counts one solve of `candidates` candidates, as the solve judge
    /// `judged` it, which decided `decision`.
    pub fn solve(&mut self, decision: &Decision, candidates: usize, judged: &Judged) {
        let decided = decision.candidate();
        self.add(Count::Decided, u64::from(decided.is_some()));
        self.add(Count::NoCandidateHolds, u64::from(decided.is_none()));
        let not_first = decided.is_some_and(|at| at > 0);
        self.add(Count::DecidedNotAtTheFirst, u64::from(not_first));
        let not_last = decided.is_some_and(|at| at + 1 < candidates);
        self.add(Count::DecidedNotAtTheLast, u64::from(not_last));
        self.add(
            Count::RejectedNotByTheFirstDeciding,
            judged.rejected_not_by_the_first,
        );
        self.add(Count::K6NotJudged, u64::from(!judged.k6_judged));
        self.add(Count::ComparedByK8, judged.by_k8);
        self.add(Count::ComparedByK9, judged.by_k9);
    }

    /// Counts one log, judged against `truth`, whose trials supposed
    /// `candidates` in turn.
    pub fn log(&mut self, log: &Log, truth: &Truth, candidates: &[Vec<Part>]) {
        let trials = truth.trials().iter().zip(&log.0).zip(candidates);
        for (at, ((trial, row), candidate)) in trials.enumerate() {
            self.trial(truth, at, trial, row, candidate);
        }
    }

    fn trial(&mut self, truth: &Truth, at: usize, trial: &Trial, row: &[Saw], candidate: &[Part]) {
        self.add(Count::Trials, 1);
        self.add(Count::ReadsJudged, row.len() as u64);
        match &truth.edited[at] {
            Some(edited) => {
                let compared = edited.compared.len() as u64;
                self.add(Count::ComparedByK1, compared);
                self.add(Count::LeftOutByK1, row.len() as u64 - compared);
            }
            None => self.add(Count::TrialsWithNoEdit, 1),
        }
        let another_type = candidate.iter().any(|part| matches!(part, Part::Flag(_)));
        self.add(Count::SupposedValueOfAnotherType, u64::from(another_type));
        self.add(
            Count::SupposedBelowAnAbsentParent,
            u64::from(below_an_absent_parent(trial)),
        );
        let places = trial.read_places();
        let differs = |read: usize, saw: &Saw| {
            places[read]
                .as_ref()
                .is_some_and(|place| truth.surrounding[place] != saw.sight)
        };
        let any_differs = row.iter().enumerate().any(|(read, saw)| differs(read, saw));
        let mut answered = BTreeSet::new();
        for (read, saw) in row.iter().enumerate() {
            let place = places[read].as_ref();
            self.read(saw, differs(read, saw), any_differs);
            self.where_read(trial, place, saw);
            if let (true, Some(place)) = (saw.depended, place) {
                self.depended_after(trial, place, &answered);
            }
            if let Some(place) = place {
                answered.extend(worked_out_from(trial, place));
            }
        }
    }

    fn read(&mut self, saw: &Saw, differs: bool, any_differs: bool) {
        match saw.depended {
            true => {
                self.add(Count::Depended, 1);
                self.add(Count::DependedAsTheSurroundingState, u64::from(!differs));
            }
            false => {
                self.add(Count::NotDepended, 1);
                self.add(
                    Count::NotDependedBesideAReadThatDiffers,
                    u64::from(any_differs),
                );
            }
        }
    }

    fn where_read(&mut self, trial: &Trial, place: Option<&ModelPath>, saw: &Saw) {
        let nothing = place.is_some_and(|place| !trial.reference().declares_node(place));
        self.add(Count::PlaceWhereNothingIsDeclared, u64::from(nothing));
        let ring = saw.sight == Sight::Failed(Failure::Cycle);
        self.add(Count::RingUnderTheView, u64::from(ring));
        let by_value = matches!(saw.sight, Sight::Failed(Failure::OfKind { .. }));
        self.add(Count::FailureByValueUnderTheTrial, u64::from(by_value));
    }

    /// Counts a read of `place` that depended, after earlier reads of its
    /// trial had worked out `answered`.
    fn depended_after(&mut self, trial: &Trial, place: &ModelPath, answered: &BTreeSet<ModelPath>) {
        let reference = trial.reference();
        self.add(
            Count::DependedOfAPlaceAnsweredEarlier,
            u64::from(answered.contains(place)),
        );
        let declared = reference.declared(place);
        let alike = answered.iter().any(|other| {
            other != place && declared.is_some() && reference.declared(other) == declared
        });
        self.add(Count::DependedOfANodeDeclaredAlike, u64::from(alike));
    }
}

/// `place` and every place its working-out in `trial` reached, and theirs
/// in turn.
fn worked_out_from(trial: &Trial, place: &ModelPath) -> BTreeSet<ModelPath> {
    let reference = trial.reference();
    let mut reached = BTreeSet::from([place.clone()]);
    let mut next = vec![place.clone()];
    while let Some(path) = next.pop() {
        for further in reference.places_reached(&path) {
            if reached.insert(further.clone()) {
                next.push(further.clone());
            }
        }
    }
    reached
}

/// Whether `trial` supposes a place below a parent it answered absent.
fn below_an_absent_parent(trial: &Trial) -> bool {
    trial.supposed().any(|place| {
        place.parent().is_some_and(|(parent, _)| {
            trial
                .answer(&parent)
                .is_some_and(|expected| expected.outcome == Expect::Absent)
        })
    })
}

impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts: Vec<_> = Count::EVERY
            .iter()
            .map(|count| format!("{}: {}", count.name(), self.of(*count)))
            .collect();
        write!(f, "{}", counts.join(", "))
    }
}
