//! The holders family (design section 5, first half): one design, one box,
//! every holder named, every order of their letting go. After every move
//! and the drain that follows it, the rules of a drain and Q7 against the
//! model `HeldBy`; after the last, Q6; then the core's drop and Q11. And
//! the walk that drops a request handle without `end` in place of ending
//! it, where Q6 is met only once the core is dropped.

use std::thread;

use reify_eval_core::{
    Answer, Budget, Core, Erased, Input, InputKey, Outcome, Path, Request, Snapshot, Store,
};

use crate::every_order::orders;
use crate::held_record::{Reading, Thing};
use crate::toy::{self, BoxShape, Watch, World};
use crate::trim_kinds::{self, Referring};

use super::breached::{self, Breached, Place, When};
use super::held_by::{HeldBy, Holder, Kept, Move, Snap};
use super::reached::{Count, Reached};

const WALK: &str = "the holders family";

/// The input no node reads, which B's edit changes.
const UNREAD: &str = "unread";

/// The letting-go moves but `Trim`, each once a session.
const LETTING_GO: [Move; 7] = [
    Move::End(Snap::A),
    Move::DropValue(Snap::A),
    Move::End(Snap::B),
    Move::DropValue(Snap::B),
    Move::DropKeptAnswer,
    Move::DropTakenStore,
    Move::TakeEvents,
];

/// Where a session trims among its letting-go moves; every schedule trims
/// after the last, so that the session closes trimmed.
#[derive(Clone, Copy)]
enum Trims {
    AfterEvery,
    AfterTheLast,
    AlsoAfter(usize),
}

impl Trims {
    /// Every schedule for `count` letting-go moves: after every one, after
    /// the last only, and at each earlier place besides the last.
    fn every(count: usize) -> Vec<Trims> {
        let earlier = (0..count - 1).map(Trims::AlsoAfter);
        [Trims::AfterEvery, Trims::AfterTheLast]
            .into_iter()
            .chain(earlier)
            .collect()
    }

    fn after(self, at: usize, count: usize) -> bool {
        let last = at + 1 == count;
        match self {
            Trims::AfterEvery => true,
            Trims::AfterTheLast => last,
            Trims::AlsoAfter(earlier) => at == earlier || last,
        }
    }

    /// `letting_go` with a `Trim` after each move this schedule trims at.
    fn among(self, letting_go: &[Move]) -> Vec<Move> {
        let count = letting_go.len();
        let mut moves = Vec::new();
        for (at, step) in letting_go.iter().enumerate() {
            moves.push(*step);
            if self.after(at, count) {
                moves.push(Move::Trim);
            }
        }
        moves
    }
}

/// The sessions of the walk: the letting-go moves in every order, each
/// trimmed after every move, after the last only, and at one earlier place
/// besides the last, which turns with the order's rank, so that every
/// earlier place is walked under as many orders. (Every earlier place under
/// every order is three times the cost, and passed when it was walked.)
pub fn every_order() -> Vec<Vec<Move>> {
    let count = LETTING_GO.len();
    orders(count)
        .into_iter()
        .enumerate()
        .flat_map(|(rank, order)| {
            let letting_go: Vec<Move> = order.iter().map(|at| LETTING_GO[*at]).collect();
            let earlier = Trims::AlsoAfter(rank % (count - 1));
            [Trims::AfterEvery, Trims::AfterTheLast, earlier].map(|trims| trims.among(&letting_go))
        })
        .collect()
}

/// The sessions of the walk that drops one request handle without `end` in
/// place of ending it: for each snapshot, at each place among the other
/// letting-go moves in their order here, under every schedule of trims.
pub fn forgetting_a_request() -> Vec<Vec<Move>> {
    let schedules = Trims::every(LETTING_GO.len());
    let mut sessions = Vec::new();
    for snap in Snap::BOTH {
        let others: Vec<Move> = LETTING_GO
            .into_iter()
            .filter(|step| *step != Move::End(snap))
            .collect();
        for at in 0..=others.len() {
            let mut letting_go = others.clone();
            letting_go.insert(at, Move::Forget(snap));
            sessions.extend(schedules.iter().map(|trims| trims.among(&letting_go)));
        }
    }
    sessions
}

/// The letting-go moves in every order whose last move is `last`, each
/// move followed by a trim: the walk in which the host keeps the answer of
/// `rf` and lets it go last, so that the box is last held through the
/// result that refers to it.
pub fn every_order_ending_with(last: Move) -> Vec<Vec<Move>> {
    orders(LETTING_GO.len())
        .into_iter()
        .map(|order| order.iter().map(|at| LETTING_GO[*at]).collect::<Vec<_>>())
        .filter(|letting_go| letting_go.last() == Some(&last))
        .map(|letting_go| with_a_trim_after_each(&letting_go))
        .collect()
}

/// `letting_go` with a `Trim` after each move.
pub fn with_a_trim_after_each(letting_go: &[Move]) -> Vec<Move> {
    Trims::AfterEvery.among(letting_go)
}

/// Plays each of `sessions` on a fresh core, judged against the model that
/// starts as `start`, until the first breach.
pub fn walk(sessions: &[Vec<Move>], start: HeldBy) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    for moves in sessions {
        played(moves, start, &mut reached)?;
    }
    Ok(reached)
}

/// Root scope r: `sh = shape(side)`; two identical instances `i1` and `i2`,
/// each `scope { s = shape(side) }`; `rf = refers(sh)`; `ms = measure(sh)`.
fn design() -> Vec<(InputKey, Input)> {
    let instance = || toy::members([("s", toy::shape("side"))]);
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named(UNREAD, 0_i64),
        toy::named("i1.members", instance()),
        toy::named("i2.members", instance()),
    ];
    inputs.extend(toy::root_scope(
        "r",
        toy::members([
            ("sh", toy::shape("side")),
            ("i1", toy::scope("i1.members")),
            ("i2", toy::scope("i2.members")),
            ("rf", trim_kinds::refers(toy::sibling(&["sh"]))),
            ("ms", toy::measure(toy::sibling(&["sh"]))),
        ]),
    ));
    inputs
}

fn every_path() -> Vec<Path> {
    let steps: [&[&str]; 8] = [
        &[],
        &["sh"],
        &["i1"],
        &["i1", "s"],
        &["i2"],
        &["i2", "s"],
        &["rf"],
        &["ms"],
    ];
    steps.iter().map(|steps| toy::below("r", steps)).collect()
}

/// A core at rest with every holder of the shape's box holding it. The
/// families past the core and of a dead kernel start from it too.
pub struct Session {
    pub core: Core,
    pub world: World,
    pub watch: Watch,
    snapshots: [Option<Snapshot>; 2],
    requests: [Option<Request>; 2],
    pub kept_answer: Option<Answer<Erased>>,
    pub taken_store: Option<Store>,
    pub the_box: Thing,
}

impl Session {
    /// Every path answered on A and on B, the answer of `kept` kept, a
    /// store taken, and B's events left untaken. The core can also run the
    /// kind that kills its kernel.
    pub fn set_up(kept: Kept) -> Self {
        let (watch, world) = (Watch::default(), World::default());
        let kinds = trim_kinds::with_shapes_from().kind::<toy::Dies>();
        let kinds = kinds.expect("the dying kind's id is its own");
        let mut core = toy::ungated_in(kinds, &watch, &world);
        let paths = every_path();
        let a = core.snapshot(design());
        let on_a = core.evaluate(&a, toy::demand(&paths), Budget::unlimited());
        core.run();
        let kept_path = toy::below("r", &[kept_member(kept)]);
        let kept_answer = toy::answer_at(&core.take_events(), &on_a, &kept_path);
        let b = toy::edited(&a, [toy::named(UNREAD, 1_i64)]);
        let on_b = core.evaluate(&b, toy::demand(&paths), Budget::unlimited());
        core.run();
        let taken_store = core.selected_store(|_| true);
        core.drain();
        let the_box = box_of(&kept_answer);
        Self {
            core,
            world,
            watch,
            snapshots: [Some(a), Some(b)],
            requests: [Some(on_a), Some(on_b)],
            kept_answer: Some(kept_answer),
            taken_store: Some(taken_store),
            the_box,
        }
    }

    /// Plays `step`, then drains.
    pub fn play(&mut self, step: Move) {
        match step {
            Move::End(snap) => {
                let request = self.requests[snap.index()].take();
                self.core.end(request.expect("a request is ended once"));
            }
            Move::Forget(snap) => drop(self.requests[snap.index()].take()),
            Move::DropValue(snap) => drop(self.snapshots[snap.index()].take()),
            Move::DropKeptAnswer => drop(self.kept_answer.take()),
            Move::DropTakenStore => drop(self.taken_store.take()),
            Move::TakeEvents => drop(self.core.take_events()),
            Move::Trim => self.core.trim(),
        }
        self.core.drain();
    }

    /// The record, and the kernel's thread, read after it.
    pub fn read(&self) -> (Reading, Vec<thread::ThreadId>) {
        let record = self.world.record();
        (record, self.watch.home().into_iter().collect())
    }
}

fn kept_member(kept: Kept) -> &'static str {
    match kept {
        Kept::Shape => "sh",
        Kept::Refers => "rf",
    }
}

/// The box the kept answer's shape lives in, directly or through the
/// result that refers to it.
fn box_of(answer: &Answer<Erased>) -> Thing {
    if let Answer::Final(Outcome::Value(referring)) = answer.clone().downcast::<Referring>() {
        return Thing(referring.0.handle.0);
    }
    match answer.clone().downcast::<BoxShape>() {
        Answer::Final(Outcome::Value(shape)) => Thing(shape.handle.0),
        other => panic!("the kept answer is a final shape or refers to one, not {other:?}"),
    }
}

fn held(record: &Reading, thing: Thing) -> bool {
    record.held().contains(&thing)
}

/// Plays `moves` from the setup, judging each against the model that
/// starts as `start`, then closes the session, counting what it reached.
fn played(moves: &[Move], start: HeldBy, reached: &mut Reached) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    let words: Vec<String> = moves.iter().map(Move::to_string).collect();
    let mut session = Session::set_up(start.kept());
    let (record, core) = session.read();
    let broken = breached::held_otherwise(&record, &core, session.the_box, &start.holders());
    place(&words, When::AfterSetUp).judged(broken, &record)?;
    reached.add(Count::BoxesMadeAtSetUp, record.lives().len() as u64);

    let mut followed = Followed::from(start, held(&record, session.the_box));
    for (at, step) in moves.iter().enumerate() {
        session.play(*step);
        let model = followed.model.after(*step);
        let (record, core) = session.read();
        let mut broken = breached::after_the_step(&record, &core, host, true);
        broken.extend(breached::held_otherwise(
            &record,
            &core,
            session.the_box,
            &model.holders(),
        ));
        place(&words, When::AfterMove(at + 1)).judged(broken, &record)?;
        reached.add(Count::MovesJudged, 1);
        reached.add(Count::DrainsJudged, 1);
        reached.add(Count::JudgedByQ7, 1);
        followed.moved(*step, model, held(&record, session.the_box), reached);
    }
    closed(session, &followed, &words, reached)
}

fn place(words: &[String], when: When) -> Place<'_> {
    Place {
        walk: WALK,
        moves: words,
        when,
    }
}

/// Closes a session whose moves were all played: Q6, unless a request
/// handle was dropped without `end`; then the core's drop, Q11 and Q6.
fn closed(
    session: Session,
    followed: &Followed,
    words: &[String],
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    let (record, core) = session.read();
    let forgotten = followed.model.forgotten();
    match forgotten {
        None => place(words, When::Closing("trimmed and drained"))
            .judged(breached::in_the_end(&record, &core, host), &record)?,
        Some(snap) => {
            let host_holders: Vec<Holder> = followed
                .model
                .holders()
                .into_iter()
                .filter(|holder| holder.let_go_by_the_host())
                .collect();
            let outlived =
                held(&record, session.the_box) && host_holders == [Holder::IndexOf(snap)];
            reached.add(Count::OutlivedEveryOtherHolder, u64::from(outlived));
        }
    }
    let Session {
        core, world, watch, ..
    } = session;
    drop(core);
    let record = world.record();
    let core: Vec<_> = watch.home().into_iter().collect();
    place(words, When::Closing("the core dropped"))
        .judged(breached::when_the_drop_returned(&record, &core), &record)?;
    let by_the_drop = followed.held && forgotten.is_some();
    reached.add(Count::LastHeldByAForgottenRequest, u64::from(by_the_drop));
    reached.released_where_made(&record);
    reached.add(Count::Sessions, 1);
    Ok(())
}

/// The box followed through a session: the model of who holds it, whether
/// the record shows it held, and the last holder a host's move let go.
struct Followed {
    model: HeldBy,
    held: bool,
    last_let_go_by_the_host: Option<Holder>,
}

impl Followed {
    fn from(model: HeldBy, held: bool) -> Self {
        Self {
            model,
            held,
            last_let_go_by_the_host: None,
        }
    }

    /// Follows the box past `step`, after which `model` is the model and
    /// the record shows it `held` or not; counts how it was let go there.
    fn moved(&mut self, step: Move, model: HeldBy, held: bool, reached: &mut Reached) {
        let after = model.let_go_by_the_host();
        let gone = self
            .model
            .let_go_by_the_host()
            .into_iter()
            .find(|holder| !after.contains(holder));
        self.last_let_go_by_the_host = gone.or(self.last_let_go_by_the_host);
        if self.held && !held {
            self.count_let_go(step, &model, reached);
        }
        (self.model, self.held) = (model, held);
    }

    /// Counts how the box was let go at `step`, after which `model` is the
    /// model: by a trim, with the `refers` result or not, and the last
    /// holder a host's move had let go.
    fn count_let_go(&self, step: Move, model: &HeldBy, reached: &mut Reached) {
        if step == Move::Trim {
            reached.add(Count::LetGoByATrim, 1);
            let together = self.model.stores_refers() && !model.stores_refers();
            reached.add(Count::RefersAndShapeInOneTrim, u64::from(together));
        }
        let last = match self.last_let_go_by_the_host {
            Some(Holder::IndexOf(Snap::A)) => Count::LastHeldByTheIndexOfA,
            Some(Holder::IndexOf(Snap::B)) => Count::LastHeldByTheIndexOfB,
            Some(Holder::KeptAnswer) if model.kept() == Kept::Refers => {
                Count::LastHeldThroughTheRefersResult
            }
            Some(Holder::KeptAnswer) => Count::LastHeldByTheKeptAnswer,
            Some(Holder::TakenStore) => Count::LastHeldByTheTakenStore,
            Some(Holder::Events) => Count::LastHeldByTheEvents,
            _ => return,
        };
        reached.add(last, 1);
    }
}
