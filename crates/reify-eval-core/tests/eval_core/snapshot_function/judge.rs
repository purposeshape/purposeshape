//! The checks over the record of each step: P1, right
//! answers at every publication (P2 follows from it), a pending answer
//! recorded and never compared; P3, told what is demanded, once, but for
//! a final told after a pending (contract 9, as ruled, esc-10574-4), and
//! owed nothing at rest; P4, no request ended but by
//! its own budget; P5, the debug mode agrees. The closing probe's steps are
//! judged alike (P6). P0, the same moves showing the same events when
//! replayed, compares two records of one move. P9, what an answer read:
//! what `Core::reads` gave beside each answer told agrees with the
//! reference's record of what its node read, and, once a session ends,
//! `Core::readers` is the inverse of `Core::reads` on each snapshot the
//! host holds, over the paths told there and what they read. P10, the
//! store's size is a recount: after each trim and at a session's end,
//! `Core::store_size` equals the size a core built on every result of the
//! store reports, and is 0 exactly where the store holds nothing. P11, the
//! last final result of a path: beside each answer told, `Core::last_final`
//! at its path gives none, or the reference meaning of that path on a
//! snapshot of the session that has had an index, never an intermediate
//! outcome. P12, a wake: a wait that takes one delivers no section, so as
//! many run after it as ran before and it started. P3 also holds a request told pending at a path it still
//! demands to be told the final in the step in which another request on
//! its snapshot is (contract 9, as ruled, esc-10574-4). A failure is
//! a `Mismatch`, which reads without the code; the faults the work checks
//! find (`work`) and the run checks find (`runs`) are among its faults.

use std::fmt;

use reify_eval_core::{Answer, Builder, KindId, Path, Read, RequestError, Turn};

use super::driver::{Driver, Live, Played, Shown, Told};
use super::family::{Asks, Family, Rule, SnapshotNo, shown};
use super::meaning::Meaning;
use super::moves::{Allowed, RequestNo, Step, in_words};
use super::released::Breached;
use crate::sequences::answer_reads::{NotInverse, readers_against_reads};
use crate::sequences::seen::Seen;
use crate::ticking::lasting;
use crate::toy;

/// The property a fault breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// P0.
    SameEvents,
    /// P1.
    RightAnswers,
    /// P3.
    ToldOnce,
    /// P4.
    OwnBudget,
    /// P5.
    DebugModeAgrees,
    /// P7.
    NoBoxForALeftReader,
    /// P8.
    WorkFollowsTheChange,
    /// P9.
    WhatAnAnswerRead,
    /// P10.
    StoreSizeRecounted,
    /// P11.
    LastFinal,
    /// P12.
    AWakeDeliversNothing,
    /// Nothing read changed, nothing done.
    NothingChangedNothingDone,
    /// A rule of the run checks.
    Runs(Rule),
    /// A rule of T10 (`released`).
    ReleasedOnce,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::SameEvents => "P0, the same moves, the same events: a replay showed otherwise",
            Check::RightAnswers => {
                "P1, right answers at every publication: an answer differs from the reference \
                 meaning"
            }
            Check::ToldOnce => "P3, told what is demanded, once: a request is told otherwise",
            Check::OwnBudget => "P4, no request ended but by its own budget: a request is not",
            Check::DebugModeAgrees => "P5, the debug mode agrees: it disagrees",
            Check::NoBoxForALeftReader => {
                "P7, no box for a reader that left: a box no demand of the session needs was made"
            }
            Check::WorkFollowsTheChange => {
                "P8, work follows the change, for a finished parent: more paths were resolved \
                 than the change accounts for"
            }
            Check::WhatAnAnswerRead => {
                "P9, what an answer read: the core's reads differ from the reference's record \
                 of what its node read, or its readers are not their inverse"
            }
            Check::StoreSizeRecounted => {
                "P10, the store's size is a recount: the core's running total differs from what \
                 a core built on every result of its store reports, or is 0 for a store that \
                 holds something"
            }
            Check::LastFinal => {
                "P11, the last final result of a path: what the core gives as the last final \
                 result there is the reference meaning of that path on no snapshot of the \
                 session that has had an index"
            }
            Check::AWakeDeliversNothing => {
                "P12, a wait that takes a wake delivers no section: fewer sections run after it \
                 than before it and it started"
            }
            Check::NothingChangedNothingDone => {
                "nothing read changed, nothing done: work was done where nothing the demand \
                 reaches changed"
            }
            Check::Runs(Rule::R0) => {
                "R0, a fresh evaluation runs a body for each node the reference works out, one \
                 per computation: it does not"
            }
            Check::Runs(Rule::R1) => {
                "R1, nothing is filed that no fresh evaluation of a held demand files: something \
                 is"
            }
            Check::Runs(Rule::R2) => {
                "R2, every body that completes files a result of its own: one does not"
            }
            Check::Runs(Rule::R3) => {
                "R3, no run is lost while the host has taken no demand away: one is"
            }
            Check::Runs(Rule::R4) => {
                "R4, exactly the bodies fresh evaluations need, each once: the bodies differ"
            }
            Check::Runs(Rule::R5) => {
                "R5, nothing wanted, nothing done: work is done or kept where nothing is wanted"
            }
            Check::Runs(Rule::R6) => {
                "R6, a box is made once per stretch of need: one is made again within one"
            }
            Check::Runs(Rule::R7) => "R7, a solve runs as often as its family says: it does not",
            Check::ReleasedOnce => {
                "T10, what is held is released once, where it must be, and never used after: the \
                 toy kernel's record shows otherwise"
            }
        })
    }
}

/// What a step showed against what the checks require.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    Replayed {
        first: Box<Shown>,
        again: Box<Shown>,
    },
    Answer {
        request: RequestNo,
        on: SnapshotNo,
        path: String,
        told: Box<Seen>,
        meaning: Box<Seen>,
    },
    NotLive {
        request: RequestNo,
        path: String,
    },
    NotDemanded {
        request: RequestNo,
        path: String,
    },
    ToldAgain {
        request: RequestNo,
        path: String,
    },
    Owed {
        request: RequestNo,
        paths: Vec<String>,
    },
    AnsweredAfterItsEnd {
        request: RequestNo,
        path: String,
    },
    EndedNotLive {
        request: RequestNo,
    },
    EndedOtherwise {
        request: RequestNo,
        error: RequestError,
        budget: Allowed,
    },
    /// Ended for a time budget of `limit` ticks, having waited `waited` for
    /// an answer.
    EndedWithinTime {
        request: RequestNo,
        limit: u32,
        waited: u32,
    },
    /// Still live and owed an answer after a turn entered with more ticks
    /// waited than its budget of `limit`.
    OutlivedItsTime {
        request: RequestNo,
        limit: u32,
        waited: u32,
    },
    EndedWithinBudget {
        request: RequestNo,
        budget: u64,
        needed: u64,
    },
    NotEnded {
        request: RequestNo,
        budget: u64,
        needed: u64,
    },
    Disagreed {
        request: RequestNo,
        path: String,
        rederived: String,
    },
    UnneededBox {
        side: i64,
        needed_volumes: Vec<i64>,
    },
    PastTheBound {
        request: RequestNo,
        resolved: u64,
        unreached: Vec<String>,
        changed: Vec<String>,
        /// The paths the rule's stated exception may resolve
        /// (`meaning::Excusable::paths`).
        excused: u64,
    },
    WorkWhereNothingChanged {
        request: RequestNo,
        spent: toy::Work,
    },
    FreshUnlikeTheReference {
        on: SnapshotNo,
        asked: &'static str,
        kind: KindId,
        started: u64,
        filed: u64,
        worked_out: u64,
    },
    FiledPastFresh {
        kind: KindId,
        on_the_session_s_store: u64,
        on_an_empty_store: u64,
        /// The results of the kind cheap parts may file for nobody
        /// (`meaning::Excusable::filed_of`).
        excusable: u64,
    },
    CompletedWithoutFiling {
        kind: KindId,
        completed: u64,
        filed: u64,
    },
    /// The run log noted fewer completions of `kind`, `logged`, than the
    /// display runs of it the core counted run to their end, `ran_to_end`,
    /// and the bodies of it that failed outside the inputs,
    /// `failed_outside`, so it cannot give the body completions, or those
    /// that file.
    CompletionsPastTheLog {
        kind: KindId,
        logged: u64,
        ran_to_end: u64,
        failed_outside: u64,
    },
    RunLost {
        kind: KindId,
        started: u64,
        completed: u64,
        alive: u64,
        dropped: u64,
        /// Of the bodies dropped, those the core counts dropped for want
        /// of a demanded path.
        set_aside: u64,
        /// The most of those the reference allows
        /// (`meaning::Excusable::bodies_of`).
        excusable: u64,
    },
    /// R3's books, once every walk has ended with no demand taken away:
    /// the bodies of every kind counted that the core counts dropped for
    /// want of a demanded path, against the cheap parts it counts run twice
    /// and those it counts nobody came for.
    BooksOpen {
        set_aside: u64,
        run_twice: u64,
        nobody_came_for: u64,
    },
    NotTheBodiesNeeded {
        kind: KindId,
        started: u64,
        completed: u64,
        filed: u64,
        fresh: u64,
        /// The bodies started that the core counts dropped for want of a
        /// demanded path, left out of those started.
        set_aside: u64,
        /// The most of those the reference allows
        /// (`meaning::Excusable::bodies_of`).
        bodies: u64,
        /// The results cheap parts may file for nobody
        /// (`meaning::Excusable::filed_of`).
        excusable: u64,
    },
    WorkWhileQuiet(QuietWork),
    BoxMadeAgainInOneNeed {
        side: i64,
        made: u64,
        intervals: u64,
    },
    SolveRunsUnlikeSaid {
        edit: &'static str,
        said: u64,
        started: u64,
        /// Of the solve bodies started, those the core counts dropped for
        /// want of a demanded path.
        set_aside: u64,
    },
    Reads {
        request: RequestNo,
        on: SnapshotNo,
        path: String,
        told: Vec<Read>,
        recorded: Vec<Read>,
    },
    NotInverse {
        on: SnapshotNo,
        path: String,
        reader: String,
        listed: bool,
    },
    StoreSizeNotRecounted {
        size: u64,
        recounted: u64,
        results: usize,
    },
    NotToldTheFinal {
        request: RequestNo,
        path: String,
        told: RequestNo,
    },
    LastFinal {
        request: RequestNo,
        path: String,
        last: Box<Seen>,
        meanings: Vec<(SnapshotNo, Seen)>,
    },
    /// After a wait that took a wake, `left` sections run, where `running`
    /// ran before it and it started `started`.
    WokenWaitDelivered {
        running: usize,
        started: usize,
        left: usize,
    },
    NotReleasedOnce(Box<Breached>),
}

/// What a quiet core did (R5): kept a body alive, or worked over a turn.
#[derive(Debug, Clone, PartialEq)]
pub enum QuietWork {
    Alive {
        kind: KindId,
        alive: u64,
    },
    Spent {
        started: u64,
        displayed: u64,
        sections: u64,
        resolved: u64,
        lookups: u64,
    },
}

impl Fault {
    pub fn check(&self) -> Check {
        match self {
            Fault::Replayed { .. } => Check::SameEvents,
            Fault::Answer { .. } => Check::RightAnswers,
            Fault::NotLive { .. }
            | Fault::NotDemanded { .. }
            | Fault::ToldAgain { .. }
            | Fault::Owed { .. }
            | Fault::NotToldTheFinal { .. } => Check::ToldOnce,
            Fault::AnsweredAfterItsEnd { .. }
            | Fault::EndedNotLive { .. }
            | Fault::EndedOtherwise { .. }
            | Fault::EndedWithinBudget { .. }
            | Fault::NotEnded { .. }
            | Fault::EndedWithinTime { .. }
            | Fault::OutlivedItsTime { .. } => Check::OwnBudget,
            Fault::Disagreed { .. } => Check::DebugModeAgrees,
            Fault::UnneededBox { .. } => Check::NoBoxForALeftReader,
            Fault::PastTheBound { .. } => Check::WorkFollowsTheChange,
            Fault::WorkWhereNothingChanged { .. } => Check::NothingChangedNothingDone,
            Fault::FreshUnlikeTheReference { .. } => Check::Runs(Rule::R0),
            Fault::FiledPastFresh { .. } => Check::Runs(Rule::R1),
            Fault::CompletedWithoutFiling { .. } => Check::Runs(Rule::R2),
            Fault::CompletionsPastTheLog { .. } => Check::Runs(Rule::R2),
            Fault::RunLost { .. } => Check::Runs(Rule::R3),
            Fault::BooksOpen { .. } => Check::Runs(Rule::R3),
            Fault::NotTheBodiesNeeded { .. } => Check::Runs(Rule::R4),
            Fault::WorkWhileQuiet(_) => Check::Runs(Rule::R5),
            Fault::BoxMadeAgainInOneNeed { .. } => Check::Runs(Rule::R6),
            Fault::SolveRunsUnlikeSaid { .. } => Check::Runs(Rule::R7),
            Fault::Reads { .. } | Fault::NotInverse { .. } => Check::WhatAnAnswerRead,
            Fault::StoreSizeNotRecounted { .. } => Check::StoreSizeRecounted,
            Fault::LastFinal { .. } => Check::LastFinal,
            Fault::WokenWaitDelivered { .. } => Check::AWakeDeliversNothing,
            Fault::NotReleasedOnce(_) => Check::ReleasedOnce,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Replayed { first, again } => write!(
                f,
                "replayed as the start of a longer session, the step showed {again:?} where it \
                 first showed {first:?}"
            ),
            Fault::Answer {
                request,
                on,
                path,
                told,
                meaning,
            } => write!(
                f,
                "{request}, on {on}, is told {path} = {told:?} where the reference meaning of \
                 {on} there is {meaning:?}"
            ),
            Fault::NotLive { request, path } => {
                write!(
                    f,
                    "{request}, which is not live, is told an answer at {path}"
                )
            }
            Fault::NotDemanded { request, path } => {
                write!(
                    f,
                    "{request} is told an answer at {path}, which it does not demand"
                )
            }
            Fault::ToldAgain { request, path } => write!(
                f,
                "{request} is told {path} again, though the path has not left its demand since"
            ),
            Fault::Owed { request, paths } => write!(
                f,
                "the core is idle and {request} has not been told {}",
                paths.join(", ")
            ),
            Fault::AnsweredAfterItsEnd { request, path } => {
                write!(f, "{request} is told {path} after the core ended it")
            }
            Fault::EndedNotLive { request } => {
                write!(f, "the core ends {request}, which is not live")
            }
            Fault::EndedOtherwise {
                request,
                error,
                budget,
            } => write!(
                f,
                "the core ends {request} with {error:?}, where it has {budget}"
            ),
            Fault::EndedWithinTime {
                request,
                limit,
                waited,
            } => write!(
                f,
                "the core ends {request} for its budget of {limit} ticks, where {waited} passed \
                 while it was owed an answer"
            ),
            Fault::OutlivedItsTime {
                request,
                limit,
                waited,
            } => write!(
                f,
                "a turn leaves {request} live, whose budget is of {limit} ticks, where {waited} \
                 had passed while it was owed an answer and it was owed one yet"
            ),
            Fault::WokenWaitDelivered {
                running,
                started,
                left,
            } => write!(
                f,
                "a wait that took a wake left {left} sections running, where {running} ran \
                 before it and it started {started}"
            ),
            Fault::EndedWithinBudget {
                request,
                budget,
                needed,
            } => write!(
                f,
                "the core ends {request} for its budget of {budget} paths, where a fresh \
                 reference resolves {needed} answering its demand"
            ),
            Fault::NotEnded {
                request,
                budget,
                needed,
            } => write!(
                f,
                "the core is idle and has not ended {request}, the session's first and alone on \
                 its snapshot, whose budget of {budget} paths is below the {needed} a fresh \
                 reference resolves answering its demand"
            ),
            Fault::Disagreed {
                request,
                path,
                rederived,
            } => write!(
                f,
                "re-deriving the answer told to {request} at {path}, the debug mode finds \
                 {rederived}"
            ),
            Fault::UnneededBox {
                side,
                needed_volumes,
            } => write!(
                f,
                "the kernel made a box of side {side}, of volume {}, where the boxes the \
                 demands the session's requests held need have the volumes {needed_volumes:?}",
                side.pow(3)
            ),
            Fault::PastTheBound {
                request,
                resolved,
                unreached,
                changed,
                excused,
            } => write!(
                f,
                "from the opening of {request} to rest the core resolved {resolved} paths, \
                 where the change accounts for {}: those its demand needs that the source kept \
                 none of on its way, [{}], and those it reaches whose reads changed, [{}]; and \
                 the rule's stated exception for {excused} more",
                unreached.len() + changed.len(),
                unreached.join(", "),
                changed.join(", ")
            ),
            Fault::WorkWhereNothingChanged { request, spent } => write!(
                f,
                "from the opening of {request} to rest, where nothing its demand reaches read \
                 anything that changed, the core resolved {} paths, ran {} bodies and probed \
                 the store {} times",
                spent.resolved,
                spent.runs(),
                spent.lookups
            ),
            Fault::FreshUnlikeTheReference {
                on,
                asked,
                kind,
                started,
                filed,
                worked_out,
            } => write!(
                f,
                "R0: a cold core asked {asked} on {on} started {started} {} bodies and filed \
                 {filed} {} results, where the reference works out {worked_out} {} nodes, one \
                 per computation",
                kind.0, kind.0, kind.0
            ),
            Fault::FiledPastFresh {
                kind,
                on_the_session_s_store,
                on_an_empty_store,
                excusable,
            } => write!(
                f,
                "R1: fresh evaluations of the held demands on a copy of the session's store \
                 leave {on_the_session_s_store} {} results filed, where on an empty store they \
                 file {on_an_empty_store} and cheap parts may have filed {excusable} for nobody",
                kind.0
            ),
            Fault::CompletedWithoutFiling {
                kind,
                completed,
                filed,
            } => write!(
                f,
                "R2: {completed} {} bodies completed and {filed} {} results are filed",
                kind.0, kind.0
            ),
            Fault::CompletionsPastTheLog {
                kind,
                logged,
                ran_to_end,
                failed_outside,
            } => write!(
                f,
                "R2: the run log noted {logged} {} completions, fewer than the {ran_to_end} \
                 display runs of {} the core counted run to their end and the \
                 {failed_outside} bodies that failed outside the inputs",
                kind.0, kind.0
            ),
            Fault::RunLost {
                kind,
                started,
                completed,
                alive,
                dropped,
                set_aside,
                excusable,
            } => write!(
                f,
                "R3: with no demand taken away, {dropped} {} bodies were dropped: {started} \
                 started, {completed} completed, {alive} alive; the core counts {set_aside} \
                 dropped for want of a demanded path, of which the reference allows {excusable}",
                kind.0
            ),
            Fault::BooksOpen {
                set_aside,
                run_twice,
                nobody_came_for,
            } => write!(
                f,
                "R3: with no demand taken away and every walk ended, the core counts \
                 {set_aside} bodies dropped for want of a demanded path, {run_twice} cheap parts \
                 run twice and {nobody_came_for} that nobody came for: each body so dropped is \
                 run twice or one nobody came for, and none runs twice that was not so dropped"
            ),
            Fault::NotTheBodiesNeeded {
                kind,
                started,
                completed,
                filed,
                fresh,
                set_aside,
                bodies,
                excusable,
            } => write!(
                f,
                "R4: with no demand taken away, {started} {} bodies started, {set_aside} of \
                 them dropped for want of a demanded path (the reference allows {bodies}), \
                 {completed} completed and {filed} \
                 results are filed, where fresh evaluations of the held demands file {fresh} \
                 and cheap parts may file {excusable} for nobody",
                kind.0
            ),
            Fault::WorkWhileQuiet(QuietWork::Alive { kind, alive }) => write!(
                f,
                "R5: every live request is told all it demands and no confirmation can be \
                 going, and {alive} {} bodies are alive",
                kind.0
            ),
            Fault::WorkWhileQuiet(QuietWork::Spent {
                started,
                displayed,
                sections,
                resolved,
                lookups,
            }) => write!(
                f,
                "R5: entered with every live request told all it demands and no confirmation \
                 going, the step started {started} bodies, {displayed} display runs and \
                 {sections} sections, resolved {resolved} paths and probed the store {lookups} \
                 times"
            ),
            Fault::BoxMadeAgainInOneNeed {
                side,
                made,
                intervals,
            } => write!(
                f,
                "R6: {made} boxes of side {side} were made over {intervals} stretches in which \
                 a live request needed one"
            ),
            Fault::SolveRunsUnlikeSaid {
                edit,
                said,
                started,
                set_aside,
            } => write!(
                f,
                "R7: asked again on a snapshot the edit {edit} made, from rest, {started} solve \
                 bodies started, {set_aside} of them dropped for want of a demanded path, where \
                 the family says {said}"
            ),
            Fault::Reads {
                request,
                on,
                path,
                told,
                recorded,
            } => write!(
                f,
                "{request}, on {on}, is told {path}, which the core says read {told:?} where \
                 the reference's record of what its node read is {recorded:?}"
            ),
            Fault::NotInverse {
                on,
                path,
                reader,
                listed: true,
            } => write!(
                f,
                "on {on}, the core lists {reader} among the readers of {path}, and what {reader} \
                 read has no read there"
            ),
            Fault::NotInverse {
                on,
                path,
                reader,
                listed: false,
            } => write!(
                f,
                "on {on}, the core does not list {reader} among the readers of {path}, though \
                 what {reader} read has a read there"
            ),
            Fault::StoreSizeNotRecounted {
                size,
                recounted,
                results,
            } => write!(
                f,
                "the store holds {results} results, and the core says it holds {size} bytes \
                 where a core built on every result of the store says {recounted}"
            ),
            Fault::NotToldTheFinal {
                request,
                path,
                told,
            } => write!(
                f,
                "{told} is told the final answer at {path}, and {request}, on the same snapshot, \
                 told pending there and demanding it still, is not"
            ),
            Fault::LastFinal {
                request,
                path,
                last,
                meanings,
            } => write!(
                f,
                "beside the answer told to {request} at {path}, the core gives {last:?} as the \
                 last final result there, where the reference meanings of that path on the \
                 snapshots that have had an index are {meanings:?}"
            ),
            Fault::NotReleasedOnce(breached) => write!(f, "{breached}"),
        }
    }
}

/// A check that failed in a session: the session in words, numbered, and
/// the fault at its last step.
#[derive(Debug)]
pub struct Mismatch {
    family: &'static str,
    snapshots: Vec<String>,
    steps: Vec<String>,
    /// How many steps are the session's moves; the rest are the closing
    /// probe's.
    moves: usize,
    fault: Fault,
}

impl Mismatch {
    /// `fault`, at the last of `steps`, the first `moves` of which are the
    /// session's moves.
    pub fn new(family: &Family, steps: &[Step], moves: usize, fault: Fault) -> Self {
        let words = in_words(family, steps);
        Self {
            family: family.name,
            snapshots: words.snapshots,
            steps: words.steps,
            moves,
            fault,
        }
    }

    pub fn check(&self) -> Check {
        self.fault.check()
    }

    pub fn fault(&self) -> &Fault {
        &self.fault
    }

    /// The step the check failed at, counted from 1.
    pub fn at(&self) -> usize {
        self.steps.len()
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.check())?;
        writeln!(f, "design family: {}", self.family)?;
        for snapshot in &self.snapshots {
            writeln!(f, "{snapshot}")?;
        }
        if self.moves == 0 {
            writeln!(f, "a host makes no move on a core")?;
        } else {
            writeln!(f, "a host makes these moves on one core:")?;
        }
        for (at, step) in self.steps.iter().enumerate() {
            if at == self.moves {
                writeln!(f, "then the closing probe:")?;
            }
            writeln!(f, "  {}. {step}", at + 1)?;
        }
        write!(f, "at step {}, {}", self.at(), self.fault)
    }
}

/// P0: a move replayed shows what it first showed.
pub fn replayed(first: &Shown, again: &Shown) -> Result<(), Fault> {
    match first == again {
        true => Ok(()),
        false => Err(Fault::Replayed {
            first: Box::new(first.clone()),
            again: Box::new(again.clone()),
        }),
    }
}

/// P1, P3, P4 and P5 over what `played` showed, on the snapshots of
/// `driver`.
pub fn judged(played: &Played, driver: &Driver, meaning: &mut Meaning) -> Result<(), Fault> {
    let mut judging = Judging {
        played,
        driver,
        meaning,
    };
    for (at, told) in played.told.iter().enumerate() {
        match told {
            Told::Answered {
                request,
                path,
                seen,
                reads,
            } => judging.answered(at, *request, path, seen, reads.as_deref())?,
            Told::Ended { request, error } => judging.ended(at, *request, error)?,
            Told::Shown { .. } => {}
        }
    }
    if let Some(disagreed) = played.disagreed.first() {
        return Err(Fault::Disagreed {
            request: disagreed.request,
            path: driver.family().path_in_words(&disagreed.path),
            rederived: disagreed.rederived.clone(),
        });
    }
    judging.told_the_final()?;
    judging.in_time()?;
    judging.woken()?;
    match played.leaves_idle() {
        true => judging.at_rest(),
        false => Ok(()),
    }
}

/// P9 once a session ends: on each snapshot the host holds that an answer
/// was told on, `Core::readers` is the inverse of `Core::reads` over the
/// paths told there and every path their reads are at
/// (`answer_reads::readers_against_reads`). Returns on how many of those
/// snapshots a read named a path.
pub fn readers_judged(driver: &Driver) -> Result<u64, Fault> {
    let family = driver.family();
    let mut checked = 0;
    for (on, value, told) in driver.told_on_held() {
        let not = |not: NotInverse| Fault::NotInverse {
            on,
            path: family.path_in_words(&not.path),
            reader: family.path_in_words(&not.reader),
            listed: not.listed,
        };
        let pairs = readers_against_reads(driver.core(), value, told).map_err(not)?;
        checked += u64::from(pairs > 0);
    }
    Ok(checked)
}

/// P10, after a trim and at a session's end: the store's running size,
/// `Core::store_size`, equals the size a core built on every result of the
/// store reports (`Core::selected_store`, `Builder::on_store`), which
/// counts it afresh, and is 0 exactly where the store holds no result.
/// Every kind the walks register states a size above 0, so a store that
/// holds a result costs something. `store_size` and `selected_store` take
/// `&self`, so this is an observation, not a move. Returns whether the
/// store held a result.
pub fn store_size_judged(driver: &Driver) -> Result<bool, Fault> {
    let core = driver.core();
    let mut results = 0;
    let store = core.selected_store(|_| {
        results += 1;
        true
    });
    let recounted = Builder::new().on_store(store).build().store_size();
    let size = core.store_size();
    match size == recounted && (size == 0) == (results == 0) {
        true => Ok(results > 0),
        false => Err(Fault::StoreSizeNotRecounted {
            size,
            recounted,
            results,
        }),
    }
}

/// What P11 judged beside the answers one step told: last final results
/// given, those judged beside an intermediate answer, given or not, and
/// those given beside a pending answer.
#[derive(Debug, Default, Clone, Copy)]
pub struct LastFinals {
    pub given: u64,
    pub beside_an_intermediate: u64,
    pub beside_a_pending: u64,
}

/// P11, the last final result of a path (contract 9 and 2.4, as Leo ruled
/// choice 8, esc-10574-4, "A host call"): beside each answer `played`
/// told, final, pending or intermediate, `Core::last_final` at its path
/// gives none, or a final outcome that is the reference meaning of that
/// path on a snapshot of the session that has had an index, where alone
/// the core answers a path final; never an intermediate one. Which of
/// those snapshots it was answered on last the host cannot see, since the
/// core answers paths no request demands. `last_final` takes `&self`, so
/// this is an observation, not a move, made after the step.
pub fn last_finals_judged(
    played: &Played,
    driver: &Driver,
    meaning: &mut Meaning,
) -> Result<LastFinals, Fault> {
    let family = driver.family();
    let mut judged = LastFinals::default();
    for told in &played.told {
        let (request, path, seen) = match told {
            Told::Answered {
                request,
                path,
                seen,
                ..
            } => (*request, path, Some(seen)),
            Told::Shown { request, path } => (*request, path, None),
            Told::Ended { .. } => continue,
        };
        let Some(live) = played.live(request) else {
            continue;
        };
        let Some(model) = family.demanded(live.asks, path) else {
            continue;
        };
        judged.beside_an_intermediate += u64::from(seen.is_none());
        let Some(last) = driver.core().last_final(path) else {
            continue;
        };
        let last = Seen::of_answer(Answer::Final(last));
        let meanings: Vec<(SnapshotNo, Seen)> = driver
            .indexed()
            .map(|on| (on, meaning.answer(driver.inputs(on), model)))
            .collect();
        if !meanings.iter().any(|(_, meant)| *meant == last) {
            return Err(Fault::LastFinal {
                request,
                path: shown(model),
                last: Box::new(last),
                meanings,
            });
        }
        judged.given += 1;
        judged.beside_a_pending += u64::from(matches!(seen, Some(Seen::Pending(_))));
    }
    Ok(judged)
}

/// One step's record, judged on the snapshots of a driver.
struct Judging<'a, 'f> {
    played: &'a Played,
    driver: &'a Driver<'f>,
    meaning: &'a mut Meaning,
}

impl Judging<'_, '_> {
    /// The answer `seen`, told at `path` to `request` as the `at`th thing
    /// the step showed: to a live request (P3) the core has not ended
    /// (P4), at a path it demands and was not told since the path entered
    /// its demand, or told only pending where `seen` is a final (P3); a
    /// pending answer is recorded and not judged further; a final, the
    /// reference meaning there (P1), having read what the reference's
    /// record of its node holds, where the host could ask (P9).
    fn answered(
        &mut self,
        at: usize,
        request: RequestNo,
        path: &Path,
        seen: &Seen,
        reads: Option<&[Read]>,
    ) -> Result<(), Fault> {
        let (played, family) = (self.played, self.driver.family());
        let path_in_words = || family.path_in_words(path);
        let Some(live) = played.live(request) else {
            let path = path_in_words();
            return Err(Fault::NotLive { request, path });
        };
        if played.ended_before(at, request) {
            let path = path_in_words();
            return Err(Fault::AnsweredAfterItsEnd { request, path });
        }
        let Some(model) = family.demanded(live.asks, path) else {
            let path = path_in_words();
            return Err(Fault::NotDemanded { request, path });
        };
        let mut pendings_before = Vec::new();
        if live.told.contains(model) {
            pendings_before.push(live.pending.contains(model));
        }
        let in_step = played.seen_before(at, request, path).into_iter();
        pendings_before.extend(in_step.map(|seen| matches!(seen, Seen::Pending(_))));
        let pending = matches!(seen, Seen::Pending(_));
        let final_after_pending = !pending && pendings_before == [true];
        if !pendings_before.is_empty() && !final_after_pending {
            let path = path_in_words();
            return Err(Fault::ToldAgain { request, path });
        }
        if pending {
            return Ok(());
        }
        let inputs = self.driver.inputs(live.on);
        let meant = self.meaning.answer(inputs, model);
        if *seen != meant {
            return Err(Fault::Answer {
                request,
                on: live.on,
                path: shown(model),
                told: Box::new(seen.clone()),
                meaning: Box::new(meant),
            });
        }
        let Some(told) = reads else {
            return Ok(());
        };
        let agreed = self.meaning.reads_agree(inputs, model, told);
        agreed.map_err(|recorded| Fault::Reads {
            request,
            on: live.on,
            path: shown(model),
            told: told.to_vec(),
            recorded,
        })
    }

    /// The core's end of `request`, the `at`th thing the step showed: of a
    /// live request, once, for the budget it was given (P4): a paths
    /// budget, which in a plain family is below what its demand needs; or a
    /// time budget, more than which had passed while it was owed an answer,
    /// as it is yet.
    fn ended(&mut self, at: usize, request: RequestNo, error: &RequestError) -> Result<(), Fault> {
        let played = self.played;
        let live = match played.live(request) {
            Some(live) if !played.ended_before(at, request) => live,
            _ => return Err(Fault::EndedNotLive { request }),
        };
        let budget = match (error, live.budget) {
            (RequestError::PathsBudgetExhausted { budget }, Allowed::Paths(allowed))
                if *budget == allowed =>
            {
                *budget
            }
            (RequestError::TimeBudgetExhausted { budget }, Allowed::Ticks(limit))
                if *budget == lasting(limit) =>
            {
                let (waited, family) = (live.waited, self.driver.family());
                return match waited > limit && live.is_owed(family) {
                    true => Ok(()),
                    false => Err(Fault::EndedWithinTime {
                        request,
                        limit,
                        waited,
                    }),
                };
            }
            _ => {
                return Err(Fault::EndedOtherwise {
                    request,
                    error: error.clone(),
                    budget: live.budget,
                });
            }
        };
        match self.needed(live) {
            Some(needed) if budget >= needed => Err(Fault::EndedWithinBudget {
                request,
                budget,
                needed,
            }),
            _ => Ok(()),
        }
    }

    /// P3, as ruled (contract 9, esc-10574-4, "Told the final"): where the
    /// step told a request a final answer at a path, every other live
    /// request on its snapshot that was told pending there and demands the
    /// path still was told the final in the step too, so that none holds a
    /// pending there after it.
    fn told_the_final(&self) -> Result<(), Fault> {
        let (played, driver) = (self.played, self.driver);
        let family = driver.family();
        for told in &played.told {
            let Told::Answered {
                request: told,
                path,
                seen,
                ..
            } = told
            else {
                continue;
            };
            let Some(on) = played.live(*told).map(|live| live.on) else {
                continue;
            };
            if matches!(seen, Seen::Pending(_)) {
                continue;
            }
            let owed = driver.live().find(|live| {
                let demanded = family.demanded(live.asks, path);
                live.on == on && demanded.is_some_and(|model| live.pending.contains(model))
            });
            if let Some(owed) = owed {
                return Err(Fault::NotToldTheFinal {
                    request: owed.request,
                    path: family.path_in_words(path),
                    told: *told,
                });
            }
        }
        Ok(())
    }

    /// P4 for a time budget, after a step that took a turn: a request that
    /// entered it owed an answer, more ticks than its budget having passed
    /// while it was, is ended.
    fn in_time(&self) -> Result<(), Fault> {
        let (played, family) = (self.played, self.driver.family());
        if !played.step.turns() {
            return Ok(());
        }
        let everything = played.told.len();
        for live in &played.live {
            let (request, waited) = (live.request, live.waited);
            if let Allowed::Ticks(limit) = live.budget
                && waited > limit
                && live.is_owed(family)
                && !played.ended_before(everything, request)
            {
                return Err(Fault::OutlivedItsTime {
                    request,
                    limit,
                    waited,
                });
            }
        }
        Ok(())
    }

    /// P12: a wait that took a wake left every section running that ran
    /// before it.
    fn woken(&self) -> Result<(), Fault> {
        let played = self.played;
        let Some(running) = played.woken else {
            return Ok(());
        };
        let started = usize::try_from(played.after.sections - played.before.sections)
            .expect("a few sections fit a usize");
        let left = match played.turned {
            Some(Turn::SectionsRunning(left)) => left,
            Some(Turn::Idle) | None => 0,
        };
        if left == running + started {
            return Ok(());
        }
        Err(Fault::WokenWaitDelivered {
            running,
            started,
            left,
        })
    }

    /// With the core idle after the step: the session's first request
    /// ended where its budget is below what its demand needs, unless
    /// another was live beside it on its snapshot, which may have caused
    /// work it then never waited for (P4; contract 7.6), and every live
    /// request the core has not ended told each path it demands (P3).
    fn at_rest(&mut self) -> Result<(), Fault> {
        let (played, family) = (self.played, self.driver.family());
        let everything = played.told.len();
        for live in &played.live {
            let request = live.request;
            if played.ended_before(everything, request) {
                continue;
            }
            if request == RequestNo(0)
                && !live.shared
                && let Allowed::Paths(budget) = live.budget
                && let Some(needed) = self.needed(live)
                && budget < needed
            {
                return Err(Fault::NotEnded {
                    request,
                    budget,
                    needed,
                });
            }
            let demanded = family.paths(live.asks).iter();
            let owed = demanded.filter(|path| {
                let in_step = played.answered_before(everything, request, &path.to_core());
                !live.told.contains(*path) && !in_step
            });
            let owed: Vec<String> = owed.map(shown).collect();
            if !owed.is_empty() {
                return Err(Fault::Owed {
                    request,
                    paths: owed,
                });
            }
        }
        Ok(())
    }

    /// How many paths a fresh reference resolves answering what `live`
    /// demands, where P4 holds the core to that number: in a plain family,
    /// for a request whose demand was never replaced.
    fn needed(&mut self, live: &Live) -> Option<u64> {
        let family = self.driver.family();
        let plain = family.design.is_plain();
        let held_to_it = plain && !live.replaced && matches!(live.asks, Asks::Demand(_));
        let inputs = self.driver.inputs(live.on);
        held_to_it.then(|| {
            self.meaning
                .resolved_answering(inputs, family.paths(live.asks))
        })
    }
}

mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::{RequestError, Turn};

    use super::{Fault, judged};
    use crate::sequences::design::{path, step};
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::driver::{Counts, Driver, Live, Played, Told};
    use crate::snapshot_function::families::two_cells_apart;
    use crate::snapshot_function::family::{Asks, DemandId, SnapshotNo};
    use crate::snapshot_function::meaning::Meaning;
    use crate::snapshot_function::moves::{Allowed, LOWEST, Move, RequestNo, Step};
    use crate::ticking::lasting;
    use crate::toy;

    /// The session's first request, for [x, y] of two cells apart on the
    /// initial snapshot, given `budget`, told nothing yet.
    fn first_for_x_and_y(budget: Allowed) -> Live {
        Live {
            request: RequestNo(0),
            on: SnapshotNo(0),
            asks: Asks::Demand(DemandId(2)),
            priority: LOWEST,
            budget,
            waited: 0,
            shared: false,
            replaced: false,
            told: BTreeSet::new(),
            pending: BTreeSet::new(),
        }
    }

    fn run_to_rest(live: Live, told: Vec<Told>) -> Played {
        Played {
            step: Step::Move(Move::Run),
            told,
            disagreed: Vec::new(),
            turned: None,
            woken: None,
            before: Counts::default(),
            after: Counts::default(),
            live: vec![live],
            opened: None,
        }
    }

    fn x_is_1() -> Told {
        Told::Answered {
            request: RequestNo(0),
            path: path("top", [step("x")]).to_core(),
            seen: Seen::Int(1),
            reads: None,
        }
    }

    fn judged_on_two_cells_apart(played: &Played) -> Result<(), Fault> {
        let family = two_cells_apart();
        let driver = Driver::new(&family, toy::with_every_kind());
        judged(played, &driver, &mut Meaning::default())
    }

    #[test]
    fn a_path_told_twice_while_demanded_breaks_p3() {
        let played = run_to_rest(
            first_for_x_and_y(Allowed::Unbounded),
            vec![x_is_1(), x_is_1()],
        );
        let found = judged_on_two_cells_apart(&played);
        let path = String::from("top/x");
        let expected = Fault::ToldAgain {
            request: RequestNo(0),
            path,
        };
        assert_eq!(found, Err(expected));
    }

    /// x told pending, for the toy kernel's transient fault.
    fn x_is_pending() -> Told {
        Told::Answered {
            request: RequestNo(0),
            path: path("top", [step("x")]).to_core(),
            seen: Seen::Pending(crate::slow::SPENT),
            reads: None,
        }
    }

    /// The session's first request for [x, y], told y in an earlier step.
    fn told_y_before() -> Live {
        let mut live = first_for_x_and_y(Allowed::Unbounded);
        live.told = [path("top", [step("y")])].into();
        live
    }

    #[test]
    fn a_final_told_after_a_pending_at_one_path_keeps_p3() {
        let played = run_to_rest(told_y_before(), vec![x_is_pending(), x_is_1()]);
        assert_eq!(judged_on_two_cells_apart(&played), Ok(()));
    }

    #[test]
    fn a_final_told_after_a_pending_told_in_an_earlier_step_keeps_p3() {
        let mut live = told_y_before();
        let x = path("top", [step("x")]);
        live.told.insert(x.clone());
        live.pending.insert(x);
        let played = run_to_rest(live, vec![x_is_1()]);
        assert_eq!(judged_on_two_cells_apart(&played), Ok(()));
    }

    #[test]
    fn anything_else_told_twice_while_demanded_breaks_p3() {
        let twice = [
            vec![x_is_1(), x_is_pending()],
            vec![x_is_pending(), x_is_pending()],
            vec![x_is_pending(), x_is_1(), x_is_1()],
        ];
        for told in twice {
            let played = run_to_rest(told_y_before(), told.clone());
            let expected = Fault::ToldAgain {
                request: RequestNo(0),
                path: String::from("top/x"),
            };
            assert_eq!(
                judged_on_two_cells_apart(&played),
                Err(expected),
                "{told:?}"
            );
        }
    }

    #[test]
    fn a_request_left_owed_a_path_at_rest_breaks_p3() {
        let played = run_to_rest(first_for_x_and_y(Allowed::Unbounded), vec![x_is_1()]);
        let found = judged_on_two_cells_apart(&played);
        let owed = vec![String::from("top/y")];
        let expected = Fault::Owed {
            request: RequestNo(0),
            paths: owed,
        };
        assert_eq!(found, Err(expected));
    }

    #[test]
    fn a_request_ended_within_what_its_demand_needs_breaks_p4() {
        let ended = Told::Ended {
            request: RequestNo(0),
            error: RequestError::PathsBudgetExhausted { budget: 3 },
        };
        let played = run_to_rest(first_for_x_and_y(Allowed::Paths(3)), vec![ended]);
        let found = judged_on_two_cells_apart(&played);
        let expected = Fault::EndedWithinBudget {
            request: RequestNo(0),
            budget: 3,
            needed: 3,
        };
        assert_eq!(found, Err(expected));
    }

    /// A run to rest that told the session's first request everything it
    /// demands, under a budget below what a fresh reference resolves.
    fn first_answered_under_a_short_budget(shared: bool) -> Played {
        let mut live = first_for_x_and_y(Allowed::Paths(2));
        live.told = [path("top", [step("y")])].into();
        live.shared = shared;
        run_to_rest(live, vec![x_is_1()])
    }

    #[test]
    fn the_first_request_left_live_at_rest_below_what_its_demand_needs_breaks_p4() {
        let played = first_answered_under_a_short_budget(false);
        let found = judged_on_two_cells_apart(&played);
        let expected = Fault::NotEnded {
            request: RequestNo(0),
            budget: 2,
            needed: 3,
        };
        assert_eq!(found, Err(expected));
    }

    /// A turn, entered `waited` ticks after the first request began to wait
    /// for y, under a time budget of 2: `told`, nothing or its end.
    fn turned_after(waited: u32, told: Vec<Told>) -> Played {
        let mut live = first_for_x_and_y(Allowed::Ticks(2));
        live.told = [path("top", [step("x")])].into();
        live.waited = waited;
        Played {
            step: Step::Move(Move::Turn),
            turned: Some(Turn::SectionsRunning(1)),
            ..run_to_rest(live, told)
        }
    }

    fn ended_by_time() -> Told {
        Told::Ended {
            request: RequestNo(0),
            error: RequestError::TimeBudgetExhausted { budget: lasting(2) },
        }
    }

    #[test]
    fn a_time_end_with_no_more_ticks_waited_than_the_limit_breaks_p4() {
        let in_time = turned_after(2, vec![ended_by_time()]);
        let expected = Fault::EndedWithinTime {
            request: RequestNo(0),
            limit: 2,
            waited: 2,
        };
        assert_eq!(judged_on_two_cells_apart(&in_time), Err(expected));
        let past = turned_after(3, vec![ended_by_time()]);
        assert_eq!(judged_on_two_cells_apart(&past), Ok(()));
    }

    #[test]
    fn a_time_end_of_a_request_owed_nothing_breaks_p4() {
        let mut played = turned_after(3, vec![ended_by_time()]);
        played.live[0].told.insert(path("top", [step("y")]));
        let expected = Fault::EndedWithinTime {
            request: RequestNo(0),
            limit: 2,
            waited: 3,
        };
        assert_eq!(judged_on_two_cells_apart(&played), Err(expected));
    }

    #[test]
    fn a_request_a_turn_leaves_live_past_its_time_limit_breaks_p4_unless_owed_nothing() {
        let mut played = turned_after(3, Vec::new());
        let expected = Fault::OutlivedItsTime {
            request: RequestNo(0),
            limit: 2,
            waited: 3,
        };
        assert_eq!(judged_on_two_cells_apart(&played), Err(expected));
        played.live[0].told.insert(path("top", [step("y")]));
        assert_eq!(judged_on_two_cells_apart(&played), Ok(()));
        let in_time = turned_after(2, Vec::new());
        assert_eq!(judged_on_two_cells_apart(&in_time), Ok(()));
    }

    /// A wait that took a wake while two sections ran, `left` running after
    /// it, one of which it started.
    #[test]
    fn a_wait_that_takes_a_wake_and_delivers_a_section_breaks_p12() {
        let woken = |left| {
            let mut played = run_to_rest(first_for_x_and_y(Allowed::Unbounded), Vec::new());
            played.step = Step::Move(Move::Wait);
            played.turned = Some(Turn::SectionsRunning(left));
            played.woken = Some(2);
            played.after.sections += 1;
            judged_on_two_cells_apart(&played)
        };
        assert_eq!(woken(3), Ok(()));
        let delivered = Fault::WokenWaitDelivered {
            running: 2,
            started: 1,
            left: 2,
        };
        assert_eq!(woken(2), Err(delivered));
    }

    /// Another request beside it may have caused some of the work before
    /// this one waited for it, which costs this one nothing (contract 7.6,
    /// Leo's ruling R1 of 2026-12-14).
    #[test]
    fn a_first_request_that_shared_its_snapshot_keeps_p4_below_what_its_demand_needs() {
        let played = first_answered_under_a_short_budget(true);
        assert_eq!(judged_on_two_cells_apart(&played), Ok(()));
    }
}
