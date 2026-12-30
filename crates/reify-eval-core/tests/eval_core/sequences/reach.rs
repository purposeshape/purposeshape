//! What a run of the sequences reached: the shapes of design and event
//! the census counts, and the final answers checked, so a test can show a
//! run is not vacuous (PRD 12.1 rule 9).

use std::collections::BTreeMap;

/// Declares `Shape` and `Shape::ALL` from one list, so every shape the
/// enum names is one the census looks for.
macro_rules! shapes {
    ($($(#[$doc:meta])* $shape:ident,)*) => {
        /// A shape of design or event a run reached, counted to show the run
        /// is not vacuous (PRD 12.1 rule 9).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Shape {
            $($(#[$doc])* $shape,)*
        }

        impl Shape {
            /// Every shape, in the order declared.
            pub const ALL: &'static [Shape] = &[$(Shape::$shape),*];
        }
    };
}

shapes! {
    /// A cell's value.
    CellValue,
    ScopeValue,
    GuardValue,
    /// A guard answering absent because its condition reads false.
    GuardAbsentOnFalse,
    /// A path below a guard that answers absent.
    UnderAbsentGuard,
    CollectionValue,
    /// A node a collection declares at an index.
    CollectionElement,
    /// An index at or past a collection's count, answering absent.
    IndexPastCount,
    /// The value of a cell that picks an element.
    PickerValue,
    /// A failure naming the type read and the type found.
    WrongType,
    /// A cell answering its own failure: its divisor reads zero.
    DivisionByZero,
    /// A cell blocked by the failure at a ref it read.
    BlockedBy,
    /// "cycle" at a path where a node is declared: a node on a ring of
    /// waits, or one that answers what it read there.
    Cycle,
    /// "cycle" at a path with no declaration of its own: one whose
    /// declaration waited on a ring.
    CycleThroughStructure,
    /// A node deeper than the depth setting, or a path below one.
    TooDeep,
    /// A node declaring more children than the children-per-node setting,
    /// or a path below one.
    TooManyChildren,
    /// A cell blocked by a ref whose answer is a limit failure.
    BlockedByLimit,
    /// A box a shape made on the toy kernel.
    BoxValue,
    /// The volume a measure read from the toy kernel.
    MeasureValue,
    /// A call's value.
    CallValue,
    /// An answer at a path a call's run declared.
    BodyDeclaredChild,
    /// A child a call's run declared at a step whose chain holds an
    /// iteration link.
    ChildDeclaredInLoop,
    /// A child a call's run declared while its "when" reads true.
    ChildOnTakenBranch,
    /// A path at a call's site step answering absent because the call's
    /// "when" reads false.
    ChildOnUntakenBranch,
    /// An answer checked for a request left live after a Drive of no
    /// turns, told after a later event.
    LeftLiveAnswer,
    /// A Drive of no turns whose request is then ended.
    DriveZeroEnded,
    /// A Trim that removed a result from the store (leaf ρ).
    TrimRemovedResult,
    /// An Edit from a snapshot other than the latest.
    EditFromNonLatest,
    /// An Edit that sets or removes a limit setting.
    LimitEdited,
    /// A request given a budget, which the core ended when it ran out.
    EndedByBudget,
    /// A request given a budget, answered at every path it demanded.
    AnsweredWithinBudget,
    /// A warm kind's result claimed deterministic, handed to check 2's core
    /// because requests on two snapshots waited at once.
    HandedColdWarmResult,
    /// Two requests opened together on one snapshot, a path in both their
    /// demands (leaf τ).
    TogetherSharedPath,
    /// Two requests opened together, on a snapshot and on an edit of it.
    TogetherOnAnEdit,
    /// Two requests opened together whose demands name paths at two
    /// priorities or more.
    TogetherAtTwoPriorities,
    /// Of two requests opened together on one snapshot, one ended by its
    /// paths budget and the other answered.
    OneOfTwoEndedByBudget,
    /// A request the host ended while another live one still waited for an
    /// answer.
    EndedWhileAnotherWaits,
    /// An answer the order check compared.
    OrderComparison,
    /// A solve's value: the first candidate whose constraints all held.
    SolveValue,
    /// A solve none of whose candidates held.
    SolveFoundNoCandidate,
    /// A solved node's value: its part of a solution.
    SolvedPart,
    /// A cell a trial of a solve answered.
    TrialReachedCell,
    /// A guard a trial of a solve answered.
    TrialReachedGuard,
    /// A collection a trial of a solve answered.
    TrialReachedCollection,
    /// A call a trial of a solve answered.
    TrialReachedCall,
    /// A guard path present in one trial of a solve and absent in another.
    TrialChangedGuard,
    /// A collection path whose count differs between two trials of a solve.
    TrialChangedCount,
    /// A trial of a solve whose own view supposes absent at a place: a
    /// candidate leaving an unknown absent.
    SolveTrialSupposedAbsent,
    /// A trial of a solve whose own view supposes the failure
    /// `toy::unassigned()` at a place: a candidate leaving an unknown
    /// unassigned.
    SolveTrialSupposedUnassigned,
    /// An edit after which a solve with the same reads before its view
    /// rested on a member whose content differs from the one it had in the
    /// snapshot edited from.
    RestedOnMemberChanged,
    /// An edit after which a solve's trials rested on the same members,
    /// with the same contents, as in the snapshot edited from.
    RestedOnUnchanged,
    /// An edit after which a member of what a solve's trials rested on in
    /// the snapshot edited from depends on a substituted place in the
    /// later trials.
    RestedOnMemberCameToDepend,
    /// An edit after which a solve with the same reads before its view
    /// answers otherwise, though the only members of what its trials
    /// rested on in the snapshot edited from whose contents changed are
    /// inputs read by no path that answered, only by calls a trial dropped:
    /// calls whose child a trial read with no read of the call itself, so
    /// the core drops each as it declares the child (contract 10). No
    /// member came to depend. A stored solve whose record held no dropped
    /// call's reads would be found after the edit, answering wrongly.
    RestedOnDroppedCallChangedAnswer,
    /// A solve answered with no Solve body started since a request was
    /// first opened on its snapshot: found in the store.
    SolveFoundInStore,
    /// A solve answered at a sibling instance of one whose solve an earlier
    /// request was told: the two places agree before their views, but the
    /// instances are declared otherwise, a trial reads a passed argument
    /// through the instance, and the answers differ. A record of the
    /// earlier solve would be found there wrongly if the declaration on the
    /// solve's path were not a member of what its trials rested on
    /// (contract 6).
    SolveAtSiblingDeclaredOtherwise,
    /// A solve answered inside a trial of another solve, whose answer
    /// depended on that trial's own supposition, and which ran trials of
    /// its own there: its view opened inside the trial's (contract 6, a
    /// view inside a view).
    InnerSolveFollowedOuterTrial,
    /// Two solves of one snapshot answering "cycle", a trial of each
    /// having deferred to the other: each waits on the other's running
    /// body (contract 7.7).
    MutuallyDependentSolves,
    /// A trial deferred a solve to the state its own solve runs in, which
    /// took in nothing that depended on the trial's supposition, and was
    /// given an answer that is not a failure.
    InnerSolveDeferred,
    /// The first request on a snapshot edited from one that a live request
    /// is on, answered in full or not, whatever limit settings the two
    /// snapshots hold: what the new snapshot inherits is taken then
    /// (contract 4.4, 7.6).
    Inherited,
    /// The first request on a snapshot edited from one a live request is
    /// on demands a path that a live request there demanded and had not
    /// been told when the new request was made. What is inherited is taken then, and nothing
    /// answered there afterwards is served in the new snapshot (contract
    /// 4.4).
    InheritedWhileUnanswered,
    /// An `InheritedWhileUnanswered` request on a snapshot made by an edit
    /// from one other than the latest: a preview branching from an earlier
    /// snapshot.
    InheritedWhileUnansweredOffLatest,
    /// The first request on a snapshot edited from one whose own first
    /// request inherited and, when the new request was made, had not been
    /// answered in full, with no turn of the core since it was opened. The
    /// source's confirmation was then outstanding, a walk going on only in
    /// a turn, and the new snapshot starts from what it still had to check
    /// as well as its own edit (contract 4.4, third bullet).
    InheritedFromUnfinishedInheritance,
    /// After an `Inherited` request is answered in full, a node read by an
    /// answer demanded in both snapshots, which reads a changed input
    /// itself or through what it reads, answers the same in both: the
    /// change stops there, and what read it is confirmed without running.
    InheritedChangeStoppedAtUnchanged,
    /// After an `Inherited` request is answered in full, a node kept in the
    /// snapshot edited from, answered again in the new one, whose reads
    /// there omit a place it read before: a reader whose earlier read
    /// changed left a branch, which must not be brought up to date for it
    /// (PRD 13.1 point 1).
    InheritedReaderLeftBranch,
    /// After an `Inherited` request is answered in full, a node kept in the
    /// snapshot edited from and answered in the new one, answering alike in
    /// both, whose run declared a child in the earlier snapshot that it
    /// does not declare in the later one (contract 7.1, leaf μ₂).
    InheritedChildDisappeared,
    /// After an `Inherited` request is answered in full, a node kept in the
    /// snapshot edited from and answered in the new one, answering alike in
    /// both, whose run declares a child in the later snapshot that it did
    /// not declare in the earlier one (contract 7.1, leaf μ₂).
    InheritedChildAppeared,
    /// After an `Inherited` request is answered in full, a solve kept in
    /// the snapshot edited from and answered in the new one, whose trials
    /// there rested on a node that, in the new one, reads the solve's
    /// unknown, or the solve, outside any view, directly or through what it
    /// reads (PRD 13.1 point 3, leaf ν). The solve's re-check must not wait
    /// on that node.
    InheritedSolveRestedOnCameToReadItsUnknown,
    /// After an `Inherited` request on a snapshot whose depth setting
    /// differs from that of the snapshot it was edited from is answered in
    /// full, a path kept there and answered in the new one that answers
    /// too deep in the new one and did not in the earlier (contract 7.6,
    /// leaf ξ₃).
    InheritedLimitMadePathTooDeep,
    /// As `InheritedLimitMadePathTooDeep`, a path that answered too deep in
    /// the earlier snapshot and does not in the new one.
    InheritedLimitMadeTooDeepPathLegal,
    /// After an `Inherited` request on a snapshot whose children setting
    /// differs from that of the snapshot it was edited from is answered in
    /// full, a path kept there and answered in the new one that answers
    /// "too many children" in exactly one of the two (contract 7.6, leaf
    /// ξ₃).
    InheritedChildrenSettingMovedNode,
    /// The first request on a snapshot edited from one where a live request
    /// had been told a path and then had it dropped from its demand, no
    /// live request there still keeping it, the edit having changed an
    /// input that path's answer read there, demands that path: it was not
    /// kept, so it is answered afresh, never inherited as it was (contract
    /// 4.4, sixth bullet).
    DroppedEditedDemandedAgain,
    /// A replacement of a request's demand demanding a path the request did
    /// not demand, told after it.
    ReplacedDemandGainedPath,
    /// A final answer the debug mode re-derived from its snapshot's index
    /// (check 3 of PRD 5.5), so a run shows check 3 ran.
    AnswerRederived,
    /// A body that claimed its result deterministic, which the debug mode
    /// ran again to check the claim (contract 5.6).
    DeterminismRerun,
    /// A result returned again whose cold re-run its kind judged (contract
    /// 5.6): the debug mode ran it again cold and its kind said whether the
    /// result is within its tolerance of the cold one.
    ToleranceJudged,
    /// A path check 2 compared whose answer reads, directly or through
    /// what it reads, a value of a shape in its non-deterministic mode,
    /// where the session core's selection held such shapes: the fresh core
    /// answered it handed the shapes the session's run made (contract 11,
    /// G0; PRD 5.5 check 2).
    SeededNondeterministicShapeRead,
    /// A path check 2 compared where the session core's selection held a
    /// solve's result not claimed deterministic: a view-opener whose trials
    /// took a result not claimed deterministic, which the fresh core was
    /// handed (contract 5.6; Leo's ruling of esc-10571-3).
    SeededNondeterministicSolve,
    /// A warm answer the core told that differs from the node's cold value:
    /// its run was given last time's answer and started from it (contract
    /// 5.7), within the node's tolerance (PRD 5.5 check 1).
    WarmVaried,
    /// A warm answer the core told equal to the one told last at its path,
    /// though the node's cold value changed: last time's result returned
    /// again (contract 5.6, last bullet).
    WarmReturnedAgain,
    /// An answer check 1 compared whose reads reach, directly or through
    /// what they read, a warm node handed the answer the core told there.
    HandedWarmRead,
    /// A path check 2 compared where the session core's selection held a
    /// warm result not claimed deterministic, which the fresh core was
    /// handed (PRD 5.5 check 2).
    SeededWarm,
    /// A warm-started solve's answer the core told that differs from the
    /// cold solve's: its run tried last time's solution first, and it held
    /// (contract 5.6, 5.7).
    WarmSolveVaried,
    /// A warm-started solve's answer told on a snapshot whose edit moved
    /// back the inputs the edit before it moved, equal to the answer told
    /// there on the snapshot before both: the earlier result found again
    /// though a warm run between filed one beside it (contract 6; PRD 13.1
    /// point 7).
    WarmSolveFoundAgain,
    /// An answer check 1 compared whose reads reach, directly or through
    /// what they read, a warm-started solve handed the answer the core told
    /// there.
    HandedWarmSolveRead,
    /// A read through a probe's view of a declared node that did not depend
    /// on the view's own substitution.
    ViewReadDidNotDepend,
    /// A read through a probe's view of a child a call's run declared before
    /// the run first depended on the substitution, the call itself having
    /// depended.
    ViewReadChildDeclaredBeforeRunDepended,
    /// A read through a probe's view of a child a call's run declared once
    /// the call depended on the substitution, by its declaration or by what
    /// its run had reached.
    ViewReadChildDeclaredAfterRunDepended,
    /// A read through a probe's view of a child a call's run declared in the
    /// same request as a read whose answer depended on the substitution,
    /// the child's declaration not having depended.
    ViewReadChildDeclaredBesideARead,
    /// A read through a probe's view answering a failure.
    ViewReadFailure,
    /// A read through a probe's view answering absent.
    ViewReadAbsent,
    /// A read through a probe's view of a node that read a passed binding
    /// and depended on the substitution, though its declaration did not.
    ViewReadArgumentOnTrial,
    /// A read through a probe's view of an opener its trial deferred to the
    /// state the probe runs in, answered with no failure.
    ViewReadDeferredOpener,
    /// A trial of a probe whose own view supposes absent at a place: a
    /// candidate leaving an unknown absent.
    ProbeTrialSupposedAbsent,
    /// A trial of a probe whose own view supposes the failure
    /// `toy::unassigned()` at a place: a candidate leaving an unknown
    /// unassigned.
    ProbeTrialSupposedUnassigned,
    /// A read through the view of a probe that ran trials inside another
    /// probe's trial, which depended on the outer substitution and not on
    /// the inner probe's own.
    NestedViewReadDependedOnlyOnOuter,
    /// A read through the view of a probe that ran trials inside another
    /// probe's trial, which depended on the inner probe's own substitution.
    NestedViewReadDependedOnOwn,
    /// A read a probe's trial made through its one view that its edited
    /// snapshot spoke for, of an element of a collection whose count
    /// depended on the trial (catalogue C14).
    EditedTrialCountOnTrial,
    /// A read an edited snapshot spoke for of a member of a guard whose
    /// condition depended on the trial.
    EditedTrialGuardOnTrial,
    /// A read an edited snapshot spoke for that reached a supposed place
    /// whose parent the trial answered absent.
    EditedTrialSupposedBelowAbsentParent,
    /// A read an edited snapshot spoke for that reached a supposed place
    /// whose supposed value is of another type than its node's kind
    /// answers.
    EditedTrialSupposedOtherType,
    /// A read an edited snapshot spoke for that the probe flagged as not
    /// depending on its own view, which a fresh core on the enclosing
    /// chain's edited snapshot, the snapshot itself for a probe's trial,
    /// answered alike.
    EditedTrialReadDidNotDepend,
    /// A read a chain of trials made three views deep or more that its
    /// edited snapshot spoke for and a fresh core answered alike.
    EditedTrialThreeViewsDeep,
    /// A compared read of a chain of trials that reached a view-opener
    /// which followed the trial.
    EditedTrialReachedFollower,
    /// A compared read of a trial nested in another that reached a
    /// view-opener deferred to an enclosing trial's state, not the
    /// snapshot's.
    EditedTrialReachedDeferredFromTwoViews,
    /// A compared read that reached a view-opener an opener of its chain
    /// took in, held in the edited snapshot at its answer there (the answer
    /// that stays).
    EditedTrialAnswerStayed,
    /// A read on a loop between two openers, each meeting the other's
    /// unknown only through its own view, whose failure the comparison
    /// accepted.
    EditedTrialLoopAccepted,
    /// A solve's first answer on a snapshot whose accepted trial the two
    /// answer-only checks judged: its constraints hold on the snapshot, and
    /// each place it read answers there what the trial saw.
    AcceptedTrialChecked,
    /// A solve's first answer on a snapshot whose accepted trial the two
    /// answer-only checks left out: a warm-started solve whose trials met a
    /// view-opener that opened a view of its own, its run filed nowhere
    /// (`filed_nowhere`).
    AcceptedTrialLeftOutFiledNowhere,
    /// An answer check 2 left out: one worked out from an answer no store
    /// can carry, a warm-started solve whose run is filed nowhere or an
    /// answer that depended on one
    /// (`filed_nowhere::worked_out_from_an_answer_in_no_store`), which a
    /// fresh core works out itself (contract 6, "When nothing is filed").
    FreshCheckLeftOutFiledNowhere,
    /// As `FreshCheckLeftOutFiledNowhere`, an answer the order check left
    /// out.
    OrderCheckLeftOutFiledNowhere,
    /// An answer at a warm-started solve whose run is filed, for which
    /// `filed_nowhere::warm_solve_filed_nowhere` does not hold, compared by
    /// check 2 and by the order check: a store carries it.
    FiledWarmSolveComparedByBothChecks,
    /// A final or pending answer at a node other than a slow one, told to
    /// a request shown an intermediate answer there before: a reader shown
    /// what a slow node's partial gives it (contract 9).
    ReaderShownBeforeFinal,
    /// A progress note told to a request for a path it does not demand: a
    /// slow node a path it demands needs (contract 9, 2.4).
    ProgressForUndemandedPath,
    /// An intermediate answer told at a path of a snapshot, equal to the
    /// one shown there on the snapshot it was edited from: what the edited
    /// snapshot's work met was the earlier run in flight (contract 10).
    ShownOnEditedSnapshot,
    /// A pending answer: a slow node's last step met the kernel's
    /// transient fault, or a node waited on one that did (contract 9).
    PendingTold,
    /// A pending answer whose last final result is a final answer told at
    /// its path before (contract 9: "the last result this path had").
    PendingLastToldBefore,
    /// A final answer told to a request at a path it was told pending at
    /// before: its snapshot came to have one (contract 9, as ruled,
    /// esc-10574-4).
    FinalAfterPending,
    /// A pending answer on an edited snapshot at a path the snapshot it
    /// was edited from had answered final: a re-check of what it inherited,
    /// or new work there, met the failure.
    PendingOnEditedSnapshot,
    /// A final answer at a path told pending on an earlier snapshot: the
    /// transient failure does not survive into a later snapshot.
    FinalOnLaterSnapshotAfterPending,
    /// An intermediate answer at a call: a display run of the call answered
    /// the slow child it declares from what that child shows (contract
    /// Example 7, as ruled, esc-10574-4).
    DisplayRunAnsweredChild,
    /// A told answer of a node that ran no trial, whose `Core::reads`
    /// equalled the reference's record and listed the declaration of a
    /// declarer a passed binding walked through (leaf υ).
    ReadsListedDeclaration,
    /// As `ReadsListedDeclaration`, reads that listed a child the node's
    /// run declared and read.
    ReadsListedChild,
    /// As `ReadsListedDeclaration`, reads that listed a snapshot input.
    ReadsListedInput,
    /// A told answer of a view-opener whose `Core::reads` listed, after
    /// what it read before its first view, a member of what its trials
    /// rested on, `Core::readers` at each place they named checked as
    /// their inverse (leaf υ).
    ReadsListedRestedOnMember,
}

/// What a run reached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reach {
    /// Final answers checked, by snapshot index.
    checked: BTreeMap<usize, u64>,
    shapes: BTreeMap<Shape, u64>,
    /// Distinct paths of a snapshot answered.
    answered: u64,
    /// Answers compared by no check: check 1 skipped them, and check 2
    /// left them out. Outside `Shape::ALL`, since the gate holds it at
    /// zero.
    compared_by_no_check: u64,
}

impl Reach {
    /// Counts `shape` reached once.
    pub fn reached(&mut self, shape: Shape) {
        self.reached_times(shape, 1);
    }

    /// Counts `shape` reached `times` times.
    pub fn reached_times(&mut self, shape: Shape, times: u64) {
        *self.shapes.entry(shape).or_default() += times;
    }

    /// Counts a final answer checked on snapshot `snapshot`.
    pub fn answer_checked(&mut self, snapshot: usize) {
        *self.checked.entry(snapshot).or_default() += 1;
    }

    /// Counts a distinct path of a snapshot answered.
    pub fn path_answered(&mut self) {
        self.answered += 1;
    }

    /// How many final answers were checked on snapshot `snapshot`.
    pub fn checked_on(&self, snapshot: usize) -> u64 {
        self.checked.get(&snapshot).copied().unwrap_or(0)
    }

    /// How many distinct paths of a snapshot were answered.
    pub fn answered(&self) -> u64 {
        self.answered
    }

    /// Counts `times` answers compared by no check.
    pub fn compared_by_no_check_times(&mut self, times: u64) {
        self.compared_by_no_check += times;
    }

    /// How many answers no check compared.
    pub fn compared_by_no_check(&self) -> u64 {
        self.compared_by_no_check
    }

    /// How many answers the order check compared.
    pub fn order_compared(&self) -> u64 {
        self.count(Shape::OrderComparison)
    }

    /// Adds what another run reached.
    pub fn add(&mut self, other: &Reach) {
        for (snapshot, checked) in &other.checked {
            *self.checked.entry(*snapshot).or_default() += checked;
        }
        for (shape, count) in &other.shapes {
            *self.shapes.entry(*shape).or_default() += count;
        }
        self.answered += other.answered;
        self.compared_by_no_check += other.compared_by_no_check;
    }

    /// The shapes never reached, in the order of `Shape::ALL`.
    pub fn missing(&self) -> Vec<Shape> {
        Shape::ALL
            .iter()
            .copied()
            .filter(|shape| self.count(*shape) == 0)
            .collect()
    }

    /// How often `shape` was reached.
    pub fn count(&self, shape: Shape) -> u64 {
        self.shapes.get(&shape).copied().unwrap_or(0)
    }
}
