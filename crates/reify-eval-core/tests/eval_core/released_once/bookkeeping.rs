//! The executor's bookkeeping family (design section 7, rules B1 to B4):
//! on a toy kernel gated at its entry and after its note
//! (`toy::gated_after_progress_in`), a node of `Stamped`, a cell, and a
//! node of `ReadsBoth` reading both; every sequence of the host's moves up
//! to a length, each offered only where the walk's own ledger says it
//! cannot block for ever. Events are taken after every move. After each,
//! B1 to B3; B4 while no request was ended or replaced since the first run
//! of `Stamped` started; the release rules of any step, and those of a
//! drain after each `Drain`. Each session closes by playing out what is in
//! flight with its requests still live, so that a product or note a
//! dropped run left behind arrives while its successor runs; then every
//! request ended, the snapshot dropped, a drain, a trim and a drain: Q6;
//! then the core's drop: Q11. Once more with every claim re-run
//! (`Builder::rerun_claims`), whose re-runs start sections of their own
//! under the first run's node: there only B1's first clause and the release
//! rules are judged, and a panic of the core is still B3's.

use std::any::Any;
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread::{self, ThreadId};

use reify_eval_core::{
    Answer, Budget, Builder, Core, Demand, Event, Input, InputKey, Path, Request, Snapshot,
};

use crate::held_record::{Happened, Reading, Thing};
use crate::logged::{Ended, Runs, start_log};
use crate::toy::{self, GateKeeper, Watch, World};

use super::breached::{self, Breached, Broken, Place, When};
use super::choices::every_sequence;
use super::ledger::{Asking, Ledger, Move, Point, Seen};
use super::reached::{Count, Reached};
use super::run_rules::{self, Books, RunBreach};
use super::stamped::{self, Noted, OwnRun, ReadsBoth, StampedAs, Stamps, Which};

const WALK: &str = "the bookkeeping walk";

/// The core a walk runs on: its kinds, and whether it re-runs every claim.
#[derive(Clone, Copy)]
pub struct Bed {
    pub kinds: fn() -> Builder,
    pub reruns: bool,
}

pub const PLAIN: Bed = Bed {
    kinds: kinds::<OwnRun>,
    reruns: false,
};

pub const RERUNS: Bed = Bed {
    kinds: kinds::<OwnRun>,
    reruns: true,
};

/// Every toy kind, `Stamped` stamping as `S` says, and `ReadsBoth`.
pub fn kinds<S: Stamps>() -> Builder {
    toy::with_every_kind()
        .kind::<StampedAs<S>>()
        .and_then(|builder| builder.kind::<ReadsBoth>())
        .expect("the family's kind ids are no toy kind's")
}

/// Root scope r: `st`, a `Stamped` of side 2; `c`, a cell over the input
/// `n`; `rb`, a `ReadsBoth` of the two.
fn design() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("n", 1_i64)];
    let both = stamped::reads_both_of(toy::sibling(&["st"]), toy::sibling(&["c"]));
    inputs.extend(toy::root_scope(
        "r",
        toy::members([
            ("st", stamped::stamped_of("side")),
            ("c", toy::cell(&["n"])),
            ("rb", both),
        ]),
    ));
    inputs
}

fn path(member: &str) -> Path {
    toy::below("r", &[member])
}

/// The path `asking` demands.
fn wanted(asking: Asking) -> Path {
    match asking {
        Asking::Stamped | Asking::StampedAgain => path("st"),
        Asking::Both => path("rb"),
    }
}

/// A gated core with the design's snapshot, what the host holds, and the
/// walk's ledger and books of it. The keeper comes first, so that a
/// session dropped where it broke opens the gate before its core is
/// dropped.
struct Session {
    keeper: GateKeeper,
    core: Core,
    world: World,
    watch: Watch,
    snapshot: Option<Snapshot>,
    requests: [Option<Request>; 3],
    ledger: Ledger,
    books: Books,
    moves: usize,
    /// Whether a request was ended or replaced since the first run of
    /// `Stamped` started: B4 is judged only until then.
    disturbed: bool,
    bed: Bed,
}

/// Where the session was before a move.
struct Before {
    ledger: Ledger,
    books: Books,
    record: usize,
}

/// What one move did.
struct Played {
    step: Move,
    before: Before,
    events: Vec<Event>,
    notes: Vec<Noted>,
}

impl Session {
    fn start(bed: Bed) -> Self {
        let (watch, world) = (Watch::default(), World::default());
        let builder = (bed.kinds)();
        let builder = match bed.reruns {
            true => builder.rerun_claims(NonZeroU64::MIN),
            false => builder,
        };
        let (mut core, keeper) = toy::gated_after_progress_in(builder, &watch, &world);
        let snapshot = core.snapshot(design());
        start_log();
        drop(stamped::taken_notes());
        Self {
            keeper,
            core,
            world,
            watch,
            snapshot: Some(snapshot),
            requests: [None, None, None],
            ledger: Ledger::start(bed.reruns),
            books: Books::default(),
            moves: 0,
            disturbed: false,
            bed,
        }
    }

    /// Plays `step`, takes the events and the runs' notes, and advances the
    /// ledger and the books by what it was seen to do; a panic of the core
    /// as B3's breach.
    fn play(&mut self, step: Move) -> Result<Played, RunBreach> {
        let before = Before {
            ledger: self.ledger.clone(),
            books: self.books.clone(),
            record: self.world.record().events().len(),
        };
        let ends_a_demand = matches!(step, Move::End(_) | Move::Away(_) | Move::Back(_));
        self.disturbed |= ends_a_demand && self.books.stamped().next().is_some();
        match step {
            Move::LetOn => self.let_on(),
            host => self.called(host).map_err(run_rules::core_panicked)?,
        }
        let events = self.core.take_events();
        let notes = stamped::taken_notes();
        let runs = Runs::logged();
        self.moves += 1;
        self.books = self.books.after(self.moves, &notes, runs.lives());
        let seen = Seen {
            notes: &notes,
            lives: runs.lives(),
        };
        self.ledger = self.ledger.after(step, &seen);
        Ok(Played {
            step,
            before,
            events,
            notes,
        })
    }

    /// Makes the host call `step`, the message of the core's panic if it
    /// panics.
    fn called(&mut self, step: Move) -> Result<(), String> {
        let (core, snapshot, requests) = (&mut self.core, &self.snapshot, &mut self.requests);
        let call = AssertUnwindSafe(|| match step {
            Move::Open(asking) => {
                let snapshot = snapshot.as_ref().expect("opened on a held snapshot");
                let demand = toy::demand([&wanted(asking)]);
                requests[asking.index()] =
                    Some(core.evaluate(snapshot, demand, Budget::unlimited()));
            }
            Move::End(asking) => {
                let request = requests[asking.index()].take();
                core.end(request.expect("a live request is ended"));
            }
            Move::Away(asking) => {
                let live = requests[asking.index()].as_ref();
                core.replace_demand(live.expect("a live request"), Demand::default());
            }
            Move::Back(asking) => {
                let live = requests[asking.index()].as_ref();
                core.replace_demand(
                    live.expect("a live request"),
                    toy::demand([&wanted(asking)]),
                );
            }
            Move::Turn => {
                core.turn();
            }
            Move::Wait => {
                core.wait();
            }
            Move::Drain => core.drain(),
            Move::LetOn => unreachable!("letting a section on is no host call"),
        });
        catch_unwind(call).map_err(|payload| panic_text(&*payload))
    }

    /// Lets the section at a gate point on, and waits until it is where the
    /// ledger will say: a first section at its entry until it waits after
    /// the kernel's note; after the note, past the gate once more, which it
    /// reaches once it has sent its stamped note and partial; a second
    /// section until it has used its box.
    fn let_on(&self) {
        let (section, point) = self
            .ledger
            .at_a_gate_point()
            .expect("a section waits at a gate point");
        match (section.which, point) {
            (Which::First, Point::Entry) => {
                self.keeper.let_one_through();
                self.keeper.progressed();
            }
            (Which::First, Point::AfterTheNote) => {
                self.keeper.open_after_progress();
                self.keeper.let_one_through();
            }
            (Which::Second, _) => {
                let used = uses(&self.world.record());
                self.keeper.let_one_through();
                self.world.wait_until(|record| uses(record) > used);
            }
        }
    }

    /// The record, and the kernel's thread, read after it.
    fn read(&self) -> (Reading, Vec<ThreadId>) {
        let record = self.world.record();
        (record, self.watch.home().into_iter().collect())
    }

    /// The breaches of the move `played`: the release rules of any step,
    /// and of a drain after one; and the rules of runs the bed judges.
    fn judged(&self, played: &Played, record: &Reading, core: &[ThreadId]) -> Vec<Broken> {
        let host = thread::current().id();
        let drained = played.step == Move::Drain;
        let mut broken = breached::after_the_step(record, core, host, drained);
        let runs = self.of_runs(&played.notes, &played.events, drained);
        broken.extend(runs.into_iter().map(Broken::Run));
        broken
    }

    /// The breaches of the rules of runs after a call that noted `notes`
    /// and told `events`: B1's first clause alone where claims are re-run,
    /// else B1 to B3, and B4 until a demand was ended or replaced.
    fn of_runs(&self, notes: &[Noted], events: &[Event], at_rest: bool) -> Vec<RunBreach> {
        if self.bed.reruns {
            return run_rules::given_only_their_own(notes);
        }
        let mut runs = run_rules::after_a_call(&self.books, self.moves, notes, events);
        if !self.disturbed {
            runs.extend(run_rules::one_run(&self.books, at_rest));
        }
        runs
    }

    /// Whether two of the live requests want the node of `Stamped`,
    /// directly or through `ReadsBoth`.
    fn two_on_stamped(&self) -> bool {
        let wanting = Asking::ALL
            .into_iter()
            .filter(|asking| self.ledger.wanting(*asking));
        wanting.count() >= 2
    }

    /// Whether `member`'s path has its final answer in the snapshot.
    fn answered(&self, member: &str) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        !self.core.reads(snapshot, &path(member)).is_empty()
    }
}

fn panic_text(payload: &(dyn Any + Send)) -> String {
    let text = payload.downcast_ref::<&str>().map(|text| text.to_string());
    let text = text.or_else(|| payload.downcast_ref::<String>().cloned());
    text.unwrap_or_else(|| "a panic with no text".to_string())
}

fn uses(record: &Reading) -> usize {
    let events = record.events().iter();
    events
        .filter(|event| matches!(event.happened, Happened::Used { .. }))
        .count()
}

/// A run of `Stamped` started while its predecessor's second section,
/// queued once the first's product was given, waits at the gate.
pub const SUCCESSOR_WHILE_THE_SECOND_SECTION_WAITS: [Move; 8] = [
    Move::Open(Asking::Stamped),
    Move::Turn,
    Move::LetOn,
    Move::LetOn,
    Move::Wait,
    Move::End(Asking::Stamped),
    Move::Open(Asking::StampedAgain),
    Move::Turn,
];

/// Two requests on the node of `Stamped` from the start, its one run let
/// through both sections, and a drain to rest.
pub const TWO_REQUESTS_ONE_RUN: [Move; 8] = [
    Move::Open(Asking::Stamped),
    Move::Open(Asking::StampedAgain),
    Move::Turn,
    Move::LetOn,
    Move::LetOn,
    Move::Wait,
    Move::LetOn,
    Move::Drain,
];

/// Every sequence of at most `length` moves on `bed`, each played from a
/// fresh core, until the first breach.
pub fn walk(bed: Bed, length: usize) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    every_sequence(|choices| played(bed, choices, length, &mut reached))?;
    Ok(reached)
}

/// Plays the sequence `choices` picks among the moves offered, extended by
/// the first offered move up to `length` moves or until none is offered,
/// judging after each, then closes the session; how many moves were
/// offered at each step.
fn played(
    bed: Bed,
    choices: &[usize],
    length: usize,
    reached: &mut Reached,
) -> Result<Vec<usize>, Box<Breached>> {
    let mut session = Session::start(bed);
    let mut words = Vec::new();
    let mut offered_counts = Vec::new();
    for at in 0..length {
        let offered = session.ledger.offered();
        let Some(step) = offered.get(choices.get(at).copied().unwrap_or(0)).copied() else {
            break;
        };
        offered_counts.push(offered.len());
        moved(&mut session, step, &mut words, reached)?;
    }
    closed(session, &mut words, reached)?;
    reached.add(Count::Sessions, 1);
    Ok(offered_counts)
}

/// The fixed session of `moves` on `bed`, played by the walk's own code,
/// each move one the walk offers where it is played, and closed as the
/// walk closes its sessions.
pub fn session(bed: Bed, moves: &[Move]) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let mut session = Session::start(bed);
    let mut words = Vec::new();
    for step in moves {
        assert!(
            session.ledger.offered().contains(step),
            "{WALK}: \"{step}\" is not offered after {words:?}"
        );
        moved(&mut session, *step, &mut words, &mut reached)?;
    }
    closed(session, &mut words, &mut reached)?;
    reached.add(Count::Sessions, 1);
    Ok(reached)
}

/// Plays `step`, adds it to `words`, judges after it, and counts what it
/// reached.
fn moved(
    session: &mut Session,
    step: Move,
    words: &mut Vec<String>,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    words.push(step.to_string());
    let played = session.play(step);
    let (record, core) = session.read();
    let place = Place {
        walk: WALK,
        moves: words,
        when: When::AfterMoveUndrained(words.len()),
    };
    let played = match played {
        Ok(played) => played,
        Err(panicked) => return place.judged(vec![Broken::Run(panicked)], &record),
    };
    place.judged(session.judged(&played, &record, &core), &record)?;
    reached.add(Count::MovesJudged, 1);
    reached.add(Count::DrainsJudged, u64::from(step == Move::Drain));
    counted(session, &played, &record, reached);
    Ok(())
}

/// Counts what the move `played` reached.
fn counted(session: &Session, played: &Played, record: &Reading, reached: &mut Reached) {
    let given_own = played
        .notes
        .iter()
        .filter(|noted| matches!(noted, Noted::Given { run, stamp, .. } if run == stamp));
    reached.add(Count::ProductsGivenToTheirOwnRun, given_own.count() as u64);
    if session.bed.reruns {
        return;
    }
    successors_started(&session.books, &played.before, reached);
    products_dropped(session, played, record, reached);
    notes_after_a_successor(&session.books, played, reached);
    let one_run = session.books.stamped().count() == 1;
    let at_rest = played.step == Move::Drain && !session.disturbed;
    let two_requests = at_rest && one_run && session.two_on_stamped();
    reached.add(Count::TwoRequestsOneRun, u64::from(two_requests));
    let both_answered = session.answered("st") && session.answered("c");
    let read_both = both_answered && answered_finally(&played.events, &path("rb"));
    reached.add(
        Count::ReadingResumedOnceBothWereAnswered,
        u64::from(read_both),
    );
}

/// Whether `events` told the final answer at `at`.
fn answered_finally(events: &[Event], at: &Path) -> bool {
    events.iter().any(|event| {
        matches!(event, Event::Answered { path, answer: Answer::Final(_), .. } if path == at)
    })
}

/// For each run of `Stamped` first polled in the move, each section of a
/// dropped run not yet delivered, by where it was.
fn successors_started(books: &Books, before: &Before, reached: &mut Reached) {
    let earlier = before.books.lives().len();
    let new_runs = books.stamped().filter(|life| life.ordinal.0 > earlier);
    for _ in new_runs {
        let undelivered = before.ledger.started().iter().filter(|s| !s.delivered);
        for section in undelivered {
            let dropped = books.lives()[section.run.0 - 1].ended == Some(Ended::Dropped);
            let count = match (section.which, section.waits_at()) {
                (Which::First, Some(Point::Entry)) => Count::SuccessorWhileFirstSectionAtEntry,
                (Which::First, Some(Point::AfterTheNote)) => {
                    Count::SuccessorWhileFirstSectionAfterTheNote
                }
                (Which::First, None) => Count::SuccessorWhileFirstSectionUndelivered,
                (Which::Second, Some(_)) => Count::SuccessorWhileSecondSectionWaited,
                (Which::Second, None) => continue,
            };
            reached.add(count, u64::from(dropped));
        }
    }
}

/// The boxes of first sections of dropped runs the move delivered, let go
/// in the move: their products were dropped undelivered. The kernel runs
/// sections in order, so the k-th first section made the k-th box.
fn products_dropped(session: &Session, played: &Played, record: &Reading, reached: &mut Reached) {
    let made: Vec<Thing> = record
        .events()
        .iter()
        .filter_map(|event| match event.happened {
            Happened::Made { thing, .. } => Some(thing),
            _ => None,
        })
        .collect();
    let lives = record.lives();
    let let_go_now = |thing: Thing| {
        lives.iter().any(|life| {
            life.thing == thing
                && life
                    .let_go
                    .is_some_and(|let_go| let_go.at >= played.before.record)
        })
    };
    let before = played.before.ledger.started();
    let mut firsts = 0;
    for (at, section) in session.ledger.started().iter().enumerate() {
        if section.which != Which::First {
            continue;
        }
        let delivered_now = section.delivered && before.get(at).is_some_and(|was| !was.delivered);
        let dropped = session.books.lives()[section.run.0 - 1].ended == Some(Ended::Dropped);
        let dropped_product =
            delivered_now && dropped && made.get(firsts).copied().is_some_and(let_go_now);
        reached.add(Count::ProductDroppedUndelivered, u64::from(dropped_product));
        firsts += 1;
    }
}

/// A first section of a dropped run let past the kernel's note, so that it
/// sends its stamped note, once a later run of `Stamped` started.
fn notes_after_a_successor(books: &Books, played: &Played, reached: &mut Reached) {
    let Some((section, Point::AfterTheNote)) = played.before.ledger.at_a_gate_point() else {
        return;
    };
    if played.step != Move::LetOn {
        return;
    }
    let dropped = books.lives()[section.run.0 - 1].ended == Some(Ended::Dropped);
    let succeeded = books.stamped().any(|life| life.ordinal > section.run);
    reached.add(
        Count::NoteOfADroppedRunAfterItsSuccessor,
        u64::from(dropped && succeeded),
    );
}

/// Closes the session. First a turn, and every section let through and
/// delivered, one wait at a time, with the requests still live, so that
/// what a dropped run left in flight is delivered while its successor
/// runs; then every request ended, and again every section delivered; each
/// judged as a move. Then the rest (`rested_and_dropped`).
fn closed(
    mut session: Session,
    words: &mut Vec<String>,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    moved(&mut session, Move::Turn, words, reached)?;
    played_out(&mut session, words, reached)?;
    for asking in session.ledger.live_requests() {
        moved(&mut session, Move::End(asking), words, reached)?;
    }
    played_out(&mut session, words, reached)?;
    rested_and_dropped(session, words, reached)
}

/// Lets every section through and delivers it, one wait at a time, until
/// none is left: a wait that gives a run its product may start its next.
fn played_out(
    session: &mut Session,
    words: &mut Vec<String>,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    loop {
        let step = if session.ledger.at_a_gate_point().is_some() {
            Move::LetOn
        } else if session.ledger.wait_delivers() {
            Move::Wait
        } else {
            return Ok(());
        };
        moved(session, step, words, reached)?;
    }
}

/// The end of a session with nothing in flight and no request: the
/// snapshot dropped and the events taken; a drain, a trim and a drain,
/// judged by the rules of runs and Q6; then the core's drop, Q11.
fn rested_and_dropped(
    mut session: Session,
    words: &mut Vec<String>,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    drop(session.snapshot.take());
    let host = thread::current().id();
    let place = |what| Place {
        walk: WALK,
        moves: words,
        when: When::Closing(what),
    };
    let called = catch_unwind(AssertUnwindSafe(|| {
        session.core.drain();
        session.core.trim();
        session.core.drain();
    }));
    let (record, core) = session.read();
    let closing = "every request ended, every section delivered, drained, trimmed and drained";
    if let Err(payload) = called {
        let panicked = run_rules::core_panicked(panic_text(&*payload));
        return place(closing).judged(vec![Broken::Run(panicked)], &record);
    }
    let events = session.core.take_events();
    let notes = stamped::taken_notes();
    session.moves += 1;
    session.books = session
        .books
        .after(session.moves, &notes, Runs::logged().lives());
    let mut broken = breached::in_the_end(&record, &core, host);
    let runs = session.of_runs(&notes, &events, false);
    broken.extend(runs.into_iter().map(Broken::Run));
    place(closing).judged(broken, &record)?;
    reached.add(Count::ReRuns, session.core.counters().determinism_reruns());
    let Session {
        keeper,
        core,
        world,
        watch,
        ..
    } = session;
    drop(keeper);
    drop(core);
    let record = world.record();
    let core: Vec<_> = watch.home().into_iter().collect();
    place("the core dropped").judged(breached::when_the_drop_returned(&record, &core), &record)?;
    reached.released_where_made(&record);
    Ok(())
}
