//! A second resource type on one core: a lathe of the
//! check's own, with a record of its own, beside the toy kernel. A box and
//! a part are made, then let go in both orders, each followed by a trim and
//! a drain: each is released once on the thread that made it (Q3, and Q4
//! on both records), and both resources are torn down by the core's drop
//! (Q11). A release sent to a thread of the other type would not show as a
//! release on the wrong thread: the downcast fails there and kills that
//! resource, which shows as Q4 or as a drain that does not return.

use std::sync::{Arc, OnceLock};
use std::thread::{self, ThreadId};

use reify_eval_core::{
    Budget, Core, Cx, Declaration, Kind, KindId, Outcome, OutsideEngine, Produced, Release,
    Request, Section, Snapshot,
};

use crate::held_record::{Reading, Record, Thing, Witnessed};
use crate::toy::{self, Watch, World};

use super::breached::{self, Breached, Place, When};
use super::reached::{Count, Reached};

const WALK: &str = "the family of two resource types";

/// What the lathe keeps under its record's lock: how many parts it made.
#[derive(Default)]
struct Parts {
    made: u32,
}

/// A resource of a second type, which makes numbered parts.
struct Lathe {
    record: Record<Parts>,
    home: ThreadId,
}

impl Lathe {
    fn make(&mut self, section: &Section<Lathe>) -> Witnessed<Lathe, Part> {
        let mut parts = self.record.lock();
        parts.made += 1;
        let made = parts.made;
        let held = section.hold(Part(made));
        parts.note_made(Thing(made), None, held)
    }
}

impl Drop for Lathe {
    fn drop(&mut self) {
        self.record.lock().note_torn_down(self.home);
    }
}

#[derive(Debug)]
struct Part(u32);

impl Release<Lathe> for Part {
    fn release(self, lathe: &mut Lathe) {
        lathe.record.lock().note_released(Thing(self.0));
    }
}

/// Makes a part on the lathe.
struct MakePart;

impl Kind for MakePart {
    type Out = Witnessed<Lathe, Part>;
    const ID: KindId = KindId("released_once.make_part");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Self::Out> {
        let part = cx
            .exclusive(|lathe: &mut Lathe, section| lathe.make(section))
            .await;
        Produced::Deterministic(Outcome::of(part))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// One of the two things: the toy kernel's box, or the lathe's part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Made {
    TheBox,
    ThePart,
}

impl Made {
    fn index(self) -> usize {
        match self {
            Made::TheBox => 0,
            Made::ThePart => 1,
        }
    }
}

impl std::fmt::Display for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Made::TheBox => write!(f, "the box"),
            Made::ThePart => write!(f, "the part"),
        }
    }
}

/// A core with the toy kernel and the lathe, and a request on a snapshot
/// of its own for each thing.
struct Session {
    core: Core,
    world: World,
    watch: Watch,
    lathe_record: Record<Parts>,
    lathe_home: Arc<OnceLock<ThreadId>>,
    held: [Option<(Request, Snapshot)>; 2],
}

impl Session {
    fn set_up() -> Self {
        let (watch, world) = (Watch::default(), World::default());
        let kinds = toy::with_toys().kind::<MakePart>().expect("distinct kinds");
        let mut core = toy::ungated_in(kinds, &watch, &world);
        let lathe_record = Record::<Parts>::default();
        let lathe_home = Arc::new(OnceLock::new());
        let (record, home) = (lathe_record.clone(), Arc::clone(&lathe_home));
        core.add_resource(move || {
            let made_on = *home.get_or_init(|| thread::current().id());
            let lathe = Lathe {
                record,
                home: made_on,
            };
            (lathe, OutsideEngine::none())
        });
        let on_box = core.snapshot([
            toy::named("side", 2_i64),
            toy::root("box", toy::shape("side")),
        ]);
        let on_part = core.snapshot([toy::root("part", Declaration::new(MakePart::ID))]);
        let the_box = core.evaluate(&on_box, toy::roots(&["box"]), Budget::unlimited());
        let the_part = core.evaluate(&on_part, toy::roots(&["part"]), Budget::unlimited());
        core.run();
        drop(core.take_events());
        Self {
            core,
            world,
            watch,
            lathe_record,
            lathe_home,
            held: [Some((the_box, on_box)), Some((the_part, on_part))],
        }
    }

    /// Ends the request for `thing`, drops its snapshot's value, trims and
    /// drains.
    fn let_go(&mut self, thing: Made) {
        let (request, snapshot) = self.held[thing.index()].take().expect("let go once");
        self.core.end(request);
        drop(snapshot);
        self.core.trim();
        self.core.drain();
    }

    /// Each resource's record with its thread.
    fn records(&self) -> [(Reading, Vec<ThreadId>); 2] {
        let toy = (self.world.record(), self.watch.home().into_iter().collect());
        let lathe = self.lathe_record.reading();
        let lathe = (lathe, self.lathe_home.get().copied().into_iter().collect());
        [toy, lathe]
    }
}

pub fn walk() -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    for first in [Made::TheBox, Made::ThePart] {
        played(first, &mut reached)?;
    }
    Ok(reached)
}

fn played(first: Made, reached: &mut Reached) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    let order = match first {
        Made::TheBox => [Made::TheBox, Made::ThePart],
        Made::ThePart => [Made::ThePart, Made::TheBox],
    };
    let words: Vec<String> = order
        .iter()
        .map(|thing| {
            format!("let go of {thing}: end its request, drop its snapshot's value, trim, drain")
        })
        .collect();
    let place = |when| Place {
        walk: WALK,
        moves: &words,
        when,
    };
    let mut session = Session::set_up();
    for (at, thing) in order.into_iter().enumerate() {
        session.let_go(thing);
        for (record, kernel) in session.records() {
            let broken = breached::after_the_step(&record, &kernel, host, true);
            place(When::AfterMove(at + 1)).judged(broken, &record)?;
        }
        reached.add(Count::DrainsJudged, 1);
    }
    for (record, kernel) in session.records() {
        place(When::Closing("trimmed and drained"))
            .judged(breached::in_the_end(&record, &kernel, host), &record)?;
    }
    let Session {
        core,
        world,
        watch,
        lathe_record,
        lathe_home,
        ..
    } = session;
    drop(core);
    let toy = (world.record(), watch.home().into_iter().collect::<Vec<_>>());
    let lathe = (
        lathe_record.reading(),
        lathe_home.get().copied().into_iter().collect(),
    );
    reached.released_where_made(&toy.0);
    reached.add(
        Count::ReleasedOnTheSecondResourcesThread,
        released_count(&lathe.0),
    );
    for (record, kernel) in [toy, lathe] {
        place(When::Closing("the core dropped"))
            .judged(breached::when_the_drop_returned(&record, &kernel), &record)?;
    }
    reached.add(Count::Sessions, 1);
    Ok(())
}

/// How many things `record` shows released on the thread that made them.
fn released_count(record: &Reading) -> u64 {
    let mut reached = Reached::default();
    reached.released_where_made(record);
    reached.of(Count::ReleasedOnItsKernelsThread)
}
