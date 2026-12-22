//! What a walk reached, counted, so that a walk that passed because
//! nothing it names was ever met shows: the counts the shape of the
//! reference's trials shows, those of what the core held when the opener
//! was asked, those of a solve, and those of the families of fixed
//! designs. A count is a number of cases, trials or
//! reads with a property; the property of a read's place is read from the
//! reference's trial, and where it compares the trial with the
//! surrounding state, from what a fresh core answers there.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::{Failure, StepKey};

use crate::probe::{Log, Saw, Sight};
use crate::sequences::dependence::{
    Trace, declaration_depended, declared_beside_a_read_that_depended,
};
use crate::sequences::design::{ModelPath, ToyKind};
use crate::sequences::expected::{Expect, Out};
use crate::sequences::reference::Trial;
use crate::toy;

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
    /// A read flagged "did not depend" in a trial with no edited snapshot,
    /// which K2 judges where K1 cannot.
    NotDependedInATrialWithNoEdit,
    Depended,
    NotDepended,
    /// A read that did not depend, in a trial where another read differs
    /// from the surrounding state.
    NotDependedBesideAReadThatDiffers,
    /// A read that depended and gave the surrounding state's answer.
    DependedAsTheSurroundingState,
    /// A trial supposing, at a place, a value of another type than the
    /// place answers.
    SupposedValueOfAnotherType,
    PlaceWhereNothingIsDeclared,
    RingUnderTheView,
    SupposedBelowAnAbsentParent,
    FailureByValueUnderTheTrial,
    /// A read of an element the trial's count declares and the surrounding
    /// state's does not.
    LargerCountUnderTheTrial,
    /// A read of an element the surrounding state's count declares and the
    /// trial's does not.
    SmallerCountUnderTheTrial,
    /// A read of a guard the trial answers absent, which the surrounding
    /// state does not.
    GuardClosedByTheTrial,
    /// A read of a guard the trial opens, which the surrounding state does
    /// not.
    GuardOpenedByTheTrial,
    /// A read of a child a call's run declared under the trial before the
    /// run first depended on what the trial supposed.
    ChildDeclaredBeforeItsRunDepended,
    /// A read of a child a call's run declared under the trial after the
    /// run first depended on what the trial supposed.
    ChildDeclaredAfterItsRunDepended,
    /// A read of a child a call's run declared under the trial in the same
    /// request as a read whose answer depended on the trial, the child's
    /// declaration not having depended.
    ChildDeclaredInTheRequestOfAReadThatDepended,
    /// A read that depended on the trial and read a passed binding through
    /// a declarer whose declaration did not depend: an argument on trial.
    ArgumentOnTrialThroughADeclarerThatDidNot,
    /// A read that depended on the trial and read a passed binding through
    /// a declarer whose declaration did.
    ThroughADeclarerThatDepended,
    /// A trial whose first read through its view (constraint c0: the first
    /// read of that view in every reading, and with views held together)
    /// the opener names by a passed binding: the read the core resolves
    /// through the declarer's declaration in the opener's own state.
    FirstReadThroughAViewNamingAPassedBinding,
    /// A read that depended on the trial and whose working-out reached a
    /// shape, built in a section on the kernel.
    SectionUnderTheView,
    /// A read that depended, of a place the work of an earlier read of its
    /// trial had answered.
    DependedOfAPlaceAnsweredEarlier,
    /// A read that depended, of a node declared like another an earlier
    /// read of its trial had worked out.
    DependedOfANodeDeclaredAlike,
    /// A read flagged "did not depend" of a view-opener the trial met and
    /// deferred to the state it was opened in, the opener having taken in
    /// nothing of the trial.
    OpenerMetUnderTheTrialNotDepended,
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
    /// A solve decided on a candidate one of whose parts leaves its
    /// unknown absent.
    DecidedOnAnAbsentPart,
    /// A solve decided on a candidate one of whose parts leaves its
    /// unknown unassigned.
    DecidedOnAnUnassignedPart,
    NoCandidateHolds,
    /// A candidate up to the decision rejected, on its edited snapshot,
    /// by a deciding constraint that is not the first of its list.
    RejectedNotByTheFirstDeciding,
    K6NotJudged,
    ComparedByK8,
    ComparedByK9,
    /// A host's answer compared with the reference interpreter's.
    ComparedWithTheReference,
    /// An opener that answered "not supposable".
    OpenerNotSupposable,
    /// A solve that answered "cycle", reached again under its own view.
    RingAtTheOpener,
    /// A part of such a solve, which answered a failure.
    PartOfARingAtTheOpener,
    TrialsSupposingAbsent,
    TrialsSupposingAFailure,
    RunsOfTheCoreUnderTest,
    RunsOfAnOracleCore,
}

impl Count {
    pub const EVERY: [Count; 53] = [
        Count::Cases,
        Count::Trials,
        Count::ReadsJudged,
        Count::ComparedByK1,
        Count::LeftOutByK1,
        Count::TrialsWithNoEdit,
        Count::NotDependedInATrialWithNoEdit,
        Count::Depended,
        Count::NotDepended,
        Count::NotDependedBesideAReadThatDiffers,
        Count::DependedAsTheSurroundingState,
        Count::SupposedValueOfAnotherType,
        Count::PlaceWhereNothingIsDeclared,
        Count::RingUnderTheView,
        Count::SupposedBelowAnAbsentParent,
        Count::FailureByValueUnderTheTrial,
        Count::LargerCountUnderTheTrial,
        Count::SmallerCountUnderTheTrial,
        Count::GuardClosedByTheTrial,
        Count::GuardOpenedByTheTrial,
        Count::ChildDeclaredBeforeItsRunDepended,
        Count::ChildDeclaredAfterItsRunDepended,
        Count::ChildDeclaredInTheRequestOfAReadThatDepended,
        Count::ArgumentOnTrialThroughADeclarerThatDidNot,
        Count::ThroughADeclarerThatDepended,
        Count::FirstReadThroughAViewNamingAPassedBinding,
        Count::SectionUnderTheView,
        Count::DependedOfAPlaceAnsweredEarlier,
        Count::DependedOfANodeDeclaredAlike,
        Count::OpenerMetUnderTheTrialNotDepended,
        Count::TwiceRanNoMoreBodiesThanOnce,
        Count::LogToldWithTheSnapshotsAnswersThere,
        Count::LogToldOnAnEditWithNoRunOfTheOpener,
        Count::LogToldOnAnEditByARunOfTheOpener,
        Count::ComparedForNoTrace,
        Count::Decided,
        Count::DecidedNotAtTheFirst,
        Count::DecidedNotAtTheLast,
        Count::DecidedOnAnAbsentPart,
        Count::DecidedOnAnUnassignedPart,
        Count::NoCandidateHolds,
        Count::RejectedNotByTheFirstDeciding,
        Count::K6NotJudged,
        Count::ComparedByK8,
        Count::ComparedByK9,
        Count::ComparedWithTheReference,
        Count::OpenerNotSupposable,
        Count::RingAtTheOpener,
        Count::PartOfARingAtTheOpener,
        Count::TrialsSupposingAbsent,
        Count::TrialsSupposingAFailure,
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
            Count::NotDependedInATrialWithNoEdit => "not depended, in a trial with no edit",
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
            Count::LargerCountUnderTheTrial => "elements of a count larger under the trial",
            Count::SmallerCountUnderTheTrial => "elements of a count smaller under the trial",
            Count::GuardClosedByTheTrial => "guards the trial closed",
            Count::GuardOpenedByTheTrial => "guards the trial opened",
            Count::ChildDeclaredBeforeItsRunDepended => {
                "children declared before their run depended"
            }
            Count::ChildDeclaredAfterItsRunDepended => "children declared after their run depended",
            Count::ChildDeclaredInTheRequestOfAReadThatDepended => {
                "children declared in the request of a read that depended"
            }
            Count::ArgumentOnTrialThroughADeclarerThatDidNot => {
                "arguments on trial, through a declarer that did not depend"
            }
            Count::ThroughADeclarerThatDepended => "reads through a declarer that depended",
            Count::FirstReadThroughAViewNamingAPassedBinding => {
                "first reads through a view naming a passed binding"
            }
            Count::SectionUnderTheView => "reads waiting on a section under the view",
            Count::DependedOfAPlaceAnsweredEarlier => {
                "depended, of a place an earlier read answered"
            }
            Count::DependedOfANodeDeclaredAlike => {
                "depended, of a node declared like one an earlier read worked out"
            }
            Count::OpenerMetUnderTheTrialNotDepended => {
                "not depended, of an opener the trial met and deferred"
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
            Count::DecidedOnAnAbsentPart => {
                "solves decided on a candidate leaving an unknown absent"
            }
            Count::DecidedOnAnUnassignedPart => {
                "solves decided on a candidate leaving an unknown unassigned"
            }
            Count::NoCandidateHolds => "solves where no candidate holds",
            Count::RejectedNotByTheFirstDeciding => {
                "candidates rejected by a deciding constraint not the first"
            }
            Count::K6NotJudged => "solves K6 did not judge",
            Count::ComparedByK8 => "paths K8 compared",
            Count::ComparedByK9 => "reads K9 compared",
            Count::ComparedWithTheReference => "answers compared with the reference",
            Count::OpenerNotSupposable => "openers not supposable",
            Count::RingAtTheOpener => "solves on a ring at the opener",
            Count::PartOfARingAtTheOpener => "parts of a solve on a ring at the opener",
            Count::TrialsSupposingAbsent => "trials supposing absent",
            Count::TrialsSupposingAFailure => "trials supposing a failure",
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
        let parts: &[toy::Part] = match decision {
            Decision::At { parts, .. } => parts,
            Decision::NoCandidateHolds => &[],
        };
        let leaves = |part: toy::Part| u64::from(parts.contains(&part));
        self.add(Count::DecidedOnAnAbsentPart, leaves(toy::Part::Absent));
        self.add(
            Count::DecidedOnAnUnassignedPart,
            leaves(toy::Part::Unassigned),
        );
        self.add(
            Count::RejectedNotByTheFirstDeciding,
            judged.rejected_not_by_the_first,
        );
        self.add(Count::K6NotJudged, u64::from(!judged.k6_judged));
        self.add(Count::ComparedByK8, judged.by_k8);
        self.add(Count::ComparedByK9, judged.by_k9);
    }

    /// Counts one log, judged against `truth`, whose trials each supposed
    /// a value of another type than its place answers or not, as
    /// `another_type` says of each in turn, and whose opener names its
    /// first read by a passed binding or not, as `first_read_passed` says.
    pub fn log(
        &mut self,
        log: &Log,
        truth: &Truth,
        another_type: &[bool],
        first_read_passed: bool,
    ) {
        let trials = truth.trials().iter().zip(&log.0).zip(another_type);
        for (at, ((trial, row), another_type)) in trials.enumerate() {
            self.add(Count::SupposedValueOfAnotherType, u64::from(*another_type));
            let first_passed = first_read_passed && !row.is_empty();
            self.add(
                Count::FirstReadThroughAViewNamingAPassedBinding,
                u64::from(first_passed),
            );
            self.trial(truth, at, trial, row);
        }
    }

    fn trial(&mut self, truth: &Truth, at: usize, trial: &Trial, row: &[Saw]) {
        self.add(Count::Trials, 1);
        self.add(Count::ReadsJudged, row.len() as u64);
        let supposes = |outcome: &Expect| u64::from(trial.supposing().any(|(_, at)| at == outcome));
        self.add(Count::TrialsSupposingAbsent, supposes(&Expect::Absent));
        self.add(
            Count::TrialsSupposingAFailure,
            supposes(&Expect::Failure(toy::unassigned())),
        );
        match &truth.edited[at] {
            Some(edited) => {
                let compared = edited.compared.len() as u64;
                self.add(Count::ComparedByK1, compared);
                self.add(Count::LeftOutByK1, row.len() as u64 - compared);
            }
            None => {
                self.add(Count::TrialsWithNoEdit, 1);
                let not_depended = row.iter().filter(|saw| !saw.depended).count();
                self.add(Count::NotDependedInATrialWithNoEdit, not_depended as u64);
            }
        }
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
            if let Some(place) = place {
                let shown = Shown {
                    trial,
                    own: &truth.depended[at],
                    surrounding: &truth.surrounding[place],
                };
                self.shape(&shown, place);
            }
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
        let deferred = |place: &ModelPath| {
            let mut deferrals = trial.deferrals().iter();
            deferrals.any(|deferral| deferral.path == *place)
        };
        let met = !saw.depended && place.is_some_and(deferred);
        self.add(Count::OpenerMetUnderTheTrialNotDepended, u64::from(met));
        let by_value = matches!(saw.sight, Sight::Failed(Failure::OfKind { .. }));
        self.add(Count::FailureByValueUnderTheTrial, u64::from(by_value));
    }

    /// Counts the shape of the read of `place` that `shown` shows.
    fn shape(&mut self, shown: &Shown, place: &ModelPath) {
        if let Some(larger) = shown.count_larger(place) {
            let count = match larger {
                true => Count::LargerCountUnderTheTrial,
                false => Count::SmallerCountUnderTheTrial,
            };
            self.add(count, 1);
        }
        if let Some(opened) = shown.guard_opened(place) {
            let count = match opened {
                true => Count::GuardOpenedByTheTrial,
                false => Count::GuardClosedByTheTrial,
            };
            self.add(count, 1);
        }
        if let Some(after) = shown.child_declared_after_its_run_depended(place) {
            let count = match after {
                true => Count::ChildDeclaredAfterItsRunDepended,
                false => Count::ChildDeclaredBeforeItsRunDepended,
            };
            self.add(count, 1);
        }
        if shown.child_declared_in_the_request_of_a_read_that_depended(place) {
            self.add(Count::ChildDeclaredInTheRequestOfAReadThatDepended, 1);
        }
        if let Some(declarer_depended) = shown.through_a_declarer_that_depended(place) {
            let count = match declarer_depended {
                true => Count::ThroughADeclarerThatDepended,
                false => Count::ArgumentOnTrialThroughADeclarerThatDidNot,
            };
            self.add(count, 1);
        }
        self.add(
            Count::SectionUnderTheView,
            u64::from(shown.waits_on_a_section(place)),
        );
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

/// What a read of one trial shows of its place: the trial, the paths that
/// depended on its own substitution, and what a fresh core answers at the
/// place in the surrounding state.
struct Shown<'a> {
    trial: &'a Trial,
    own: &'a BTreeSet<ModelPath>,
    surrounding: &'a Sight,
}

impl Shown<'_> {
    /// Where `place` is an element of a collection whose count the trial
    /// and the surrounding state differ on there: whether the trial's is
    /// the larger. An element the trial does not declare is read absent.
    fn count_larger(&self, place: &ModelPath) -> Option<bool> {
        let (collection, step) = place.parent()?;
        let StepKey::Index(index) = step.key() else {
            return None;
        };
        let count = match &self.trial.answer(&collection)?.outcome {
            Expect::Value(Out::Elements { count, .. }) => *count,
            _ => return None,
        };
        let under_the_trial = *index < count;
        let surrounding = *self.surrounding != Sight::Absent;
        (under_the_trial != surrounding).then_some(under_the_trial)
    }

    /// Where `place` is a guard that the trial and the surrounding state
    /// differ on whether it is open or closed: whether the trial opened it.
    fn guard_opened(&self, place: &ModelPath) -> Option<bool> {
        let answer = self.trial.answer(place)?;
        if answer.node != Some(ToyKind::Guard) {
            return None;
        }
        let members = Sight::Failed(Failure::WrongType {
            expected: type_name::<i64>(),
            found: type_name::<toy::Members>(),
        });
        match &answer.outcome {
            Expect::Absent => (*self.surrounding != Sight::Absent).then_some(false),
            Expect::Value(_) => (*self.surrounding != members).then_some(true),
            Expect::Failure(_) => None,
        }
    }

    /// Where `place` is a child a call's run declared under the trial, the
    /// run having depended on the trial: whether it declared the child
    /// after it first did.
    fn child_declared_after_its_run_depended(&self, place: &ModelPath) -> Option<bool> {
        let trace = self.trial.reference();
        let (call, _) = trace.declaring_run(place)?;
        if !self.own.contains(call) {
            return None;
        }
        let seeds = self.trial.own_seeds();
        Some(declaration_depended(trace, self.own, &seeds, place))
    }

    /// Whether `place` is a child a call's run declared under the trial, the
    /// run having depended on the trial and the child's declaration not,
    /// in the same request as a read whose answer depended on the trial.
    fn child_declared_in_the_request_of_a_read_that_depended(&self, place: &ModelPath) -> bool {
        self.child_declared_after_its_run_depended(place) == Some(false)
            && declared_beside_a_read_that_depended(self.trial.reference(), self.own, place)
    }

    /// Where `place` depended on the trial and read a passed binding
    /// through a declarer: whether a declarer's declaration depended.
    fn through_a_declarer_that_depended(&self, place: &ModelPath) -> Option<bool> {
        let trace = self.trial.reference();
        let mut declarers = trace.read_through_by(place).peekable();
        if !self.own.contains(place) || declarers.peek().is_none() {
            return None;
        }
        let seeds = self.trial.own_seeds();
        Some(declarers.any(|declarer| declaration_depended(trace, self.own, &seeds, declarer)))
    }

    /// Whether `place` depended on the trial and its working-out reached a
    /// shape.
    fn waits_on_a_section(&self, place: &ModelPath) -> bool {
        let is_shape = |path: &ModelPath| {
            let answer = self.trial.answer(path);
            answer.is_some_and(|answer| matches!(answer.node, Some(ToyKind::Shape(_))))
        };
        self.own.contains(place) && worked_out_from(self.trial, place).iter().any(is_shape)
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
