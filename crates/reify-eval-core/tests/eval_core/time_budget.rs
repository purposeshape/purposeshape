//! The time budget a host gives with a request, on a clock of its own
//! (contract 7.6): a stopwatch, which runs only while the request is owed
//! an answer. The core reads the time through that clock alone, so each
//! test counts ticks (`ticking`) and holds sections at the toy kernel's
//! gate for as long as it needs work unfinished.

use reify_eval_core::{
    Budget, Core, Event, Input, InputKey, Path, Request, RequestError, Snapshot, Turn,
};

use crate::slow;
use crate::t_model;
use crate::ticking::{Ticking, lasting};
use crate::toy::{self, BoxShape, GateKeeper, Watch};

/// `request` was ended by its time budget of `ticks` ticks, with one error
/// and no answer.
fn assert_ended_by_time(events: &[Event], request: &Request, ticks: u32) {
    let budget = lasting(ticks);
    assert_eq!(
        toy::endings(events, request.id()),
        [RequestError::TimeBudgetExhausted { budget }]
    );
    let answers = toy::answers(events, request.id());
    assert!(answers.is_empty(), "{answers:?}");
}

/// `request` was neither ended nor told anything.
fn assert_waiting(events: &[Event], request: &Request) {
    let ended = toy::endings(events, request.id());
    assert!(ended.is_empty(), "{ended:?}");
    let answers = toy::answers(events, request.id());
    assert!(answers.is_empty(), "{answers:?}");
}

/// The volume `request` was told of the shape at `at`, not having been
/// ended.
fn volume_told(events: &[Event], request: &Request, at: &Path) -> i64 {
    let ended = toy::endings(events, request.id());
    assert!(ended.is_empty(), "{ended:?}");
    toy::the_value::<BoxShape>(events, request, at).volume
}

/// The roots "cell", over the input a, "small" and "large", shapes of
/// sides 1 and 2, and "slow", the slow node on the input n.
fn inputs() -> Vec<(InputKey, Input)> {
    vec![
        toy::named("a", 5_i64),
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::named("n", 60_i64),
        toy::root("cell", toy::cell(&["a"])),
        toy::root("small", toy::shape("one")),
        toy::root("large", toy::shape("two")),
        toy::root("slow", slow::slow(toy::input("n"))),
    ]
}

/// A host of a core whose kernel holds each section at its gate, and of
/// the snapshot of `inputs`.
///
/// `keeper` comes before `core`, so that where an assertion fails it is
/// dropped first and opens the gate: the core, as it is dropped, waits for
/// the kernel's thread, which the gate holds (`toy::gated`).
struct Host {
    keeper: GateKeeper,
    core: Core,
    watch: Watch,
    faults: toy::Faults,
    snapshot: Snapshot,
}

impl Host {
    fn new() -> Self {
        let watch = Watch::default();
        let builder = slow::with_slow(toy::with_every_kind());
        let (mut core, keeper, faults) = toy::gated_with_faults(builder, &watch);
        let snapshot = core.snapshot(inputs());
        Self {
            keeper,
            core,
            watch,
            faults,
            snapshot,
        }
    }

    /// Opens a request for the roots named `names` under `budget`.
    fn ask(&mut self, names: &[&str], budget: Budget) -> Request {
        self.core
            .evaluate(&self.snapshot, toy::roots(names), budget)
    }

    /// One turn, which leaves `running` sections running; what it told.
    fn turn(&mut self, running: usize) -> Vec<Event> {
        let left = match running {
            0 => Turn::Idle,
            running => Turn::SectionsRunning(running),
        };
        assert_eq!(self.core.turn(), left);
        self.core.take_events()
    }

    /// Lets each section through the gate as it comes, until the core
    /// rests; what was told.
    fn run_through(&mut self) -> Vec<Event> {
        let mut turn = self.core.turn();
        while turn != Turn::Idle {
            self.keeper.open();
            turn = self.core.wait();
        }
        self.core.take_events()
    }
}

/// The T model at d = 8, on a clock each reading of which is a tick, so
/// that the time passes with the core's steps: a fresh core takes hundreds.
#[test]
fn a_request_whose_clock_passes_its_time_budget_is_ended_with_one_error() {
    let mut inputs = vec![
        toy::named("d", 8_i64),
        toy::named("live", true),
        toy::root("root", t_model::t(toy::input("d"), toy::input("live"))),
    ];
    inputs.extend(t_model::tree());
    let sum = toy::below("root", &["sum"]);
    let mut core = t_model::with_t_kinds().build();
    let snapshot = core.snapshot(inputs.clone());
    let clock = Ticking::per_reading();

    let (short, events) = toy::evaluate_within(&mut core, &snapshot, &[&sum], clock.budget(100));
    assert_ended_by_time(&events, &short, 100);

    let paths = [sum.clone()];
    let fresh = toy::fresh_i64(t_model::with_t_kinds(), inputs, &paths);
    assert_eq!(fresh, [256]);
    let (after, events) =
        toy::evaluate_within(&mut core, &snapshot, &[&sum], Budget::unlimited());
    assert_eq!(toy::told_i64(&events, &after, &paths), fresh);
}

/// The sequence Leo ruled on, 2026-12-14 (esc-10575-3, R3), a tick for each
/// tenth of its seconds: a budget of 2 s, every answer told at 0.5 s, new
/// unanswered demand added at 60 s, which leaves 1.5 s.
#[test]
fn the_time_budget_does_not_run_while_every_answer_is_told() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let request = host.ask(&["cell"], clock.budget(20));
    clock.advance(5);
    let events = host.turn(0);
    assert_eq!(toy::told_i64(&events, &request, &[toy::at("cell")]), [5]);

    clock.advance(595);
    host.core
        .replace_demand(&request, toy::roots(&["cell", "small"]));
    let events = host.turn(1);
    assert_waiting(&events, &request);
    clock.advance(14);
    let events = host.turn(1);
    assert_waiting(&events, &request);
    clock.advance(2);
    let events = host.turn(1);
    assert_ended_by_time(&events, &request, 20);
}

/// 15 ticks waiting for one shape, whose section is held, and 5 for
/// another demanded in its place: the budget of 20 covers just these.
#[test]
fn replacing_the_demand_does_not_start_the_clock_again() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let request = host.ask(&["small"], clock.budget(20));
    host.turn(1);
    clock.advance(15);
    host.core.replace_demand(&request, toy::roots(&["large"]));
    clock.advance(5);
    let events = host.turn(2);
    assert_waiting(&events, &request);
    clock.advance(1);
    let events = host.turn(2);
    assert_ended_by_time(&events, &request, 20);
}

#[test]
fn a_request_answered_in_full_is_not_ended_however_long_it_stays_open() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let request = host.ask(&["cell"], clock.budget(1));
    let events = host.turn(0);
    assert_eq!(toy::told_i64(&events, &request, &[toy::at("cell")]), [5]);

    clock.advance(1000);
    let other = host.ask(&["small"], Budget::unlimited());
    let events = host.run_through();
    assert_eq!(volume_told(&events, &other, &toy::at("small")), 1);
    assert_waiting(&events, &request);
}

/// The shape is inherited, so on the edit the request waits for the
/// confirmation, which asks for the shape's section again.
#[test]
fn the_time_a_request_waits_for_a_confirmation_counts() {
    let mut host = Host::new();
    let small = toy::at("small");
    let first = host.ask(&["small"], Budget::unlimited());
    let events = host.run_through();
    assert_eq!(volume_told(&events, &first, &small), 1);
    host.snapshot = toy::edited(&host.snapshot, [toy::named("one", 3_i64)]);

    let clock = Ticking::frozen();
    let short = host.ask(&["small"], clock.budget(20));
    let longer = host.ask(&["small"], clock.budget(21));
    clock.advance(20);
    let events = host.turn(1);
    assert_waiting(&events, &short);
    clock.advance(1);
    let events = host.turn(1);
    assert_ended_by_time(&events, &short, 20);
    assert_waiting(&events, &longer);
    let events = host.run_through();
    assert_eq!(volume_told(&events, &longer, &small), 27);
}

/// A path told pending, for a failure outside the inputs, is one the
/// request no longer waits for (contract 9; Leo, 2026-12-15,
/// esc-10574-4), so it spends no time on it, and is told the final once
/// another request brings it.
#[test]
fn a_request_told_pending_at_its_only_unanswered_path_spends_no_time() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let slow = toy::at("slow");
    host.faults.arm(1);
    let request = host.ask(&["slow"], clock.budget(20));
    let events = host.run_through();
    let pending = toy::the_answer(&events, &request, &slow);
    assert_eq!(toy::pending(pending), slow::SPENT);

    clock.advance(1000);
    let other = host.ask(&["slow"], Budget::unlimited());
    let events = host.run_through();
    for told in [&request, &other] {
        assert!(toy::endings(&events, told.id()).is_empty(), "{events:?}");
        assert_eq!(toy::told_i64(&events, told, &[slow.clone()]), [60]);
    }

    host.core
        .replace_demand(&request, toy::roots(&["slow", "small"]));
    clock.advance(20);
    let events = host.run_through();
    assert_eq!(
        volume_told(&events, &request, &toy::at("small")),
        1,
        "its whole budget was left"
    );
}

#[test]
fn a_time_budget_end_stops_no_work_another_live_request_waits_on() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let small = toy::at("small");
    let short = host.ask(&["small"], clock.budget(20));
    let other = host.ask(&["small"], Budget::unlimited());
    host.turn(1);
    clock.advance(21);
    let events = host.turn(1);
    assert_ended_by_time(&events, &short, 20);
    assert_waiting(&events, &other);

    let events = host.run_through();
    assert_eq!(volume_told(&events, &other, &small), 1);
    assert!(!host.watch.saw_cancelled());
    assert_eq!(host.watch.sides_in_order(), [1], "one section");
}

/// The core has no timer: while a section runs and the host calls nothing,
/// a request can run over by the length of the section (told to Leo with
/// R3, 2026-12-14). What the section made is let go, and nothing is told
/// of it.
#[test]
fn a_section_that_outlasts_the_time_budget_ends_the_request_when_it_is_delivered() {
    let mut host = Host::new();
    let clock = Ticking::frozen();
    let request = host.ask(&["small"], clock.budget(20));
    host.turn(1);
    clock.advance(21);
    let untold = host.core.take_events();
    assert_waiting(&untold, &request);

    host.keeper.open();
    assert_eq!(host.core.wait(), Turn::Idle);
    let events = host.core.take_events();
    assert_ended_by_time(&events, &request, 20);
    host.core.drain();
    assert_eq!(host.watch.live_boxes(), 0);

    let after = host.ask(&["small"], Budget::unlimited());
    let events = host.run_through();
    assert_eq!(volume_told(&events, &after, &toy::at("small")), 1);
}

/// No reading for a request told at once all it demands, nor once it is
/// told or ended, whatever the core then works out for others.
#[test]
fn the_core_reads_no_clock_for_a_request_that_is_owed_nothing() {
    let mut host = Host::new();
    let clock = Ticking::per_reading();
    let unbounded = host.ask(&["cell"], Budget::unlimited());
    let events = host.turn(0);
    let cell = [toy::at("cell")];
    assert_eq!(toy::told_i64(&events, &unbounded, &cell), [5]);

    let told_at_once = host.ask(&["cell"], clock.budget(1));
    let events = host.turn(0);
    assert_eq!(toy::told_i64(&events, &told_at_once, &cell), [5]);
    assert_eq!(clock.readings(), 0);

    let owed = host.ask(&["small"], clock.budget(1000));
    host.run_through();
    let read_while_owed = clock.readings();
    assert!(read_while_owed > 0);
    let other = host.ask(&["large"], Budget::unlimited());
    let events = host.run_through();
    assert_eq!(volume_told(&events, &other, &toy::at("large")), 8);
    assert_eq!(clock.readings(), read_while_owed);

    let ended = host.ask(&["slow"], clock.budget(1000));
    host.core.end(ended);
    let read_by_its_end = clock.readings();
    let slow = host.ask(&["slow"], Budget::unlimited());
    let events = host.run_through();
    assert_eq!(
        toy::told_i64(&events, &slow, &[toy::at("slow")]),
        [60],
        "worked out for a request with no time budget"
    );
    assert_eq!(clock.readings(), read_by_its_end);
    host.core.end(owed);
}
