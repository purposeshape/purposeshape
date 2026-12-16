//! What the toy kernel notes in its world's record, through a real core.

use std::thread::{self, ThreadId};

use reify_eval_core::{
    Budget, Core, Cx, Declaration, Input, InputKey, Kind, KindId, Outcome, OutsideFailure,
    Produced, Request, Snapshot, Turn,
};

use crate::held_record::{Happened, Reading};
use crate::released_once::rules;
use crate::toy::{
    ToyKernel, Watch, World, at, demand, gated_in, measure, member, members, named, pending, root,
    root_scope, roots, shape, sibling, the_answer, ungated_in, with_every_kind, with_toys,
};

fn a_box_and_a_measure() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![named("side", 2_i64)];
    inputs.extend(root_scope(
        "root",
        members([("s", shape("side")), ("m", measure(sibling(&["s"])))]),
    ));
    inputs
}

/// The home of the one kernel `reading` names.
fn the_kernel(reading: &Reading) -> ThreadId {
    let resources = reading.resources();
    assert_eq!(resources.len(), 1, "one kernel in:\n{reading}");
    resources[0].home
}

/// Lets go of everything the host holds of `request` on `snapshot`,
/// then trims and drains.
fn let_go_of_all(core: &mut Core, request: Request, snapshot: Snapshot) {
    drop(core.take_events());
    core.end(request);
    drop(snapshot);
    core.trim();
    core.drain();
}

/// The one box in `reading` was made off the host's thread, let go,
/// then released once on the thread that made it, and no rule a drain
/// or the end judges is broken.
fn assert_released_once_where_made(reading: &Reading) {
    let host = thread::current().id();
    let lives = reading.lives();
    assert_eq!(lives.len(), 1, "one box in:\n{reading}");
    let made = lives[0].made.expect("the box was made");
    let let_go = lives[0].let_go.expect("the box was let go");
    let [released] = lives[0].released[..] else {
        panic!("the box released once in:\n{reading}");
    };
    assert_ne!(made.on, host);
    assert_eq!(released.on, made.on);
    assert!(let_go.at < released.at, "let go, then released:\n{reading}");
    assert_eq!(reading.held(), [], "{reading}");
    let judged = [
        rules::after_a_drain(reading, &[made.on], host),
        rules::in_the_end(reading, &[made.on]),
    ]
    .concat();
    assert_eq!(judged, [], "{reading}");
}

#[test]
fn a_box_answered_on_an_ungated_kernel_then_let_go_is_released_once_where_it_was_made() {
    let world = World::default();
    let mut core = ungated_in(with_toys(), &Watch::default(), &world);
    let snapshot = core.snapshot([named("side", 2_i64), root("box", shape("side"))]);
    let request = core.evaluate(&snapshot, roots(&["box"]), Budget::unlimited());
    core.run();

    let_go_of_all(&mut core, request, snapshot);

    assert_released_once_where_made(&world.record());
}

#[test]
fn a_box_answered_on_a_gated_kernel_then_let_go_is_released_once_where_it_was_made() {
    let world = World::default();
    let (mut core, keeper) = gated_in(with_toys(), &Watch::default(), &world);
    let snapshot = core.snapshot([named("side", 2_i64), root("box", shape("side"))]);
    let request = core.evaluate(&snapshot, roots(&["box"]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();

    let_go_of_all(&mut core, request, snapshot);

    assert_released_once_where_made(&world.record());
}

#[test]
fn a_measure_is_one_use_of_a_live_box_on_the_kernel_s_thread() {
    let world = World::default();
    let mut core = ungated_in(with_every_kind(), &Watch::default(), &world);
    let snapshot = core.snapshot(a_box_and_a_measure());
    let request = core.evaluate(&snapshot, demand([&member("m")]), Budget::unlimited());
    core.run();

    let reading = world.record();
    let lives = reading.lives();
    assert_eq!(lives.len(), 1, "one box in:\n{reading}");
    let made = lives[0].made.expect("the box was made");
    let [used] = lives[0].used[..] else {
        panic!("the box used once in:\n{reading}");
    };
    assert_eq!(used.on, made.on);
    assert_eq!(reading.held(), [lives[0].thing], "{reading}");
    assert!(lives[0].released.is_empty(), "{reading}");
    assert_eq!(rules::after_any_step(&reading), [], "{reading}");
    drop((request, snapshot));
}

#[test]
fn a_core_dropped_tears_its_kernel_down_last_on_the_kernel_s_thread() {
    let world = World::default();
    let mut core = ungated_in(with_toys(), &Watch::default(), &world);
    let snapshot = core.snapshot([named("side", 2_i64), root("box", shape("side"))]);
    let request = core.evaluate(&snapshot, roots(&["box"]), Budget::unlimited());
    core.run();
    let_go_of_all(&mut core, request, snapshot);

    drop(core);

    let reading = world.record();
    let kernel = the_kernel(&reading);
    let torn_down = Happened::TornDown { home: kernel };
    assert_eq!(
        reading
            .events()
            .last()
            .map(|event| (event.happened, event.on)),
        Some((torn_down, kernel)),
        "{reading}"
    );
    let judged = [
        rules::after_any_step(&reading),
        rules::when_the_drop_returned(&reading, &[kernel]),
    ]
    .concat();
    assert_eq!(judged, [], "{reading}");
}

/// The second core is the box's last holder, and its drain does not
/// wait for a release on the first core's kernel, so the test waits on
/// the record.
#[test]
fn a_box_another_core_let_go_of_last_is_released_on_the_thread_that_made_it() {
    let world = World::default();
    let mut first = ungated_in(with_every_kind(), &Watch::default(), &world);
    let on_first = first.snapshot(a_box_and_a_measure());
    let request = first.evaluate(&on_first, demand([&member("s")]), Budget::unlimited());
    first.run();
    drop(first.take_events());
    first.end(request);
    let seeded = with_every_kind().on_store(first.selected_store(|_| true));
    let mut second = ungated_in(seeded, &Watch::default(), &world);
    let on_second = second.snapshot(a_box_and_a_measure());
    let request = second.evaluate(&on_second, demand([&member("m")]), Budget::unlimited());
    second.run();
    drop((on_first, first));
    let_go_of_all(&mut second, request, on_second);

    let reading = world.wait_until(|reading| reading.unreleased().is_empty());
    let lives = reading.lives();
    assert_eq!(lives.len(), 1, "one box in:\n{reading}");
    let made = lives[0].made.expect("the box was made");
    let ([used], [released]) = (&lives[0].used[..], &lives[0].released[..]) else {
        panic!("the box used once and released once in:\n{reading}");
    };
    assert_ne!(used.on, made.on, "the second core's kernel used it");
    assert_eq!(released.on, made.on);
    assert_eq!(rules::after_any_step(&reading), [], "{reading}");
}

/// Kills the toy kernel in its section.
struct Dies;

impl Kind for Dies {
    type Out = i64;
    const ID: KindId = KindId("toy.dies");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let never = cx
            .exclusive(|kernel: &mut ToyKernel, _| -> i64 { kernel.die() })
            .await;
        Produced::Deterministic(Outcome::of(never))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_kernel_that_dies_is_noted_dead_then_torn_down_its_box_unreleased() {
    let world = World::default();
    let builder = with_toys().kind::<Dies>().expect("distinct kinds");
    let mut core = ungated_in(builder, &Watch::default(), &world);
    let snapshot = core.snapshot([
        named("side", 2_i64),
        root("box", shape("side")),
        root("dies", Declaration::new(Dies::ID)),
    ]);
    let made = core.evaluate(&snapshot, roots(&["box"]), Budget::unlimited());
    core.run();
    let dying = core.evaluate(&snapshot, roots(&["dies"]), Budget::unlimited());
    core.run();
    let answer = the_answer(&core.take_events(), &dying, &at("dies"));
    assert!(
        matches!(pending(answer), OutsideFailure::SectionPanicked { .. }),
        "the section that killed the kernel ends its node with the kernel's death"
    );
    core.end(made);
    let_go_of_all(&mut core, dying, snapshot);
    drop(core);

    let reading = world.record();
    let kernel = the_kernel(&reading);
    let resource = &reading.resources()[0];
    let died = resource.died.expect("the kernel died");
    let torn_down = resource.torn_down.expect("the kernel was torn down");
    assert_eq!((died.on, torn_down.on), (kernel, kernel));
    assert!(died.at < torn_down.at, "{reading}");
    assert_eq!(reading.unreleased().len(), 1, "{reading}");
    let judged = [
        rules::after_a_drain(&reading, &[kernel], thread::current().id()),
        rules::when_the_drop_returned(&reading, &[kernel]),
    ]
    .concat();
    assert_eq!(judged, [], "{reading}");
}
