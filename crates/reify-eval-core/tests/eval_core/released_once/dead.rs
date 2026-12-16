//! A dead resource (design section 6, rule Q8): the holders family's box
//! made and held, then the kernel killed by a section of `toy::Dies`; then
//! every order of letting go, a trim and a drain after each, judged by the
//! rules of a drain, Q7 and Q8; then a section asked of the dead kernel;
//! then the core's drop. And a second order of dying, on a gated kernel: a
//! box let go while the dying section waits at the gate, so its release is
//! queued before the death and skipped there.

use std::thread::{self, ThreadId};

use reify_eval_core::{Budget, Core, Declaration, Kind};

use crate::every_order::orders;
use crate::held_record::{Reading, Thing};
use crate::toy::{self, Watch, World};

use super::breached::{self, Breached, Broken, Place, When};
use super::held_by::{HeldBy, Kept, Move, Snap};
use super::holders::{self, Session};
use super::reached::{Count, Reached};
use super::rules::{self, Rule, Told};

const WALK: &str = "the dead kernel's family";

/// The letting-go moves of the holders family in units: a snapshot's
/// request ended and its value dropped go together.
const UNITS: [&[Move]; 5] = [
    &[Move::End(Snap::A), Move::DropValue(Snap::A)],
    &[Move::End(Snap::B), Move::DropValue(Snap::B)],
    &[Move::DropKeptAnswer],
    &[Move::DropTakenStore],
    &[Move::TakeEvents],
];

/// The units in every order, a trim after each move.
pub fn every_order() -> Vec<Vec<Move>> {
    orders(UNITS.len())
        .into_iter()
        .map(|order| {
            let letting_go: Vec<Move> = order.iter().flat_map(|at| UNITS[*at]).copied().collect();
            holders::with_a_trim_after_each(&letting_go)
        })
        .collect()
}

/// Kills the kernel of `core` with a section of `toy::Dies`, on a snapshot
/// of its own whose request is ended and whose value is dropped; the
/// answer is left among the core's events.
pub fn kill(core: &mut Core) {
    let snapshot = core.snapshot([toy::root("dies", Declaration::new(toy::Dies::ID))]);
    let request = core.evaluate(&snapshot, toy::roots(&["dies"]), Budget::unlimited());
    core.run();
    core.end(request);
}

/// What a section asked of the kernel of `core` now was told: a shape of
/// its own, on a snapshot of its own, its events taken.
fn asked_afresh(core: &mut Core) -> Told {
    let snapshot = core.snapshot([
        toy::named("side.late", 5_i64),
        toy::root("late", toy::shape("side.late")),
    ]);
    let request = core.evaluate(&snapshot, toy::roots(&["late"]), Budget::unlimited());
    core.run();
    let answer = toy::the_answer(&core.take_events(), &request, &toy::at("late"));
    core.end(request);
    core.drain();
    Told::of(&answer)
}

pub fn walk(sessions: &[Vec<Move>]) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    for moves in sessions {
        played(moves, &mut reached)?;
    }
    Ok(reached)
}

/// The rules a drain and the end of a resource's life must keep, and Q7.
fn judged(session: &Session, model: &HeldBy, place: Place<'_>) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    let (record, core) = session.read();
    let mut broken = breached::after_the_step(&record, &core, host, true);
    broken.extend(breached::broken(
        rules::of_resources_dead_or_past_their_core(&record),
    ));
    broken.extend(breached::held_otherwise(
        &record,
        &core,
        session.the_box,
        &model.holders(),
    ));
    place.judged(broken, &record)
}

fn place(words: &[String], when: When) -> Place<'_> {
    Place {
        walk: WALK,
        moves: words,
        when,
    }
}

/// Sets up, kills the kernel, plays `moves`, then asks a section of the
/// dead kernel, and drops the core.
fn played(moves: &[Move], reached: &mut Reached) -> Result<(), Box<Breached>> {
    let mut words = vec!["kill the kernel".to_string()];
    words.extend(moves.iter().map(Move::to_string));
    let mut session = Session::set_up(Kept::Shape);
    kill(&mut session.core);
    session.core.drain();
    let mut model = HeldBy::at_rest();
    judged(&session, &model, place(&words, When::AfterMove(1)))?;
    for (at, step) in moves.iter().enumerate() {
        session.play(*step);
        model = model.after(*step);
        judged(&session, &model, place(&words, When::AfterMove(at + 2)))?;
        reached.add(Count::MovesJudged, 1);
        reached.add(Count::DrainsJudged, 1);
        reached.add(Count::JudgedByQ7, 1);
    }
    let (record, _) = session.read();
    let skipped = let_go_after_death_unreleased(&record, session.the_box);
    reached.add(Count::SkippedLetGoAfterTheDeath, u64::from(skipped));
    closed(session, &words, reached)
}

/// Whether `thing` was let go after its kernel died, and never released.
fn let_go_after_death_unreleased(record: &Reading, thing: Thing) -> bool {
    let died = record
        .resources()
        .into_iter()
        .find_map(|kernel| kernel.died);
    let life = record.lives().into_iter().find(|life| life.thing == thing);
    match (died, life) {
        (Some(died), Some(life)) => {
            life.released.is_empty() && life.let_go.is_some_and(|let_go| let_go.at > died.at)
        }
        _ => false,
    }
}

/// A section asked of the dead kernel ends its node with the death; the
/// host lets go of everything: Q6; the core's drop: Q11 and Q9.
fn closed(
    mut session: Session,
    words: &[String],
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    let host = thread::current().id();
    let told = asked_afresh(&mut session.core);
    let (record, _) = session.read();
    let broken = rules::told_as(Rule::SkippedWhenDead, &Told::ResourceDead, &told);
    place(words, When::Closing("a section asked of the dead kernel"))
        .judged(breached::broken(broken), &record)?;
    reached.add(Count::EndedWithTheKernelsDeath, 1);
    let (record, core) = session.read();
    place(words, When::Closing("trimmed and drained"))
        .judged(breached::in_the_end(&record, &core, host), &record)?;
    let Session {
        core, world, watch, ..
    } = session;
    drop(core);
    dropped_clean(&world, &watch, words)?;
    reached.add(Count::Sessions, 1);
    Ok(())
}

/// Q11 and Q9 once the core's drop returned, nothing outside holding a box.
fn dropped_clean(world: &World, watch: &Watch, words: &[String]) -> Result<(), Box<Breached>> {
    let record = world.record();
    let core: Vec<ThreadId> = watch.home().into_iter().collect();
    let mut broken = breached::when_the_drop_returned(&record, &core);
    broken.extend(breached::broken(rules::once_every_holder_let_go(
        &record, &core,
    )));
    place(words, When::Closing("the core dropped")).judged(broken, &record)
}

/// The second order of dying, on a gated kernel: a box made and let go by
/// a trim while the dying section waits at the gate, so that its release is
/// queued behind it; the gate opened; a drain. The release is skipped.
pub fn released_behind_the_dying_section() -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    let host = thread::current().id();
    let (watch, world) = (Watch::default(), World::default());
    let kinds = toy::with_toys()
        .kind::<toy::Dies>()
        .expect("distinct kinds");
    let (mut core, keeper) = toy::gated_in(kinds, &watch, &world);
    let made_on = core.snapshot([
        toy::named("side", 2_i64),
        toy::root("box", toy::shape("side")),
    ]);
    let made = core.evaluate(&made_on, toy::roots(&["box"]), Budget::unlimited());
    core.turn();
    keeper.let_one_through();
    core.run();
    drop(core.take_events());
    let dies_on = core.snapshot([toy::root("dies", Declaration::new(toy::Dies::ID))]);
    let dying = core.evaluate(&dies_on, toy::roots(&["dies"]), Budget::unlimited());
    core.turn();
    keeper.entered();
    core.end(made);
    drop(made_on);
    core.trim();
    keeper.open();
    core.drain();
    let words: Vec<String> = [
        "make a box on a gated kernel",
        "start the dying section, which waits at the gate",
        "end the box's request, drop its snapshot's value, trim",
        "let the dying section through",
        "drain",
    ]
    .map(String::from)
    .to_vec();
    let record = world.record();
    let core_threads: Vec<ThreadId> = watch.home().into_iter().collect();
    let mut broken = breached::after_the_step(&record, &core_threads, host, true);
    broken.extend(breached::broken(
        rules::of_resources_dead_or_past_their_core(&record),
    ));
    place(&words, When::AfterMove(5)).judged(broken, &record)?;
    reached.add(Count::DrainsJudged, 1);
    let queued_before = queued_before_the_death_unreleased(&record);
    reached.add(Count::SkippedQueuedBeforeTheDeath, u64::from(queued_before));

    let answer = toy::the_answer(&core.take_events(), &dying, &toy::at("dies"));
    let told = Told::of(&answer);
    let broken: Vec<Broken> = breached::broken(rules::told_as(
        Rule::SkippedWhenDead,
        &Told::SectionPanicked,
        &told,
    ));
    place(&words, When::Closing("the dying section's answer")).judged(broken, &record)?;
    core.end(dying);
    drop(dies_on);
    core.drain();
    core.trim();
    core.drain();
    let record = world.record();
    place(&words, When::Closing("trimmed and drained"))
        .judged(breached::in_the_end(&record, &core_threads, host), &record)?;
    drop(keeper);
    drop(core);
    dropped_clean(&world, &watch, &words)?;
    reached.add(Count::Sessions, 1);
    Ok(reached)
}

/// Whether the one box was let go before its kernel died, and never
/// released.
fn queued_before_the_death_unreleased(record: &Reading) -> bool {
    let died = record
        .resources()
        .into_iter()
        .find_map(|kernel| kernel.died);
    let lives = record.lives();
    match (died, &lives[..]) {
        (Some(died), [life]) => {
            life.released.is_empty() && life.let_go.is_some_and(|let_go| let_go.at < died.at)
        }
        _ => false,
    }
}
