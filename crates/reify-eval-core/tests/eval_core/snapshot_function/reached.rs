//! What a walk reached, counted from what the host saw,
//! its account of indexes and the reference meaning, so that a walk that
//! passes without reaching what it is for shows. `Reached` holds a walk's
//! counts and the most the work checks measured; a `Census` counts one
//! session's steps into it, and the work checks count their own.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::{Failure, Path, RequestError};

use super::driver::{Driver, Index, Opened, Played, Told};
use super::family::{Rule, SnapshotNo};
use super::meaning::Meaning;
use super::moves::{Allowed, Move, On, RequestNo, Step};
use crate::probe::Log;
use crate::sequences::design::ModelPath;
use crate::sequences::seen::Seen;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Count {
    Sessions,
    /// Sessions played and judged, but neither closed nor walked on: their
    /// core's state and account were met before with at least as many
    /// moves left (`sessions::Merging`). Never required.
    StatesMerged,
    Moves,
    AnswersCompared,
    /// Answers told on a snapshot that inherited from S, at a path told on
    /// S by then, where the reference meaning differs between the two.
    StaleAnswerPossible,
    /// Answers told to the first request on a snapshot that inherited, at
    /// a path its source kept, in a step in which no body ran and the
    /// store was not probed.
    ToldFromWhatWasInherited,
    /// Requests that inherited from a source that itself inherited, whose
    /// first request had a path it took over still untold.
    UnfinishedSource,
    /// Of those, each whose source's own source was such a source too.
    ThreeUnfinishedGenerations,
    /// Requests that inherited, the first on their snapshot, whose demand
    /// leaves out a root of what the live demands on their source keep: a
    /// path those demands name that no path a fresh reference of the
    /// source answers for them reads, as a node or through a declarer. The
    /// new index keeps only part of what its source kept (task #12070).
    NarrowedFirstRequest,
    /// Of those, each on an edit of a source whose last such request had
    /// the same demand, where no request on the source was opened, told an
    /// answer, ended or had its demand replaced since: what the last one
    /// worked out, remembered on the source, can be taken.
    NarrowedAgainOnAnUnchangedSource,
    /// The same, where a request on the source was opened, told an answer,
    /// ended or had its demand replaced since.
    NarrowedAgainOnAChangedSource,
    /// Requests that inherited while the last `Turn` or `Wait` had
    /// returned that sections are running.
    SourceWithSectionInFlight,
    /// Requests the host ended while another live request was unanswered,
    /// which was later answered.
    EndThatMattered,
    /// Requests opened on a snapshot that inherited, all of whose earlier
    /// requests were ended before they were answered in full.
    PausedConfirmationResumed,
    /// Requests opened on inputs that had an index earlier and have none.
    IndexMadeAgain,
    /// A `Trim` that removed a result from the store (leaf ρ).
    Trimmed,
    /// Edits onto a snapshot that has an index, which inherits nothing.
    EditOntoIndexedSnapshot,
    /// First requests on a snapshot the host's value of which was edited
    /// from one that has no index then, so that it inherits nothing.
    EditedFromNoIndex,
    BudgetEndBesideLiveRequest,
    /// A request opened at a priority above that of another live one.
    OpenedAboveAnother,
    /// A request its time budget ended while another was live.
    TimeEndBesideLiveRequest,
    /// Turns that left a request with a time budget live, more ticks than
    /// its limit having passed in all, those while it was owed nothing
    /// among them, but not of those while it was owed an answer.
    LiveThoughTheClockPassedItsLimit,
    /// A `Wait` that returned for a wake with a section still running.
    WokenWithASectionRunning,
    /// A request its budget ended in its own `Open`.
    BudgetEndInsideEvaluate,
    /// A request opened demanding a path another live request on its
    /// snapshot demands and was not yet told.
    OnePathSecondBeforeFirstAnswered,
    /// The same, where the other was already told it.
    OnePathSecondAfterFirstAnswered,
    /// Turns and runs that started no body, though a request that asked
    /// since the last turn, wait or run needs, at a place no earlier live
    /// request needs, a box an earlier live request needs and no step could
    /// yet have filed: only a wait, a run or a drain delivers a section,
    /// and a box's run files only after its section is delivered, so that
    /// request's lookup joined the run in flight.
    RunInFlightJoined,
    /// `Open`s that inherited, whose demand needs no box of a side their
    /// edit gave a box their source's live demands needed, a side no
    /// demand of the session needs: a box a careless core would make, P7
    /// refutes.
    CarelessBoxPossible,
    /// Steps P8 judged whose bound is below the number of paths the new
    /// demand reaches downstream of an input the edit changed.
    BoundBelowDownstream,
    /// Steps P8 judged whose bound is zero: nothing done is judged there.
    BoundOfNothing,
    /// Answers that are a probe's log holding a read that depended on its
    /// view and one that did not.
    LogWithReadsThatDependedAndDidNot,
    /// Answers that are a probe's log, told in a step in which no body
    /// ran.
    LogToldWithNoBodyRun,
    /// Two requests on one snapshot told "cycle" at two paths, where the
    /// one opened first was told it at the path earlier in path order.
    RingEnteredAtTheEarlierPath,
    /// The same, where it was told it at the later one.
    RingEnteredAtTheLaterPath,
    /// Sessions R4 judged in which some kind's results were filed.
    ExactSession,
    /// Of those, each whose demands were held on two snapshots or more.
    ExactSessionOverTwoSnapshots,
    /// Sessions R4 judged with two requests, each with a path untold,
    /// live after a step that left sections running, the boxes fresh
    /// evaluations of each alone file outnumbering those the session filed.
    OneRunForTwoDemands,
    /// The same, with the two requests on different snapshots.
    OneRunForTwoDemandsOnTwoSnapshots,
    /// The same, where a fresh evaluation of one of the two alone starts a
    /// solve body and of the other none: one made the box under a trial.
    OneRunForTwoDemandsOneUnderATrial,
    /// Runs straight after an `Open` from idle that made an index that
    /// did not inherit, in which its request was told a path while no body
    /// of that path's kind started over the two steps.
    FoundAgainWithoutInheriting,
    /// Steps with a cause after which a body had been dropped.
    DroppedForACause,
    /// Of those, each after which a body was alive.
    DroppedForACauseOthersKept,
    /// Turns, waits and runs entered quiet, which R5 judged.
    QuietTurn,
    /// Of those, each that returned that sections are running.
    QuietTurnWithSectionsRunning,
    /// Sessions in which more bodies of a kind that may run together
    /// completed than results of it are filed.
    RanTogether,
    /// Sessions in which R1 found something filed that no fresh
    /// evaluation of a held demand files.
    ExcessCounted,
    /// Sessions in which more boxes of a side were made than stretches of
    /// need for it were opened (R6).
    BoxMadeTwiceInOneNeed,
    /// Steps R7 judged with the number 0 over which a cell body started.
    SolveNotRunAgain,
    /// Runs straight after an `Open` from idle that made an index that did
    /// not inherit, with a solve's result filed before it, whose request
    /// reached two nodes of one joining group of solves, over which one
    /// solve body started.
    SolveJoinedAtFailedRecords,
    /// `Open`s that inherited from a source that itself inherited, in
    /// sessions R4 judged.
    TickFromAnInheritingSource,
    /// Intermediate answers told (contract 9), recorded and never judged.
    IntermediateTold,
    /// Answers told whose `Core::reads` P9 compared with the reference's
    /// record of what their node read, which listed a read.
    ReadsCompared,
    /// Snapshots the host held at a session's end on which P9 checked
    /// `Core::readers` as the inverse of `Core::reads`, some read among
    /// them naming a path.
    ReadersChecked,
    /// `Trim` moves that removed a result, after which P10 recounted the
    /// store's size with the store still holding a result.
    StoreSizeRecounted,
    /// Pending answers told (contract 9): a run that met a transient
    /// fault failed outside the inputs.
    PendingTold,
    /// Final answers told to a request at a path it was told pending at
    /// since the path last entered its demand (contract 9, as ruled,
    /// esc-10574-4).
    FinalAfterPending,
    /// Last final results `Core::last_final` gave beside an answer told,
    /// which P11 judged.
    LastFinalGiven,
    /// Answers told intermediate beside which P11 judged what
    /// `Core::last_final` gave, if anything.
    LastFinalBesideAnIntermediate,
    /// Pending answers told beside which `Core::last_final` gave a last
    /// final result, which P11 judged.
    LastFinalBesideAPending,
}

impl Count {
    pub const ALL: [Count; 59] = [
        Count::Sessions,
        Count::StatesMerged,
        Count::Moves,
        Count::AnswersCompared,
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::NarrowedFirstRequest,
        Count::NarrowedAgainOnAnUnchangedSource,
        Count::NarrowedAgainOnAChangedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::IndexMadeAgain,
        Count::Trimmed,
        Count::EditOntoIndexedSnapshot,
        Count::EditedFromNoIndex,
        Count::BudgetEndBesideLiveRequest,
        Count::BudgetEndInsideEvaluate,
        Count::OpenedAboveAnother,
        Count::TimeEndBesideLiveRequest,
        Count::LiveThoughTheClockPassedItsLimit,
        Count::WokenWithASectionRunning,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundBelowDownstream,
        Count::BoundOfNothing,
        Count::LogWithReadsThatDependedAndDidNot,
        Count::LogToldWithNoBodyRun,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::OneRunForTwoDemandsOneUnderATrial,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::RanTogether,
        Count::ExcessCounted,
        Count::BoxMadeTwiceInOneNeed,
        Count::SolveNotRunAgain,
        Count::SolveJoinedAtFailedRecords,
        Count::IntermediateTold,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::StoreSizeRecounted,
        Count::PendingTold,
        Count::FinalAfterPending,
        Count::LastFinalGiven,
        Count::LastFinalBesideAnIntermediate,
        Count::LastFinalBesideAPending,
    ];
}

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Count::Sessions => "sessions",
            Count::StatesMerged => "states merged",
            Count::Moves => "moves",
            Count::AnswersCompared => "answers compared",
            Count::StaleAnswerPossible => "a stale answer was possible",
            Count::ToldFromWhatWasInherited => "told from what was inherited",
            Count::UnfinishedSource => "an unfinished source",
            Count::ThreeUnfinishedGenerations => "three unfinished generations",
            Count::NarrowedFirstRequest => {
                "a first request whose demand leaves out a root of what its source kept"
            }
            Count::NarrowedAgainOnAnUnchangedSource => {
                "a narrowed demand asked again on an edit of a source unchanged since"
            }
            Count::NarrowedAgainOnAChangedSource => {
                "a narrowed demand asked again on an edit of a source changed since"
            }
            Count::SourceWithSectionInFlight => "a source with a section in flight",
            Count::EndThatMattered => "an end that mattered",
            Count::PausedConfirmationResumed => "a paused confirmation resumed",
            Count::IndexMadeAgain => "an index dropped and made again",
            Count::Trimmed => "a trim that removed a result",
            Count::EditOntoIndexedSnapshot => "an edit onto a snapshot that has an index",
            Count::EditedFromNoIndex => "a first request on an edit of a snapshot with no index",
            Count::BudgetEndBesideLiveRequest => "a budget end beside a live request",
            Count::BudgetEndInsideEvaluate => "a budget end inside evaluate",
            Count::OpenedAboveAnother => {
                "a request opened at a priority above another live request's"
            }
            Count::TimeEndBesideLiveRequest => "a time budget's end beside a live request",
            Count::LiveThoughTheClockPassedItsLimit => {
                "a request with a time budget left live, the clock past its limit while it was \
                 owed nothing"
            }
            Count::WokenWithASectionRunning => "a wait a wake returned, a section still running",
            Count::OnePathSecondBeforeFirstAnswered => {
                "one path, two requests, the second opened before the first was answered"
            }
            Count::OnePathSecondAfterFirstAnswered => {
                "one path, two requests, the second opened after"
            }
            Count::RunInFlightJoined => "a run in flight joined",
            Count::CarelessBoxPossible => "for P7, a box a careless core would make",
            Count::BoundBelowDownstream => {
                "for P8, a bound below the paths downstream of a changed input"
            }
            Count::BoundOfNothing => "for P8, a bound of zero",
            Count::LogWithReadsThatDependedAndDidNot => {
                "a log told with a read that depended and one that did not"
            }
            Count::LogToldWithNoBodyRun => "a log told in a move in which no body ran",
            Count::RingEnteredAtTheEarlierPath => {
                "a ring told \"cycle\" to two requests, the first opened told it at the earlier \
                 path"
            }
            Count::RingEnteredAtTheLaterPath => {
                "a ring told \"cycle\" to two requests, the first opened told it at the later path"
            }
            Count::ExactSession => "for R4, an exact session",
            Count::ExactSessionOverTwoSnapshots => "for R4, an exact session over two snapshots",
            Count::OneRunForTwoDemands => "one run for two demands",
            Count::OneRunForTwoDemandsOnTwoSnapshots => "one run for two demands on two snapshots",
            Count::OneRunForTwoDemandsOneUnderATrial => {
                "one run for two demands, one under a trial"
            }
            Count::FoundAgainWithoutInheriting => "a filed result found again without inheriting",
            Count::DroppedForACause => "a run dropped for a cause",
            Count::DroppedForACauseOthersKept => "a run dropped for a cause while another was kept",
            Count::QuietTurn => "for R5, a turn entered quiet",
            Count::QuietTurnWithSectionsRunning => {
                "for R5, a turn entered quiet with sections running"
            }
            Count::RanTogether => "ran together",
            Count::ExcessCounted => "for R1, an excess counted",
            Count::BoxMadeTwiceInOneNeed => "for R6, a box made twice in one stretch of need",
            Count::SolveNotRunAgain => "for R7, a solve not run again beside a cell that ran",
            Count::SolveJoinedAtFailedRecords => "a solve joined at records none of which applied",
            Count::IntermediateTold => "an intermediate answer told",
            Count::TickFromAnInheritingSource => "for R4, a tick whose source itself inherited",
            Count::ReadsCompared => "for P9, an answer's reads compared",
            Count::ReadersChecked => "for P9, readers checked as the inverse of reads",
            Count::StoreSizeRecounted => {
                "for P10, the store's size recounted after a trim that removed a result"
            }
            Count::PendingTold => "a pending answer told",
            Count::FinalAfterPending => "a final told after a pending at one path",
            Count::LastFinalGiven => "for P11, a last final result given and judged",
            Count::LastFinalBesideAnIntermediate => {
                "for P11, a last final result judged beside an intermediate answer"
            }
            Count::LastFinalBesideAPending => {
                "for P11, a last final result given beside a pending answer"
            }
        })
    }
}

/// What a step P8 judged is measured by, and asserted on nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Measure {
    IndexEntriesTouched,
    StoreLookups,
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Measure::IndexEntriesTouched => "index entries touched",
            Measure::StoreLookups => "store lookups",
        })
    }
}

/// The most a measure reached on a step P8 judged, that step's bound,
/// and the first session that reached it, in words.
#[derive(Debug)]
struct Most {
    measured: u64,
    bound: u64,
    session: Vec<String>,
}

/// How often a rule of the run checks was judged, and how often it found
/// a fault: only where the family does not assert it, since a fault of an
/// asserted rule ends the walk.
#[derive(Debug, Default, Clone, Copy)]
struct Judged {
    judged: u64,
    failed: u64,
}

/// The counts of a walk, the most each measure reached, how each rule of
/// the run checks fared, and the most boxes of one side made past its
/// stretches of need (R6), with the first session that reached it.
#[derive(Debug, Default)]
pub struct Reached {
    counts: BTreeMap<Count, u64>,
    most: BTreeMap<Measure, Most>,
    rules: BTreeMap<Rule, Judged>,
    /// For each rule counted and not asserted, the first fault it found
    /// and the session, in words, in which it found it.
    first_counted: BTreeMap<Rule, (String, Vec<String>)>,
    boxes_past_need: Option<(i64, Vec<String>)>,
}

impl Reached {
    pub fn add(&mut self, count: Count, by: u64) {
        *self.counts.entry(count).or_default() += by;
    }

    pub fn add_if(&mut self, count: Count, reached: bool) {
        self.add(count, u64::from(reached));
    }

    pub fn of(&self, count: Count) -> u64 {
        self.counts.get(&count).copied().unwrap_or(0)
    }

    /// Each count that is zero.
    pub fn unreached(&self) -> Vec<Count> {
        let all = Count::ALL.into_iter();
        all.filter(|count| self.of(*count) == 0).collect()
    }

    /// How often `rule` was judged.
    pub fn times_judged(&self, rule: Rule) -> u64 {
        self.rules.get(&rule).map_or(0, |judged| judged.judged)
    }

    /// How often `rule` found a fault where it is counted.
    pub fn failed(&self, rule: Rule) -> u64 {
        self.rules.get(&rule).map_or(0, |judged| judged.failed)
    }

    /// Notes that `rule` was judged, and whether it found a fault.
    pub fn judged(&mut self, rule: Rule, failed: bool) {
        let judged = self.rules.entry(rule).or_default();
        judged.judged += 1;
        judged.failed += u64::from(failed);
    }

    /// Notes `fault`, found by `rule` where it is counted and not
    /// asserted, at the last step of the session `session` gives in
    /// words, where it is the rule's first.
    pub fn counted_fault(
        &mut self,
        rule: Rule,
        fault: impl FnOnce() -> String,
        session: impl FnOnce() -> Vec<String>,
    ) {
        self.first_counted
            .entry(rule)
            .or_insert_with(|| (fault(), session()));
    }

    /// Notes that a session, which `session` gives in words, made `past`
    /// more boxes of one side than stretches of need for it were opened,
    /// where that is more than any session before.
    pub fn boxes_past_need(&mut self, past: i64, session: impl FnOnce() -> Vec<String>) {
        if self
            .boxes_past_need
            .as_ref()
            .is_none_or(|(most, _)| past > *most)
        {
            self.boxes_past_need = Some((past, session()));
        }
    }

    /// Notes that a step P8 judged, of bound `bound`, in the session
    /// `session` gives in words, measured `measured`, where that is more
    /// than any step before.
    pub fn measured(
        &mut self,
        measure: Measure,
        measured: u64,
        bound: u64,
        session: impl FnOnce() -> Vec<String>,
    ) {
        let most = self.most.get(&measure).map_or(0, |most| most.measured);
        if measured > most {
            let session = session();
            let most = Most {
                measured,
                bound,
                session,
            };
            self.most.insert(measure, most);
        }
    }
}

impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts = Count::ALL.map(|count| format!("{count}: {}", self.of(count)));
        f.write_str(&counts.join(", "))?;
        for (measure, most) in &self.most {
            let Most {
                measured,
                bound,
                session,
            } = most;
            write!(
                f,
                "\nthe most {measure} on a step P8 judged: {measured}, beside a bound of \
                 {bound} paths, first in the session"
            )?;
            for (at, step) in session.iter().enumerate() {
                write!(f, "\n  {}. {step}", at + 1)?;
            }
        }
        if !self.rules.is_empty() {
            let rules = Rule::ALL.map(|rule| {
                let Judged { judged, failed } = self.rules.get(&rule).copied().unwrap_or_default();
                format!("{rule:?} judged {judged}, failed {failed}")
            });
            write!(f, "\nthe run checks: {}", rules.join("; "))?;
        }
        for (rule, (fault, session)) in &self.first_counted {
            write!(f, "\n{rule:?}, counted, first failed in the session")?;
            for (at, step) in session.iter().enumerate() {
                write!(f, "\n  {}. {step}", at + 1)?;
            }
            write!(f, "\n  at step {}, {fault}", session.len())?;
        }
        if let Some((past, session)) = &self.boxes_past_need {
            write!(
                f,
                "\nthe most boxes of one side made past the stretches of need opened for it \
                 (R6): {past}, first in the session"
            )?;
            for (at, step) in session.iter().enumerate() {
                write!(f, "\n  {}. {step}", at + 1)?;
            }
        }
        Ok(())
    }
}

/// A snapshot whose index inherited, as the census follows it.
struct Inheritance {
    from: SnapshotNo,
    /// The request that inherited, the first on the snapshot.
    first: RequestNo,
    /// What the new index took over: what a fresh reference of the source
    /// answers for the paths the live requests there demanded at the
    /// inheritance and the source had an entry at, told there or taken
    /// over in its turn.
    kept: BTreeSet<ModelPath>,
    /// The paths told on the source by then.
    told_on_source: BTreeSet<ModelPath>,
    /// How many unfinished sources in a row it inherited through.
    unfinished_generations: u64,
    /// Every request opened on the snapshot since, the first among them.
    requests: Vec<RequestNo>,
}

impl Inheritance {
    /// Whether the request that inherited still has a path it demands and
    /// took over untold.
    fn is_unfinished(&self, driver: &Driver) -> bool {
        let first = driver.request(self.first);
        let demanded = driver.family().paths(first.asks).iter();
        demanded
            .into_iter()
            .any(|path| self.kept.contains(path) && !first.told.contains(path))
    }
}

/// The demand of the last first request that inherited from a source and
/// left out a root of what it kept, which the core remembers on that
/// source with what it worked out (task #12070), and whether a request on
/// the source was opened, told an answer, ended or had its demand replaced
/// since.
struct Narrowed {
    demand: BTreeSet<ModelPath>,
    source_moved: bool,
}

/// One session's counting.
#[derive(Default)]
pub struct Census {
    told_on: BTreeMap<SnapshotNo, BTreeSet<ModelPath>>,
    inherited: BTreeMap<SnapshotNo, Inheritance>,
    /// By source, its last narrowed demand.
    narrowed: BTreeMap<SnapshotNo, Narrowed>,
    /// The requests ended, by the host or the core, before they were
    /// answered in full.
    ended_unanswered: BTreeSet<RequestNo>,
    /// For each end by the host that left another live request unanswered,
    /// those requests, until one of them is answered.
    ends_waiting: Vec<BTreeSet<RequestNo>>,
    /// Each request told "cycle", and where, by its snapshot.
    cycles_told: BTreeMap<SnapshotNo, Vec<(RequestNo, ModelPath)>>,
    /// The ticks that passed while each request with a time budget was
    /// live and owed nothing.
    idle_ticks: BTreeMap<RequestNo, u32>,
    join_evidence: JoinEvidence,
}

/// What a session's census follows to count a lookup joining a run in
/// flight.
#[derive(Default)]
struct JoinEvidence {
    /// The volume of each box a live request's demand needed, at any step.
    needed: BTreeSet<i64>,
    /// The volumes of the boxes a step may have filed: each needed by the
    /// last wait, run or drain.
    may_be_filed: BTreeSet<i64>,
    /// The requests opened, or whose demand was replaced, since the last
    /// turn, wait or run.
    asked_since_paced: BTreeSet<RequestNo>,
}

/// The boxes a live request's demand needs on its snapshot: the volume of
/// each, by the path that answers it.
struct Boxes {
    request: RequestNo,
    on: SnapshotNo,
    volumes: BTreeMap<ModelPath, i64>,
}

impl JoinEvidence {
    /// Whether, of `boxes`, a request that asked since the last turn, wait
    /// or run needs, at a place no earlier one needs, a box an earlier one
    /// needs that no step could yet have filed.
    fn met_by_one_that_asked(&self, boxes: &[Boxes]) -> bool {
        let (asked, earlier): (Vec<&Boxes>, Vec<&Boxes>) = boxes
            .iter()
            .partition(|of| self.asked_since_paced.contains(&of.request));
        let in_flight = |volume: &i64| {
            let mut needed_earlier = earlier.iter().flat_map(|of| of.volumes.values());
            needed_earlier.any(|earlier| earlier == volume) && !self.may_be_filed.contains(volume)
        };
        let a_new_place = |on: SnapshotNo, path: &ModelPath| {
            let mut earlier = earlier.iter();
            !earlier.any(|of| of.on == on && of.volumes.contains_key(path))
        };
        asked.iter().any(|of| {
            let mut each = of.volumes.iter();
            each.any(|(path, volume)| in_flight(volume) && a_new_place(of.on, path))
        })
    }

    /// Follows `step`, which opened `opened`, the boxes of the requests live
    /// in it being `boxes`: what was asked since the last turn, wait or
    /// run, and what may be filed.
    fn after(&mut self, step: Step, opened: Option<Opened>, boxes: &[Boxes]) {
        let volumes = boxes.iter().flat_map(|of| of.volumes.values());
        self.needed.extend(volumes);
        match step {
            Step::Move(Move::Open { .. }) | Step::Probe(_) => {
                let request = opened.map(|opened| opened.request);
                self.asked_since_paced.extend(request);
            }
            Step::Move(Move::Replace { request, .. }) => {
                self.asked_since_paced.insert(request);
            }
            _ => {}
        }
        if step.delivers_sections() {
            self.may_be_filed.extend(&self.needed);
        }
        if step.turns() {
            self.asked_since_paced.clear();
        }
    }
}

impl Census {
    /// Counts what `played`, made on `driver`, reached. The closing
    /// probe's requests count only by what they are told.
    pub fn count(
        &mut self,
        played: &Played,
        driver: &Driver,
        meaning: &mut Meaning,
        reached: &mut Reached,
    ) {
        let mut counting = Counting {
            census: self,
            played,
            driver,
            meaning,
            reached,
        };
        counting.joined_a_run_in_flight();
        if let (Step::Move(Move::Open { on, .. }), Some(opened)) = (played.step, played.opened) {
            counting.opened(on, opened);
            counting.opened_above(opened.request);
        }
        counting.clock_passed();
        let woken = played.woken.is_some_and(|running| running > 0);
        counting
            .reached
            .add_if(Count::WokenWithASectionRunning, woken);
        for (at, told) in played.told.iter().enumerate() {
            match told {
                Told::Answered {
                    request,
                    path,
                    seen,
                    reads,
                } => {
                    counting.answered(*request, path, seen);
                    counting.after_a_pending(at, *request, path, seen);
                    let compared = reads.as_ref().is_some_and(|reads| !reads.is_empty());
                    counting.reached.add_if(Count::ReadsCompared, compared);
                }
                Told::Ended { request, error } => counting.ended_by_core(at, *request, error),
                Told::Shown { .. } => counting.reached.add_if(Count::IntermediateTold, true),
            }
        }
        if let Step::Move(Move::End { request }) = played.step {
            counting.ended_by_host(request);
        }
        counting.sources_moved();
        let trimmed = played.after.trimmed > played.before.trimmed;
        let trim = matches!(played.step, Step::Move(Move::Trim));
        counting.reached.add_if(Count::Trimmed, trim && trimmed);
        counting.ends_answered();
    }
}

/// One step's record, counted into a session's census and a walk's counts.
struct Counting<'a, 'f> {
    census: &'a mut Census,
    played: &'a Played,
    driver: &'a Driver<'f>,
    meaning: &'a mut Meaning,
    reached: &'a mut Reached,
}

impl Counting<'_, '_> {
    /// Counts a turn or a run that started no body, though a request that
    /// asked since the last turn, wait or run needs a box only a run in
    /// flight can give it yet; then follows the step.
    fn joined_a_run_in_flight(&mut self) {
        let played = self.played;
        let boxes = self.live_boxes();
        let paced = played.step.turns_before_delivering();
        let no_body_ran = played.before.work.runs() == played.after.work.runs();
        let evidence = &mut self.census.join_evidence;
        let joined = paced && no_body_ran && evidence.met_by_one_that_asked(&boxes);
        self.reached.add_if(Count::RunInFlightJoined, joined);
        evidence.after(played.step, played.opened, &boxes);
    }

    /// The boxes of each request live in the step, as a fresh reference of
    /// its snapshot makes them for its demand.
    fn live_boxes(&mut self) -> Vec<Boxes> {
        let (driver, family) = (self.driver, self.driver.family());
        let live = self.played.live.iter();
        live.map(|live| Boxes {
            request: live.request,
            on: live.on,
            volumes: (self.meaning)
                .boxes_for(driver.inputs(live.on), family.paths(live.asks))
                .clone(),
        })
        .collect()
    }

    /// Counts the request `opened` by an `Open` on `on`.
    fn opened(&mut self, on: On, opened: Opened) {
        let edited = matches!(on, On::Edited { .. });
        let onto_an_index = edited && opened.index == Index::Open;
        let driver = self.driver;
        let from_no_index = opened
            .edited_from
            .is_some_and(|from| opened.index != Index::Open && driver.index(from) != Index::Open);
        let reached = &mut *self.reached;
        reached.add_if(Count::IndexMadeAgain, opened.index == Index::Dropped);
        reached.add_if(Count::EditOntoIndexedSnapshot, onto_an_index);
        reached.add_if(Count::EditedFromNoIndex, from_no_index);
        self.one_path_two_requests(opened);
        match opened.inherited_from {
            Some(from) => self.inherit(opened, from),
            None if opened.index != Index::Open => {
                self.census.inherited.remove(&opened.on);
            }
            None => self.opened_beside(opened),
        }
    }

    /// Counts `request`, just opened, at a priority above another live
    /// one's.
    fn opened_above(&mut self, request: RequestNo) {
        let priority = self.driver.request(request).priority;
        let mut others = self.played.live.iter();
        let above = others.any(|live| live.request != request && live.priority < priority);
        self.reached.add_if(Count::OpenedAboveAnother, above);
    }

    /// Follows the ticks that pass while a request with a time budget is
    /// owed nothing, and counts each such request a turn leaves live past
    /// its limit by them.
    fn clock_passed(&mut self) {
        let (played, family) = (self.played, self.driver.family());
        for live in &played.live {
            let Allowed::Ticks(limit) = live.budget else {
                continue;
            };
            let idle = self.census.idle_ticks.entry(live.request).or_default();
            if played.step == Step::Move(Move::Tick) && !live.is_owed(family) {
                *idle += 1;
            }
            let left_live = !played.ended_before(played.told.len(), live.request);
            let passed = live.waited <= limit && live.waited + *idle > limit;
            self.reached.add_if(
                Count::LiveThoughTheClockPassedItsLimit,
                played.step.turns() && left_live && passed,
            );
        }
    }

    /// Counts a request `opened` demanding a path another live request on
    /// its snapshot demands, told it or not.
    fn one_path_two_requests(&mut self, opened: Opened) {
        let family = self.driver.family();
        let demanded = family.paths(self.driver.request(opened.request).asks);
        let others = self
            .played
            .live
            .iter()
            .filter(|live| live.request != opened.request && live.on == opened.on);
        let (mut before, mut after) = (false, false);
        for other in others {
            let shared = family
                .paths(other.asks)
                .iter()
                .filter(|path| demanded.contains(path));
            for path in shared {
                match other.told.contains(path) {
                    true => after = true,
                    false => before = true,
                }
            }
        }
        self.reached
            .add_if(Count::OnePathSecondBeforeFirstAnswered, before);
        self.reached
            .add_if(Count::OnePathSecondAfterFirstAnswered, after);
    }

    /// Follows the snapshot `opened` is on, whose new index inherits from
    /// `from`.
    fn inherit(&mut self, opened: Opened, from: SnapshotNo) {
        let (driver, family) = (self.driver, self.driver.family());
        let source = self.census.inherited.get(&from);
        let told_there = self.census.told_on.get(&from);
        let has_an_entry = |path: &&ModelPath| {
            let told = told_there.is_some_and(|told| told.contains(*path));
            told || source.is_some_and(|source| source.kept.contains(*path))
        };
        let on_source = self.played.live.iter().filter(|live| live.on == from);
        let demanded: BTreeSet<&ModelPath> =
            on_source.flat_map(|live| family.paths(live.asks)).collect();
        let with_an_entry = || demanded.iter().copied().filter(has_an_entry);
        let kept = (self.meaning)
            .answered_for(driver.inputs(from), with_an_entry())
            .clone();
        let read = (self.meaning).read_by_answered(driver.inputs(from), with_an_entry());
        let mut roots = demanded.iter().filter(|path| !read.contains(**path));
        let asks = family.paths(driver.request(opened.request).asks);
        let narrowed = roots.any(|root| !asks.contains(root));
        let unfinished_generations = match source {
            Some(source) if source.is_unfinished(driver) => source.unfinished_generations + 1,
            _ => 0,
        };
        let reached = &mut *self.reached;
        reached.add_if(Count::UnfinishedSource, unfinished_generations >= 1);
        reached.add_if(
            Count::ThreeUnfinishedGenerations,
            unfinished_generations >= 2,
        );
        reached.add_if(Count::SourceWithSectionInFlight, driver.sections_may_run());
        let told_on_source = self.census.told_on.get(&from).cloned();
        let inheritance = Inheritance {
            from,
            first: opened.request,
            kept,
            told_on_source: told_on_source.unwrap_or_default(),
            unfinished_generations,
            requests: vec![opened.request],
        };
        self.census.inherited.insert(opened.on, inheritance);
        self.narrowed(from, narrowed, asks.iter().cloned().collect());
    }

    /// Counts the first request that inherited from `from` with the demand
    /// `demand`, where it is `narrowed`, leaving out a root of what the
    /// source kept, and follows the last narrowed demand on the source. A
    /// demand that leaves out no root changes nothing the census follows:
    /// the core remembers nothing for it.
    fn narrowed(&mut self, from: SnapshotNo, narrowed: bool, demand: BTreeSet<ModelPath>) {
        if !narrowed {
            return;
        }
        let reached = &mut *self.reached;
        reached.add(Count::NarrowedFirstRequest, 1);
        let last = self.census.narrowed.get(&from);
        if let Some(last) = last.filter(|last| last.demand == demand) {
            let moved = last.source_moved;
            reached.add_if(Count::NarrowedAgainOnAnUnchangedSource, !moved);
            reached.add_if(Count::NarrowedAgainOnAChangedSource, moved);
        }
        let source_moved = false;
        let narrowed = Narrowed {
            demand,
            source_moved,
        };
        self.census.narrowed.insert(from, narrowed);
    }

    /// Notes each source of a narrowed demand on which the step opened a
    /// request, told one an answer, ended one or replaced one's demand.
    fn sources_moved(&mut self) {
        let driver = self.driver;
        let on = |request: RequestNo| driver.request(request).on;
        let mut moved: BTreeSet<SnapshotNo> = BTreeSet::new();
        moved.extend(self.played.opened.map(|opened| opened.on));
        for told in &self.played.told {
            match told {
                Told::Answered { request, .. } | Told::Ended { request, .. } => {
                    moved.insert(on(*request));
                }
                Told::Shown { .. } => {}
            }
        }
        if let Step::Move(Move::End { request } | Move::Replace { request, .. }) = self.played.step
        {
            moved.insert(on(request));
        }
        for (source, narrowed) in &mut self.census.narrowed {
            narrowed.source_moved |= moved.contains(source);
        }
    }

    /// Counts a request `opened` beside earlier ones on a snapshot whose
    /// index inherited.
    fn opened_beside(&mut self, opened: Opened) {
        let census = &mut *self.census;
        let Some(inheritance) = census.inherited.get_mut(&opened.on) else {
            return;
        };
        let earlier = inheritance.requests.iter();
        let resumed = earlier
            .into_iter()
            .all(|request| census.ended_unanswered.contains(request));
        self.reached
            .add_if(Count::PausedConfirmationResumed, resumed);
        inheritance.requests.push(opened.request);
    }

    /// Counts the answer `seen` told to `request` at `path`.
    fn answered(&mut self, request: RequestNo, path: &Path, seen: &Seen) {
        self.reached.add(Count::AnswersCompared, 1);
        let (played, driver) = (self.played, self.driver);
        let Some(live) = played.live(request) else {
            return;
        };
        let Some(model) = driver.family().demanded(live.asks, path) else {
            return;
        };
        match seen {
            Seen::Log(log) => self.told_a_log(log),
            Seen::Failure(Failure::Cycle) => self.told_a_cycle(live.on, request, model),
            _ => {}
        }
        let told_on = self.census.told_on.entry(live.on).or_default();
        told_on.insert(model.clone());
        let Some(inheritance) = self.census.inherited.get(&live.on) else {
            return;
        };
        let told_on_source = inheritance.told_on_source.contains(model);
        let source = self.meaning.answer(driver.inputs(inheritance.from), model);
        let differs = source != self.meaning.answer(driver.inputs(live.on), model);
        let (before, after) = (&played.before.work, &played.after.work);
        let no_work = before.runs() == after.runs() && before.lookups == after.lookups;
        let took_over = inheritance.first == request && inheritance.kept.contains(model);
        let reached = &mut *self.reached;
        reached.add_if(Count::StaleAnswerPossible, told_on_source && differs);
        reached.add_if(Count::ToldFromWhatWasInherited, took_over && no_work);
    }

    /// Counts a pending answer `seen`, told to `request` at `path` as the
    /// `at`th thing the step showed, and a final told there after a
    /// pending since the path last entered its demand.
    fn after_a_pending(&mut self, at: usize, request: RequestNo, path: &Path, seen: &Seen) {
        let played = self.played;
        let Some(live) = played.live(request) else {
            return;
        };
        let Some(model) = self.driver.family().demanded(live.asks, path) else {
            return;
        };
        let pending = matches!(seen, Seen::Pending(_));
        let in_step = played.seen_before(at, request, path).into_iter();
        let mut before = in_step.map(|seen| matches!(seen, Seen::Pending(_)));
        let after_a_pending = live.pending.contains(model) || before.any(|pending| pending);
        self.reached.add_if(Count::PendingTold, pending);
        self.reached
            .add_if(Count::FinalAfterPending, !pending && after_a_pending);
    }

    /// Counts a probe's `log` told in the step.
    fn told_a_log(&mut self, log: &Log) {
        let mut reads = log.0.iter().flatten();
        let depended = reads.clone().any(|saw| saw.depended);
        let both = depended && reads.any(|saw| !saw.depended);
        let played = self.played;
        let no_body_ran = played.before.work.runs() == played.after.work.runs();
        let reached = &mut *self.reached;
        reached.add_if(Count::LogWithReadsThatDependedAndDidNot, both);
        reached.add_if(Count::LogToldWithNoBodyRun, no_body_ran);
    }

    /// Counts "cycle" told to `request` on `on` at `path`, beside each
    /// other request on `on` told it at another path.
    fn told_a_cycle(&mut self, on: SnapshotNo, request: RequestNo, path: &ModelPath) {
        let told = self.census.cycles_told.entry(on).or_default();
        for (other, at) in told.iter() {
            if *other == request || at == path {
                continue;
            }
            let first_at = match *other < request {
                true => at,
                false => path,
            };
            let earlier = first_at == at.min(path);
            self.reached
                .add_if(Count::RingEnteredAtTheEarlierPath, earlier);
            self.reached
                .add_if(Count::RingEnteredAtTheLaterPath, !earlier);
        }
        told.push((request, path.clone()));
    }

    /// Counts the core's end of `request` with `error`, the `at`th thing
    /// the step showed.
    fn ended_by_core(&mut self, at: usize, request: RequestNo, error: &RequestError) {
        let played = self.played;
        let others = played.live.iter().filter(|live| live.request != request);
        let beside = others
            .into_iter()
            .any(|live| !played.ended_before(at, live.request));
        let opened_here = played
            .opened
            .is_some_and(|opened| opened.request == request);
        let by_time = matches!(error, RequestError::TimeBudgetExhausted { .. });
        let reached = &mut *self.reached;
        reached.add_if(Count::BudgetEndBesideLiveRequest, beside && !by_time);
        reached.add_if(Count::TimeEndBesideLiveRequest, beside && by_time);
        reached.add_if(Count::BudgetEndInsideEvaluate, opened_here);
        if !self.driver.answered_in_full(request) {
            self.census.ended_unanswered.insert(request);
        }
    }

    /// Notes the host's end of `request`, and the live requests it left
    /// unanswered.
    fn ended_by_host(&mut self, request: RequestNo) {
        let driver = self.driver;
        if !driver.answered_in_full(request) {
            self.census.ended_unanswered.insert(request);
        }
        let unanswered = driver
            .live()
            .filter(|live| !driver.answered_in_full(live.request));
        let waiting: BTreeSet<RequestNo> = unanswered.map(|live| live.request).collect();
        if !waiting.is_empty() {
            self.census.ends_waiting.push(waiting);
        }
    }

    /// Counts each end by the host one of whose waiting requests is now
    /// answered in full.
    fn ends_answered(&mut self) {
        let driver = self.driver;
        let ends_waiting = &mut self.census.ends_waiting;
        let waiting = ends_waiting.len();
        let answered = |requests: &BTreeSet<RequestNo>| {
            let mut each = requests.iter();
            each.any(|request| driver.answered_in_full(*request))
        };
        ends_waiting.retain(|requests| !answered(requests));
        let mattered = u64::try_from(waiting - ends_waiting.len()).expect("a count fits u64");
        self.reached.add(Count::EndThatMattered, mattered);
    }
}

mod tests {
    use super::Count;
    use crate::snapshot_function::families::a_measure_over_a_shape;
    use crate::snapshot_function::family::Family;
    use crate::snapshot_function::gate::a_measure_over_a_shape_as_requests;
    use crate::snapshot_function::gate_walk::{FIRST, open};
    use crate::snapshot_function::moves::{Alphabet, Move, On, RequestNo};
    use crate::snapshot_function::sessions::{Merging, Walk, walk};

    /// The runs in flight joined in the session `open [m]; paced; open [m]
    /// on second; last` of the measure family, closing probe included;
    /// `second` is what the second request is on, by the family.
    fn joins_in(paced: Move, second: impl FnOnce(&Family) -> On, last: Move) -> u64 {
        let family = a_measure_over_a_shape();
        let m = family.demand_labelled("[m]");
        let setup = vec![
            open(On::Held(FIRST), m),
            paced,
            open(second(&family), m),
            last,
        ];
        let walk_of = Walk {
            alphabet: Alphabet::chain(&family),
            family,
            setup,
            longest: 0,
            merging: Merging::States,
        };
        joins_counted(&walk_of)
    }

    /// The runs in flight joined in the session `moves`, made of the
    /// family's, of the measure requests walk, closing probe included.
    fn joins_in_the_requests_walk(moves: impl FnOnce(&Family) -> Vec<Move>) -> u64 {
        let requests = a_measure_over_a_shape_as_requests().walk;
        let setup = moves(&requests.family);
        joins_counted(&Walk {
            setup,
            longest: 0,
            ..requests
        })
    }

    fn joins_counted(walk_of: &Walk) -> u64 {
        let reached = walk(walk_of).unwrap_or_else(|mismatch| panic!("{mismatch}"));
        reached.of(Count::RunInFlightJoined)
    }

    /// The first snapshot edited by the family's edit under `label`.
    fn edited_by(label: &'static str) -> impl FnOnce(&Family) -> On {
        move |family| On::Edited {
            from: FIRST,
            edit: family.edit_labelled(label),
        }
    }

    fn the_first(_: &Family) -> On {
        On::Held(FIRST)
    }

    #[test]
    fn a_turn_that_starts_no_body_for_a_box_another_request_s_turn_left_running_is_a_join() {
        assert_eq!(joins_in(Move::Turn, edited_by("u := 1"), Move::Turn), 1);
    }

    #[test]
    fn a_run_steps_the_lookup_before_it_delivers_the_section_so_it_joins_too() {
        assert_eq!(joins_in(Move::Turn, edited_by("u := 1"), Move::Run), 1);
    }

    #[test]
    fn a_wait_delivers_the_section_before_its_turn_so_it_is_not_counted() {
        assert_eq!(joins_in(Move::Turn, edited_by("u := 1"), Move::Wait), 0);
    }

    #[test]
    fn a_box_a_run_already_filed_is_found_not_joined() {
        assert_eq!(joins_in(Move::Run, edited_by("u := 1"), Move::Turn), 0);
    }

    #[test]
    fn a_second_request_at_the_first_s_own_node_has_no_lookup_to_join() {
        assert_eq!(joins_in(Move::Turn, the_first, Move::Turn), 0);
    }

    #[test]
    fn a_box_of_another_side_runs_a_body_of_its_own() {
        assert_eq!(joins_in(Move::Turn, edited_by("side := 2"), Move::Turn), 0);
    }

    /// The second request asks for nothing and is given a turn; its demand
    /// replaced by [m] asks again, after that turn, so the next turn's
    /// lookup of s meets the run the first turn left running.
    #[test]
    fn a_demand_replaced_after_a_turn_asks_again_and_its_lookup_joins() {
        let joins = joins_in_the_requests_walk(|family| {
            let (m, nothing) = (family.demand_labelled("[m]"), family.demand_labelled("[]"));
            let replaced = Move::Replace {
                request: RequestNo(1),
                demand: m,
            };
            vec![
                open(On::Held(FIRST), m),
                Move::Turn,
                open(edited_by("u := 1")(family), nothing),
                Move::Turn,
                replaced,
                Move::Turn,
            ]
        });
        assert_eq!(joins, 1);
    }
}
