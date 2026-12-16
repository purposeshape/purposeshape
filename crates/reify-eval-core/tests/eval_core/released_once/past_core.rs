//! Past the core (design section 6, rules Q9 and Q11): from the holders
//! family's setup, the core dropped or turned into a store, and the
//! holders left outside it let go, in every order and with the core's end
//! at every place among them, on a live kernel and on one a section
//! killed. Where the model says a holder outside was the box's last, the
//! walk waits on the record for the kernel's teardown and judges the box
//! released once on its thread before it, unless the kernel died; where
//! the core's end came last, Q11 is judged as soon as the drop returns.
//! And two drops of a gated core from the in-flight walk: with `Carries`'s
//! section queued at the gate, its closure the boxes' last holder; and with
//! a section's product taken in by a turn but not delivered.

use std::thread::{self, ThreadId};

use reify_eval_core::{Answer, Core, Erased, Event, Store};

use crate::every_order::orders;
use crate::held_record::{Reading, Thing};
use crate::toy::{GateKeeper, Watch, World};

use super::breached::{self, Breached, Place, When};
use super::dead;
use super::flight::{Asking, Move as FlightMove};
use super::held_by::{Holder, Kept};
use super::holders::Session;
use super::in_flight;
use super::reached::{Count, Reached};
use super::rules;

const WALK: &str = "the family past the core";

/// How the core ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Dropped,
    IntoStore,
}

/// A step of a session past the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The core dropped, or turned into a store, as the session's `Ending`
    /// says.
    CoreEnds,
    /// A holder outside the core let go.
    LetGo(Holder),
}

/// One session: how the core ends, whether its kernel died first, whether
/// the host took the events before the end, and the steps in order.
#[derive(Clone, Debug)]
pub struct Plan {
    pub ending: Ending,
    pub dies: bool,
    pub events_taken: bool,
    pub steps: Vec<Step>,
}

impl Plan {
    fn words(&self) -> Vec<String> {
        let mut words = Vec::new();
        if self.dies {
            words.push("kill the kernel".to_string());
        }
        if self.events_taken {
            words.push("take the events and keep them".to_string());
        }
        words.extend(self.steps.iter().map(|step| match step {
            Step::CoreEnds if self.ending == Ending::Dropped => "drop the core".to_string(),
            Step::CoreEnds => "turn the core into a store".to_string(),
            Step::LetGo(holder) => format!("drop {holder}"),
        }));
        words
    }
}

/// Every session: each ending, on a live and on a dead kernel, with the
/// events taken or left in the core; the holders outside and the core's
/// end in every order, the store `into_store` gave let go after it.
pub fn every_order() -> Vec<Plan> {
    let mut plans = Vec::new();
    for ending in [Ending::Dropped, Ending::IntoStore] {
        for dies in [false, true] {
            for events_taken in [true, false] {
                let mut steps = vec![
                    Step::CoreEnds,
                    Step::LetGo(Holder::KeptAnswer),
                    Step::LetGo(Holder::TakenStore),
                ];
                if events_taken {
                    steps.push(Step::LetGo(Holder::TakenEvents));
                }
                if ending == Ending::IntoStore {
                    steps.push(Step::LetGo(Holder::GivenStore));
                }
                let given_after_the_end = |order: &Vec<usize>| {
                    let at = |step| order.iter().position(|place| steps[*place] == step);
                    let ends = at(Step::CoreEnds);
                    at(Step::LetGo(Holder::GivenStore)).is_none_or(|given| Some(given) > ends)
                };
                plans.extend(
                    orders(steps.len())
                        .into_iter()
                        .filter(given_after_the_end)
                        .map(|order| Plan {
                            ending,
                            dies,
                            events_taken,
                            steps: order.iter().map(|place| steps[*place]).collect(),
                        }),
                );
            }
        }
    }
    plans
}

/// What the host holds of the box outside the core, and the core while it
/// lives.
struct Outside {
    core: Option<Core>,
    world: World,
    watch: Watch,
    the_box: Thing,
    kept_answer: Option<Answer<Erased>>,
    taken_store: Option<Store>,
    taken_events: Option<Vec<Event>>,
    given_store: Option<Store>,
}

impl Outside {
    /// The holders family's setup, its kernel killed if `dies`, the events
    /// taken if `events_taken`; the snapshots' values and the requests are
    /// left to the core, whose end lets them go.
    fn set_up(dies: bool, events_taken: bool) -> Self {
        let mut session = Session::set_up(Kept::Shape);
        if dies {
            dead::kill(&mut session.core);
            session.core.drain();
        }
        let taken_events = events_taken.then(|| session.core.take_events());
        let Session {
            core,
            world,
            watch,
            kept_answer,
            taken_store,
            the_box,
            ..
        } = session;
        Self {
            core: Some(core),
            world,
            watch,
            the_box,
            kept_answer,
            taken_store,
            taken_events,
            given_store: None,
        }
    }

    fn play(&mut self, step: Step, ending: Ending) {
        match step {
            Step::CoreEnds => {
                let core = self.core.take().expect("the core ends once");
                match ending {
                    Ending::Dropped => drop(core),
                    Ending::IntoStore => self.given_store = Some(core.into_store()),
                }
            }
            Step::LetGo(Holder::KeptAnswer) => drop(self.kept_answer.take()),
            Step::LetGo(Holder::TakenStore) => drop(self.taken_store.take()),
            Step::LetGo(Holder::TakenEvents) => drop(self.taken_events.take()),
            Step::LetGo(Holder::GivenStore) => drop(self.given_store.take()),
            Step::LetGo(holder) => panic!("no session past the core holds by {holder}"),
        }
        if let Some(core) = &mut self.core {
            core.drain();
        }
    }

    /// The holders of the box: the core while it lives, and each holder
    /// outside it the host still keeps.
    fn holders(&self) -> Vec<Holder> {
        [
            (self.core.is_some(), Holder::TheCore),
            (self.kept_answer.is_some(), Holder::KeptAnswer),
            (self.taken_store.is_some(), Holder::TakenStore),
            (self.taken_events.is_some(), Holder::TakenEvents),
            (self.given_store.is_some(), Holder::GivenStore),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, holder)| holder)
        .collect()
    }

    fn kernel(&self) -> Vec<ThreadId> {
        self.watch.home().into_iter().collect()
    }
}

pub fn walk(plans: &[Plan]) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    for plan in plans {
        played(plan, &mut reached)?;
    }
    Ok(reached)
}

fn place(words: &[String], when: When) -> Place<'_> {
    Place {
        walk: WALK,
        moves: words,
        when,
    }
}

/// The rules of any step, Q8's and Q9's clauses for a resource gone, and
/// the box held exactly while `holders` hold it.
fn after_any_step(
    record: &Reading,
    outside: &Outside,
    holders: &[Holder],
) -> Vec<breached::Broken> {
    let kernel = outside.kernel();
    let host = thread::current().id();
    let drained = outside.core.is_some();
    let mut broken = breached::after_the_step(record, &kernel, host, drained);
    broken.extend(breached::broken(
        rules::of_resources_dead_or_past_their_core(record),
    ));
    broken.extend(breached::held_otherwise(
        record,
        &kernel,
        outside.the_box,
        holders,
    ));
    broken
}

fn played(plan: &Plan, reached: &mut Reached) -> Result<(), Box<Breached>> {
    let words = plan.words();
    let before = words.len() - plan.steps.len();
    let mut outside = Outside::set_up(plan.dies, plan.events_taken);
    for (at, step) in plan.steps.iter().enumerate() {
        outside.play(*step, plan.ending);
        let holders = outside.holders();
        let record = outside.world.record();
        let when = When::AfterMoveUndrained(before + at + 1);
        place(&words, when).judged(after_any_step(&record, &outside, &holders), &record)?;
        reached.add(Count::MovesJudged, 1);
        if holders.is_empty() {
            last_let_go(plan, *step, &outside, &words, reached)?;
        }
    }
    reached.add(Count::Sessions, 1);
    Ok(())
}

/// Judges the end of the box's life, `step` having let go its last holder:
/// at once if that was the core's drop (Q11), else once the record shows
/// the kernel torn down (Q9).
fn last_let_go(
    plan: &Plan,
    step: Step,
    outside: &Outside,
    words: &[String],
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    let kernel = outside.kernel();
    if step == Step::CoreEnds {
        let record = outside.world.record();
        let mut broken = breached::when_the_drop_returned(&record, &kernel);
        broken.extend(breached::broken(rules::once_every_holder_let_go(
            &record, &kernel,
        )));
        place(
            words,
            When::Closing("the core dropped, nothing outside holding the box"),
        )
        .judged(broken, &record)?;
        reached.add(Count::DroppedWithNoHolderOutside, 1);
        reached.released_where_made(&record);
        return Ok(());
    }
    let record = outside.world.wait_until(|record| record.torn_down(&kernel));
    let mut broken = breached::broken(rules::after_any_step(&record));
    broken.extend(breached::broken(rules::once_every_holder_let_go(
        &record, &kernel,
    )));
    place(words, When::WaitedFor("the kernel torn down")).judged(broken, &record)?;
    reached.released_where_made(&record);
    let last = match step {
        Step::LetGo(Holder::KeptAnswer) => Count::PastTheCoreLastHeldByTheKeptAnswer,
        Step::LetGo(Holder::TakenStore) => Count::PastTheCoreLastHeldByTheTakenStore,
        Step::LetGo(Holder::TakenEvents) => Count::PastTheCoreLastHeldByTheTakenEvents,
        _ => Count::PastTheCoreLastHeldByTheGivenStore,
    };
    reached.add(last, 1);
    let teardown = if plan.dies {
        Count::DeadTornDownAfterItsLastHolderPastTheCore
    } else {
        Count::TornDownAfterItsLastReleasePastTheCore
    };
    reached.add(teardown, 1);
    Ok(())
}

/// A resource whose teardown, at its core's drop after the stops are
/// sent, drops the gate's keeper, which opens the gate.
struct OpensTheGate {
    _keeper: GateKeeper,
}

/// A thing done to a session before its core is dropped, and its words.
type Then = (&'static str, fn(&mut in_flight::Session));

/// The in-flight session after `moves`, and `then` done to it, its gated
/// core dropped with its gate opening only as the core is dropped; Q11 as
/// soon as the drop returns. The things that moves let go are judged where
/// the in-flight walk judges them.
fn dropped_as_the_gate_opens(
    moves: &[FlightMove],
    then: &[Then],
    reached: &mut Reached,
) -> Result<Reading, Box<Breached>> {
    let (mut session, mut words) = in_flight::after(moves, reached)?;
    for (what, done) in then {
        done(&mut session);
        words.push(what.to_string());
    }
    let in_flight::Session {
        mut core,
        keeper,
        world,
        watch,
        ..
    } = session;
    core.add_resource(move || OpensTheGate { _keeper: keeper });
    drop(core);
    words.push("drop the core, which opens the gate".to_string());
    let record = world.record();
    let kernel: Vec<ThreadId> = watch.home().into_iter().collect();
    let mut broken = breached::when_the_drop_returned(&record, &kernel);
    broken.extend(breached::broken(rules::once_every_holder_let_go(
        &record, &kernel,
    )));
    place(&words, When::Closing("the core dropped")).judged(broken, &record)?;
    reached.released_where_made(&record);
    reached.add(Count::Sessions, 1);
    Ok(record)
}

/// `Carries`'s section queued at the gate when the core is dropped, every
/// other holder let go, so that its closure holds the boxes last; it runs
/// as the gate opens during the drop.
pub fn dropped_with_a_queued_section() -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let moves = [
        FlightMove::Open(Asking::Carries),
        FlightMove::Turn,
        FlightMove::LetThrough,
        FlightMove::LetThrough,
        FlightMove::Wait,
        FlightMove::Wait,
        FlightMove::End(Asking::Carries),
        FlightMove::DropSnapshot,
        FlightMove::Trim,
    ];
    let record = dropped_as_the_gate_opens(&moves, &[], &mut reached)?;
    let kernel = record.resources().first().map(|kernel| kernel.home);
    let lives = record.lives();
    let closure_last = lives.len() == 2
        && lives
            .iter()
            .all(|life| life.let_go.map(|let_go| let_go.on) == kernel);
    reached.add(
        Count::DroppedWithAQueuedSectionTheLastHolder,
        u64::from(closure_last),
    );
    Ok(reached)
}

/// A shape's section finished and taken in by a turn, not delivered, when
/// the core is dropped: the other shape's section waits at the gate behind
/// it, so the first has sent its product before the turn.
pub fn dropped_with_a_product_taken_in() -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let moves = [
        FlightMove::Open(Asking::Carries),
        FlightMove::Turn,
        FlightMove::LetThrough,
    ];
    let then: [Then; 2] = [
        (
            "wait until the second section is at the gate",
            |session: &mut in_flight::Session| session.keeper.entered(),
        ),
        (
            "turn, taking in the first section's product",
            |session: &mut in_flight::Session| {
                session.core.turn();
            },
        ),
    ];
    let record = dropped_as_the_gate_opens(&moves, &then, &mut reached)?;
    let host = thread::current().id();
    let first = record.lives().into_iter().next();
    let undelivered = first.is_some_and(|life| life.let_go.is_some_and(|let_go| let_go.on == host));
    reached.add(
        Count::DroppedWithAProductTakenInUndelivered,
        u64::from(undelivered),
    );
    Ok(reached)
}
