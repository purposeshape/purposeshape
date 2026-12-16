//! The in-flight walk (design section 5, second half): on a gated toy
//! kernel, a node of `Carries` over two shapes, every sequence of the
//! host's moves up to a length, each move offered only where the walk's own
//! model (`Flight`) says it cannot block for ever. After every move the
//! rules of any step, and after each `Drain` those of a drain; no Q7. The
//! walk takes and drops the events after every move, so that it sees each
//! intermediate answer and keeps no answer. Each session closes by letting
//! every started section through, ending every request, dropping the
//! snapshot, a drain, a trim and a drain: Q6; then the core's drop: Q11.

use std::thread::{self, ThreadId};

use reify_eval_core::{
    Answer, Budget, Core, Event, Input, InputKey, Outcome, Path, Request, Snapshot,
};

use crate::held_record::{Happened, Reading};
use crate::toy::{self, GateKeeper, Watch, World};

use super::breached::{self, Breached, Place, When};
use super::carries::{self, Carried, Carries, Noted, Phase};
use super::flight::{Asking, Flight, Move, Owner, Seen};
use super::reached::{Count, Reached};

const WALK: &str = "the in-flight walk";

/// Root scope r: `a` and `b`, shapes of sides 2 and 3, and `c`, a
/// `Carries` of both.
fn design() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side.a", 2_i64), toy::named("side.b", 3_i64)];
    inputs.extend(toy::root_scope(
        "r",
        toy::members([
            ("a", toy::shape("side.a")),
            ("b", toy::shape("side.b")),
            (
                "c",
                carries::carries(toy::sibling(&["a"]), toy::sibling(&["b"])),
            ),
        ]),
    ));
    inputs
}

fn path(member: &str) -> Path {
    toy::below("r", &[member])
}

/// A body that holds its boxes across its own section and comes back from
/// it: both shapes made and delivered, `Carries`'s section let through and
/// delivered.
pub const ACROSS_ITS_SECTION: [Move; 8] = [
    Move::Open(Asking::Carries),
    Move::Turn,
    Move::LetThrough,
    Move::LetThrough,
    Move::Wait,
    Move::Wait,
    Move::LetThrough,
    Move::Wait,
];

/// `Carries`'s section, queued at the gate, let through to use its boxes
/// once its request was ended.
pub const USED_ONCE_EVERY_REQUEST_ENDED: [Move; 8] = [
    Move::Open(Asking::Carries),
    Move::Turn,
    Move::LetThrough,
    Move::LetThrough,
    Move::Wait,
    Move::Wait,
    Move::End(Asking::Carries),
    Move::LetThrough,
];

/// Every sequence of at most `length` moves, each played from a fresh core,
/// until the first breach.
pub fn walk(length: usize) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let mut choices: Vec<usize> = Vec::new();
    loop {
        let offered = played(&choices, length, &mut reached)?;
        choices.resize(offered.len(), 0);
        while let Some(last) = choices.pop() {
            if last + 1 < offered[choices.len()] {
                choices.push(last + 1);
                break;
            }
        }
        if choices.is_empty() {
            return Ok(reached);
        }
    }
}

/// A gated core with the design's snapshot, and what the host holds. The
/// family past the core drops it from where a session left it.
pub struct Session {
    pub core: Core,
    pub keeper: GateKeeper,
    pub world: World,
    pub watch: Watch,
    snapshot: Option<Snapshot>,
    requests: [Option<Request>; 2],
    pub flight: Flight,
}

impl Session {
    fn start() -> Self {
        let (watch, world) = (Watch::default(), World::default());
        let builder = toy::with_every_kind()
            .kind::<Carries>()
            .expect("Carries's id is not a toy kind's");
        let (mut core, keeper) = toy::gated_in(builder, &watch, &world);
        let snapshot = core.snapshot(design());
        drop(carries::taken_notes());
        Self {
            core,
            keeper,
            world,
            watch,
            snapshot: Some(snapshot),
            requests: [None, None],
            flight: Flight::start(),
        }
    }

    /// Plays `step`, takes the events, and advances the walk's model by
    /// what it was seen to do.
    fn play(&mut self, step: Move) -> Played {
        let record_before = self.world.record().events().len();
        let flight_before = self.flight.clone();
        match step {
            Move::Open(asking) => {
                let at = match asking {
                    Asking::Carries => path("c"),
                    Asking::Shape => path("a"),
                };
                let snapshot = self.snapshot.as_ref().expect("opened on a held snapshot");
                let request = self
                    .core
                    .evaluate(snapshot, toy::demand([&at]), Budget::unlimited());
                self.requests[asking.index()] = Some(request);
            }
            Move::End(asking) => {
                let request = self.requests[asking.index()].take();
                self.core.end(request.expect("a live request is ended"));
            }
            Move::Turn => {
                self.core.turn();
            }
            Move::LetThrough => self.let_through(),
            Move::Wait => {
                self.core.wait();
            }
            Move::Drain => self.core.drain(),
            Move::Trim => self.core.trim(),
            Move::DropSnapshot => drop(self.snapshot.take()),
        }
        let events = self.core.take_events();
        let notes = carries::taken_notes();
        let sections = usize::try_from(self.core.counters().sections()).expect("fits");
        self.flight = self.flight.after(
            step,
            &Seen {
                sections,
                notes: &notes,
            },
        );
        Played {
            step,
            flight_before,
            record_before,
            shown_carried: events.iter().map(boxes_shown).sum(),
            notes,
        }
    }

    /// Lets the section at the gate through, and waits until the record
    /// shows it ran: a shape's box made, or a first use by `Carries`.
    fn let_through(&self) {
        let owner = self
            .flight
            .at_the_gate()
            .expect("a section waits at the gate");
        let earlier = self.flight.let_through_of(owner);
        self.keeper.let_one_through();
        self.world.wait_until(|record| match owner {
            Owner::Shape => happened(record, is_made) > earlier,
            Owner::Carries => happened(record, is_used) > 2 * earlier,
        });
    }

    /// The record, and the kernel's thread, read after it.
    pub fn read(&self) -> (Reading, Vec<ThreadId>) {
        let record = self.world.record();
        (record, self.watch.home().into_iter().collect())
    }

    /// Whether exactly one of the shapes `Carries` reads has its answer in
    /// the snapshot.
    fn one_shape_answered(&self) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let answered = ["a", "b"]
            .into_iter()
            .filter(|member| !self.core.reads(snapshot, &path(member)).is_empty());
        answered.count() == 1
    }
}

/// What one move did, for counting what it reached.
struct Played {
    step: Move,
    flight_before: Flight,
    record_before: usize,
    /// The boxes the intermediate answers of `Carries` it showed hold.
    shown_carried: u64,
    notes: Vec<Noted>,
}

fn is_made(happened: &Happened) -> bool {
    matches!(happened, Happened::Made { .. })
}

fn is_used(happened: &Happened) -> bool {
    matches!(happened, Happened::Used { .. })
}

fn happened(record: &Reading, kind: fn(&Happened) -> bool) -> usize {
    record
        .events()
        .iter()
        .filter(|event| kind(&event.happened))
        .count()
}

/// The boxes `event` shows held by an intermediate answer of `Carries`:
/// a partial, with no volume yet.
fn boxes_shown(event: &Event) -> u64 {
    let Event::Answered {
        answer: Answer::Intermediate(outcome),
        path: at,
        ..
    } = event
    else {
        return 0;
    };
    match outcome.clone().downcast::<Carried>() {
        Outcome::Value(carried) if *at == path("c") && carried.volume.is_none() => {
            carried.boxes.len() as u64
        }
        _ => 0,
    }
}

/// Plays the sequence `choices` picks among the moves offered, extended by
/// the first offered move up to `length` moves or until none is offered,
/// judging after each, then closes the session; how many moves were
/// offered at each step.
fn played(
    choices: &[usize],
    length: usize,
    reached: &mut Reached,
) -> Result<Vec<usize>, Box<Breached>> {
    let mut session = Session::start();
    let mut words: Vec<String> = Vec::new();
    let mut offered_counts = Vec::new();
    for at in 0..length {
        let offered = session.flight.offered();
        let Some(step) = offered.get(choices.get(at).copied().unwrap_or(0)).copied() else {
            break;
        };
        offered_counts.push(offered.len());
        moved(&mut session, step, &mut words, reached)?;
    }
    closed(session, &words, thread::current().id(), reached)?;
    reached.add(Count::Sessions, 1);
    Ok(offered_counts)
}

/// The fixed session of `moves`, played by the walk's own code and closed
/// as the walk closes its sessions.
pub fn session(moves: &[Move]) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let (session, words) = after(moves, &mut reached)?;
    closed(session, &words, thread::current().id(), &mut reached)?;
    reached.add(Count::Sessions, 1);
    Ok(reached)
}

/// A session that played `moves`, judged and counted after each, and the
/// moves in words. Each move must be one the walk offers where it is
/// played.
pub fn after(
    moves: &[Move],
    reached: &mut Reached,
) -> Result<(Session, Vec<String>), Box<Breached>> {
    let mut session = Session::start();
    let mut words: Vec<String> = Vec::new();
    for step in moves {
        assert!(
            session.flight.offered().contains(step),
            "{WALK}: \"{step}\" is not offered after {words:?}"
        );
        moved(&mut session, *step, &mut words, reached)?;
    }
    Ok((session, words))
}

/// Plays `step`, adds it to `words`, judges the record after it, and counts
/// what it reached.
fn moved(
    session: &mut Session,
    step: Move,
    words: &mut Vec<String>,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    words.push(step.to_string());
    let played = session.play(step);
    let (record, core) = session.read();
    let drained = step == Move::Drain;
    let broken = breached::after_the_step(&record, &core, host, drained);
    let place = Place {
        walk: WALK,
        moves: words,
        when: When::AfterMove(words.len()),
    };
    place.judged(broken, &record)?;
    reached.add(Count::MovesJudged, 1);
    reached.add(Count::DrainsJudged, u64::from(drained));
    count_holders(session, &played, &record, reached);
    Ok(())
}

/// Counts the holders the move `played` showed a box held by, or let go.
fn count_holders(session: &Session, played: &Played, record: &Reading, reached: &mut Reached) {
    let flight = &session.flight;
    let waiting = flight.carries() == Some(Phase::Reading) && session.one_shape_answered();
    reached.add(Count::HeldByAReadingWaitingOnTheOther, u64::from(waiting));
    reached.add(Count::HeldByAnIntermediateAnswer, played.shown_carried);
    let back = played
        .notes
        .contains(&Noted::Reached(Phase::BackFromItsSection));
    reached.add(Count::HeldByABodyAcrossItsSection, u64::from(back));
    reached.add(
        Count::HeldByAQueuedSectionClosure,
        u64::from(flight.carries_queued()),
    );
    let dropped_waiting = played
        .notes
        .contains(&Noted::Dropped(Phase::AwaitingItsSection))
        && played.flight_before.carries_queued();
    reached.add(
        Count::BodyDroppedWhileItsSectionWaited,
        u64::from(dropped_waiting),
    );
    let used_unasked = played.step == Move::LetThrough
        && played.flight_before.at_the_gate() == Some(Owner::Carries)
        && !flight.any_live();
    reached.add(Count::UsedAfterEveryRequestEnded, u64::from(used_unasked));
    let undelivered = products_dropped(flight, played, record);
    reached.add(Count::ProductDroppedUndelivered, undelivered);
}

/// How many boxes made by the shape sections the move delivered it let
/// go: their products were dropped undelivered, since a delivered shape is
/// stored and only a trim lets the store's results go.
fn products_dropped(flight: &Flight, played: &Played, record: &Reading) -> u64 {
    let made: Vec<_> = record
        .events()
        .iter()
        .filter_map(|event| match event.happened {
            Happened::Made { thing, .. } => Some(thing),
            _ => None,
        })
        .collect();
    let lives = record.lives();
    let delivered = flight.delivered_since(&played.flight_before);
    let let_go_now = delivered
        .map(|place| flight.section(place))
        .filter(|(owner, _)| *owner == Owner::Shape)
        .filter_map(|(_, earlier)| made.get(earlier))
        .filter(|thing| {
            lives.iter().any(|life| {
                life.thing == **thing
                    && life
                        .let_go
                        .is_some_and(|let_go| let_go.at >= played.record_before)
            })
        });
    let_go_now.count() as u64
}

/// Closes the session: every started section let through, every request
/// ended, the snapshot dropped, the events taken; a drain, so that no
/// section still runs and its closure no longer holds its boxes when the
/// store is trimmed; a trim and a drain, Q6; then the core's drop, Q11.
fn closed(
    mut session: Session,
    words: &[String],
    host: ThreadId,
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    while session.flight.at_the_gate().is_some() {
        session.play(Move::LetThrough);
    }
    for asking in session.flight.live() {
        session.play(Move::End(asking));
    }
    drop(session.snapshot.take());
    drop(session.core.take_events());
    session.core.drain();
    session.core.trim();
    session.core.drain();
    let place = |what| Place {
        walk: WALK,
        moves: words,
        when: When::Closing(what),
    };
    let (record, core) = session.read();
    place("every section let through, every request ended, drained, trimmed and drained")
        .judged(breached::in_the_end(&record, &core, host), &record)?;
    let Session {
        core,
        keeper,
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
