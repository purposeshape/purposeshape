//! The fingerprint of a core's state (`Core::state_fingerprint`), driven
//! through the host's calls on toy cores built as the snapshot-function
//! walk builds them: every toy kind, the toy kernel making boxes without
//! waiting, an empty store. Some tests add a kind of their own, hold the
//! kernel's sections at a gate, or build the core on a store another core
//! filed. It answers only in the debug mode, and is equal for two
//! histories that reach one state, whatever the serials and handles each
//! history made on the way.

use std::num::NonZeroU64;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Demand, Event, Fingerprint, Hash128,
    Input, InputKey, Kind, KindId, Outcome, OutsideFailure, Path, Previous, Priority, Produced, Ref,
    Request, Snapshot, Step, Store, Substitution, Turn,
};

use crate::narrowing_host;
use crate::sequences::seen::Seen;
use crate::ticking::Ticking;
use crate::toy::{self, Calls, Contented, GateKeeper, ToyKernel, Watch};
use crate::trim_kinds;
use crate::versioned;
use crate::warm;

/// `top { x = cell[a], y = cell[x, b] }`, a = `a`, b = 10.
fn two_cells(a: i64) -> Vec<(InputKey, Input)> {
    let members = toy::members([
        ("x", toy::cell(&["a"])),
        ("y", toy::cell_over([toy::sibling(&["x"]), toy::input("b")])),
    ]);
    let mut inputs = vec![toy::named("a", a), toy::named("b", 10_i64)];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

/// `top { s = shape[side], m = measure[s] }`, side = 1.
fn a_measure_over_a_shape() -> Vec<(InputKey, Input)> {
    a_measure_over_a_shape_of_side(1)
}

/// `top { s = shape[side], m = measure[s] }`.
fn a_measure_over_a_shape_of_side(side: i64) -> Vec<(InputKey, Input)> {
    let members = toy::members([
        ("s", toy::shape("side")),
        ("m", toy::measure(toy::sibling(&["s"]))),
    ]);
    let mut inputs = vec![toy::named("side", side)];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

fn x() -> Path {
    toy::below("top", &["x"])
}

fn y() -> Path {
    toy::below("top", &["y"])
}

/// A host of one core and of the snapshots it holds: the first, which the
/// host makes as it builds the core, and others beside it. The core is of
/// every toy kind and any a test adds, in the debug mode or not, on an
/// empty store or one it is given, its toy kernel making boxes without
/// waiting or holding each section at a gate. Most hosts are of a debug
/// core on an empty store and of the snapshot of two cells with a = 1.
struct Host {
    core: Core,
    _watch: Watch,
    /// Until the host forgets it.
    first: Option<Snapshot>,
    /// The snapshots the host holds besides the first.
    held: Vec<Snapshot>,
}

impl Host {
    /// A host whose core is in the debug mode, as the walk's are.
    fn debug() -> Self {
        Self::built(true)
    }

    fn built(debug: bool) -> Self {
        Self::of(debug, two_cells(1))
    }

    /// A host of a debug core and the snapshot of a measure over a shape.
    fn of_a_shape() -> Self {
        Self::of(true, a_measure_over_a_shape())
    }

    fn of(debug: bool, inputs: Vec<(InputKey, Input)>) -> Self {
        let builder = toy::with_every_kind();
        let builder = if debug { builder.debug_mode() } else { builder };
        Self::on(builder, inputs)
    }

    /// A host of a debug core with every toy kind and `kind`, and the
    /// snapshot of `inputs`.
    fn with_kind<K: Kind>(inputs: Vec<(InputKey, Input)>) -> Self {
        Self::on(debug_builder_with::<K>(), inputs)
    }

    fn on(builder: Builder, inputs: Vec<(InputKey, Input)>) -> Self {
        let watch = Watch::default();
        let core = toy::ungated(builder.on_store(Store::default()), &watch);
        Self::holding(core, watch, inputs)
    }

    /// As `with_kind`, its toy kernel holding each section that passes
    /// the gate until the keeper lets it through.
    fn gated_with_kind<K: Kind>(inputs: Vec<(InputKey, Input)>) -> (Self, GateKeeper) {
        Self::gated_on(debug_builder_with::<K>(), toy::gated, inputs)
    }

    /// A host of a debug core with every toy kind and the snapshot of
    /// `inputs`, its toy kernel holding each section that passes the gate
    /// until the keeper lets it through.
    fn gated(inputs: Vec<(InputKey, Input)>) -> (Self, GateKeeper) {
        Self::gated_on(toy::with_every_kind().debug_mode(), toy::gated, inputs)
    }

    /// A host of a debug core with every toy kind and the snapshot of
    /// `inputs`, its toy kernel holding each section on entry and again
    /// after its progress note, each until the keeper lets it through.
    fn gated_after_progress(inputs: Vec<(InputKey, Input)>) -> (Self, GateKeeper) {
        let builder = toy::with_every_kind().debug_mode();
        Self::gated_on(builder, toy::gated_after_progress, inputs)
    }

    /// A host of the core `builder` builds on an empty store, its toy
    /// kernel gated as `gate` gates it, and of the snapshot of `inputs`.
    fn gated_on(
        builder: Builder,
        gate: fn(Builder, &Watch) -> (Core, GateKeeper),
        inputs: Vec<(InputKey, Input)>,
    ) -> (Self, GateKeeper) {
        let watch = Watch::default();
        let (core, keeper) = gate(builder.on_store(Store::default()), &watch);
        (Self::holding(core, watch, inputs), keeper)
    }

    /// A host of `core` holding the snapshot of `inputs` it makes.
    fn holding(mut core: Core, watch: Watch, inputs: Vec<(InputKey, Input)>) -> Self {
        let first = core.snapshot(inputs);
        Self {
            core,
            _watch: watch,
            first: Some(first),
            held: Vec::new(),
        }
    }

    /// A request for `paths` on the first snapshot, which may spend
    /// `budget`.
    fn open(&mut self, paths: &[&Path], budget: Budget) -> Request {
        let demand = toy::demand(paths.iter().copied());
        let first = self.first.as_ref().expect("the host holds the first snapshot");
        self.core.evaluate(first, demand, budget)
    }

    /// A request for `paths` on the first snapshot edited by a := `a`,
    /// which the host holds beside it, with no budget; what it told taken.
    fn open_on_an_edit(&mut self, a: i64, paths: &[&Path]) -> Request {
        let first = self.first.as_ref().expect("the host holds the first snapshot");
        let (key, value) = toy::named("a", a);
        let edited = first.edit([(key, Some(value))]);
        let request = self.core.evaluate(&edited, toy::demand(paths.iter().copied()), Budget::unlimited());
        self.core.take_events();
        self.held.push(edited);
        request
    }

    /// Runs the core to rest and takes what it told.
    fn run(&mut self) {
        self.core.run();
        self.core.take_events();
    }

    /// A request for `paths` on the first snapshot, with no budget, run to
    /// rest.
    fn answered(&mut self, paths: &[&Path]) -> Request {
        let request = self.open(paths, Budget::unlimited());
        self.run();
        request
    }

    /// A request for [`at`] on `on`, with no budget, run to rest and
    /// ended, and the core run again.
    fn answered_and_ended(&mut self, on: &Snapshot, at: &Path) {
        let request = self
            .core
            .evaluate(on, toy::demand([at]), Budget::unlimited());
        self.run();
        self.core.end(request);
        self.run();
    }

    /// A request for [`at`] on a snapshot of `inputs` the host makes, with
    /// no budget, run to rest; then the snapshot let go before the request
    /// is ended, so that the run after the end prunes its index.
    fn answered_on_a_snapshot_let_go(&mut self, inputs: Vec<(InputKey, Input)>, at: &Path) {
        let on = self.core.snapshot(inputs);
        let request = self
            .core
            .evaluate(&on, toy::demand([at]), Budget::unlimited());
        self.run();
        drop(on);
        self.core.end(request);
        self.run();
    }
}

/// A builder of every toy kind and `K`.
fn with_every_kind_and<K: Kind>() -> Builder {
    let builder = toy::with_every_kind().kind::<K>();
    builder.expect("the kind's id is its own")
}

/// A builder of every toy kind and `K`, in the debug mode.
fn debug_builder_with<K: Kind>() -> Builder {
    with_every_kind_and::<K>().debug_mode()
}

#[test]
fn a_core_not_in_the_debug_mode_gives_no_fingerprint() {
    let mut host = Host::built(false);
    assert_eq!(host.core.state_fingerprint(), None);
    let _x = host.answered(&[&x()]);
    assert_eq!(host.core.state_fingerprint(), None);
}

#[test]
fn two_cores_fed_the_same_calls_have_one_fingerprint() {
    let fingerprint = || {
        let mut host = Host::debug();
        let _x = host.answered(&[&x()]);
        host.core.state_fingerprint()
    };
    let first = fingerprint();
    assert!(first.is_some());
    assert_eq!(first, fingerprint());
}

/// The second history's request is the core's second, and its index
/// entries were filed after the first request's were dropped: the ranks of
/// both agree.
#[test]
fn a_request_ended_before_any_turn_leaves_the_fingerprint_a_session_without_it_has() {
    let mut once = Host::debug();
    let _x = once.answered(&[&x()]);
    let mut twice = Host::debug();
    let first = twice.open(&[&x()], Budget::unlimited());
    twice.core.end(first);
    twice.core.take_events();
    let _x = twice.answered(&[&x()]);
    let fingerprint = once.core.state_fingerprint();
    assert!(fingerprint.is_some());
    assert_eq!(fingerprint, twice.core.state_fingerprint());
}

#[test]
fn what_is_left_of_a_budget_is_in_the_fingerprint() {
    let left = |budget| {
        let mut host = Host::debug();
        let request = host.open(&[&x(), &y()], Budget::paths(budget));
        host.core.run();
        let events = host.core.take_events();
        let ended = events.iter().any(|event| {
            matches!(event, Event::Ended { request: ended, .. } if *ended == request.id())
        });
        assert!(!ended, "a budget of {budget} paths: {events:?}");
        (request, host.core.state_fingerprint())
    };
    let ((_ten, ten), (_eleven, eleven)) = (left(10), left(11));
    assert!(ten.is_some());
    assert_ne!(ten, eleven);
}

#[test]
fn what_the_store_and_index_hold_is_in_the_fingerprint() {
    let answered = |path: &Path| {
        let mut host = Host::debug();
        let _request = host.answered(&[path]);
        host.core.state_fingerprint()
    };
    let (of_x, of_y) = (answered(&x()), answered(&y()));
    assert!(of_x.is_some());
    assert_ne!(of_x, of_y);
}

/// The index of a snapshot the host no longer holds, with no live request
/// on it, is dropped by the next call that prunes.
#[test]
fn a_snapshot_the_host_holds_is_in_the_fingerprint() {
    let ended = || {
        let mut host = Host::debug();
        let request = host.answered(&[&x()]);
        host.core.end(request);
        host
    };
    let mut held = ended();
    held.run();
    let mut dropped = ended();
    dropped.first = None;
    dropped.run();
    let fingerprint = held.core.state_fingerprint();
    assert!(fingerprint.is_some());
    assert_ne!(fingerprint, dropped.core.state_fingerprint());
}

/// On two cells, a request for [y] run to rest, then one for [y] on the
/// edit of a, which starts the confirmation of what the edit inherited:
/// only a turn takes it on.
fn confirming() -> Host {
    let mut host = Host::debug();
    let _first = host.answered(&[&y()]);
    let _edited = host.open_on_an_edit(2, &[&y()]);
    host
}

/// On a measure over a shape, a request for [s] and a turn, which leaves
/// the shape's section running.
fn a_section_running() -> Host {
    let mut host = Host::of_a_shape();
    let _s = host.open(&[&toy::below("top", &["s"])], Budget::unlimited());
    let turned = host.core.turn();
    host.core.take_events();
    assert!(matches!(turned, Turn::SectionsRunning(_)), "{turned:?}");
    host
}

/// On two cells, a request for [x] given no turn.
fn opened() -> Host {
    let mut host = Host::debug();
    let _x = host.open(&[&x()], Budget::unlimited());
    host.core.take_events();
    host
}

/// The fingerprint of `host`'s core, which must have one.
fn described(host: &Host) -> Fingerprint {
    let fingerprint = host.core.state_fingerprint();
    fingerprint.expect("the state is described")
}

/// What `host`'s core gives of `paths` and its store, as the soundness
/// test compares it (`merging.rs`'s `Given`): the last final answer at
/// each path, and the store's size. A test that drives two histories to
/// states differing in one part alone checks that they give the same, so
/// that a change to its setup that parts them elsewhere too reds here,
/// rather than leaving the fingerprint assertion green whatever that part.
fn given(host: &Host, paths: &[&Path]) -> (Vec<Option<Seen>>, u64) {
    let last = paths.iter().map(|path| {
        let last = host.core.last_final(path);
        last.map(|last| Seen::of_answer(Answer::Final(last)))
    });
    (last.collect(), host.core.store_size())
}

#[test]
fn a_confirmation_under_way_has_a_fingerprint_other_than_once_it_is_run() {
    let mut host = confirming();
    let under_way = described(&host);
    host.run();
    assert_ne!(under_way, described(&host));
}

#[test]
fn a_section_in_flight_has_a_fingerprint_other_than_once_it_is_run() {
    let mut host = a_section_running();
    let running = described(&host);
    host.run();
    assert_ne!(running, described(&host));
}

#[test]
fn a_request_opened_and_not_turned_has_a_fingerprint() {
    let mut host = opened();
    let opened = described(&host);
    host.run();
    assert_ne!(opened, described(&host));
}

/// Section serials, request serials and box handles are each core's own.
#[test]
fn two_cores_fed_the_same_calls_have_one_fingerprint_while_work_is_in_progress() {
    for reach in [confirming, a_section_running, opened] {
        assert_eq!(described(&reach()), described(&reach()));
    }
}

#[test]
fn a_request_s_store_memory_budget_is_in_the_fingerprint() {
    let bounded = |bytes| {
        let mut host = Host::debug();
        let _x = host.open(&[&x()], Budget::unlimited().with_store_memory(bytes));
        host.run();
        described(&host)
    };
    assert_ne!(bounded(100), bounded(101));
}

/// What a time budget has left depends on the host's clock, which the core
/// can read and not describe (contract 7.6), so there is no fingerprint
/// while a live request has one, owed an answer or not.
#[test]
fn a_core_with_a_live_request_with_a_time_budget_gives_no_fingerprint() {
    let clock = Ticking::frozen();
    let mut host = Host::debug();
    let request = host.open(&[&x()], clock.budget(20));
    assert_eq!(host.core.state_fingerprint(), None);
    host.run();
    assert_eq!(host.core.state_fingerprint(), None, "x is told");
    host.core.end(request);
    assert!(host.core.state_fingerprint().is_some());

    let request = host.open(&[&y()], clock.budget(20));
    clock.advance(21);
    host.core.run();
    let ended = toy::endings(&host.core.take_events(), request.id());
    assert_eq!(ended.len(), 1, "ended by its time budget: {ended:?}");
    assert!(host.core.state_fingerprint().is_some());
}

/// Which work a later turn takes first turns on the priority a request
/// demands its paths at.
#[test]
fn the_priority_a_request_demands_a_path_at_is_in_the_fingerprint() {
    let opened = |priority| {
        let mut host = Host::debug();
        let first = host.first.as_ref().expect("the host holds the snapshot");
        let demand = Demand::at(Priority::new(priority), [x()]);
        let _x = host.core.evaluate(first, demand, Budget::unlimited());
        described(&host)
    };
    assert_eq!(opened(1), opened(1));
    assert_ne!(opened(0), opened(1));
    assert_ne!(opened(1), opened(2));
}

/// A wake no `wait` has taken makes the next one return at once, so it is
/// part of the state, where a wake taken leaves nothing.
#[test]
fn a_wake_no_wait_has_taken_is_in_the_fingerprint() {
    let woken = |wakes: usize, waits: usize| {
        let mut host = Host::debug();
        let _x = host.answered(&[&x()]);
        for _ in 0..wakes {
            host.core.wake_handle().wake();
        }
        for _ in 0..waits {
            assert_eq!(host.core.wait(), Turn::Idle);
        }
        described(&host)
    };
    let never = woken(0, 0);
    assert_ne!(woken(1, 0), never);
    assert_eq!(woken(2, 0), woken(1, 0), "two wakes owed are one");
    assert_eq!(woken(1, 1), never);
}

/// The outside engine a resource states is part of the core's state: a
/// stored result of a section on that resource is found only where it
/// states the same one. The calls run no section on it, so the two cores
/// differ in what their resource states alone.
#[test]
fn the_engine_a_resource_states_is_in_the_fingerprint() {
    let stating = |version: &str| {
        let mut host = Host::debug();
        versioned::add_versioned(&mut host.core, version);
        let _x = host.answered(&[&x()]);
        host
    };
    let (first, second, again) = (stating("1"), stating("2"), stating("1"));
    assert_eq!(given(&first, &[&x()]), given(&second, &[&x()]));
    assert_ne!(described(&first), described(&second));
    assert_eq!(described(&first), described(&again));
}

const SPENT: OutsideFailure = OutsideFailure::OutOfMemory { resource: "toy" };

/// Fails in its own work, outside the inputs.
struct Spent;

impl Kind for Spent {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.spent");
    const VERSION: u32 = 1;

    async fn run(_: &Cx) -> Produced<i64> {
        Produced::Outside(SPENT)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `top { bad = spent }`.
fn a_node_failing_outside_the_inputs() -> Vec<(InputKey, Input)> {
    let members = toy::members([("bad", Declaration::new(Spent::ID))]);
    toy::root_scope("top", members).into()
}

/// A request for [bad] told it pending, which it is owed the final answer
/// of.
fn owed(host: &mut Host) -> Request {
    let bad = toy::below("top", &["bad"]);
    let request = host.open(&[&bad], Budget::unlimited());
    host.core.run();
    let events = host.core.take_events();
    assert_eq!(
        toy::pending(toy::the_answer(&events, &request, &bad)),
        SPENT
    );
    request
}

/// The second history's second request ran `bad` again, was told it
/// pending too and was ended: the first is owed the final answer in both,
/// by the same rank.
#[test]
fn two_histories_that_owe_a_request_the_final_answer_at_a_pending_path_have_one_fingerprint() {
    let mut once = Host::with_kind::<Spent>(a_node_failing_outside_the_inputs());
    let _owed = owed(&mut once);
    let mut twice = Host::with_kind::<Spent>(a_node_failing_outside_the_inputs());
    let _owed = owed(&mut twice);
    let second = owed(&mut twice);
    twice.core.end(second);
    twice.run();
    assert_eq!(described(&once), described(&twice));
}

/// Reads the i64 at "n", shows `SHOWN` as its partial result, then answers
/// n from a section on the toy kernel. Its kinds share one id, so two of
/// them differ only in what they show.
struct Showing<const SHOWN: i64>;

impl<const SHOWN: i64> Kind for Showing<SHOWN> {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.showing");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        cx.emit(SHOWN);
        let n = cx.exclusive(move |_: &mut ToyKernel, _| n).await;
        Produced::Deterministic(Outcome::of(n))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `top { p = showing[n] }`, n = 3.
fn a_node_showing_a_partial() -> Vec<(InputKey, Input)> {
    let p = Declaration::new(Showing::<0>::ID).bind("n", toy::input("n"));
    let mut inputs = vec![toy::named("n", 3_i64)];
    inputs.extend(toy::root_scope("top", toy::members([("p", p)])));
    inputs
}

/// A request for [p] and a turn, which shows `SHOWN` at p and leaves its
/// section running; after a request for [p] opened and ended where
/// `ended_first`.
fn showing<const SHOWN: i64>(ended_first: bool) -> Host {
    let mut host = Host::with_kind::<Showing<SHOWN>>(a_node_showing_a_partial());
    let p = toy::below("top", &["p"]);
    if ended_first {
        let first = host.open(&[&p], Budget::unlimited());
        host.core.end(first);
        host.core.take_events();
    }
    let request = host.open(&[&p], Budget::unlimited());
    let turned = host.core.turn();
    assert!(matches!(turned, Turn::SectionsRunning(_)), "{turned:?}");
    let shown = toy::intermediates(&host.core.take_events(), request.id());
    let shown: Vec<_> = shown
        .into_iter()
        .map(|(path, shown)| (path, shown.downcast::<i64>()))
        .collect();
    assert_eq!(shown, [(p, Outcome::of(SHOWN))]);
    host
}

#[test]
fn an_intermediate_answer_shown_is_in_the_fingerprint() {
    assert_ne!(
        described(&showing::<1>(false)),
        described(&showing::<2>(false))
    );
}

thread_local! {
    /// How many times `ShowingBroken::content` panicked on this thread.
    static SHOWN_CONTENT_PANICS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `ShowingBroken` shows as its partial result.
const BROKEN_SHOWN: i64 = 7;

/// `Showing`'s body, showing `BROKEN_SHOWN`, under an id of its own; its
/// `content` panics on the value it shows and on no other, breaking O17 on
/// purpose.
struct ShowingBroken;

impl Kind for ShowingBroken {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.showing_broken");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        <Showing<BROKEN_SHOWN> as Kind>::run(cx).await
    }

    fn content(out: &i64) -> Option<Hash128> {
        if *out == BROKEN_SHOWN {
            SHOWN_CONTENT_PANICS.with(|panics| panics.set(panics.get() + 1));
            panic!("toy content broke on the shown value");
        }
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A state showing a partial the fingerprint cannot hash, because its
/// kind's `content` panics on it, is one the fingerprint does not
/// describe: `state_fingerprint` answers none, and the panic does not leave
/// the core (contract 9; a value not stored, which Leo's ruling of
/// 2026-12-20, esc-12076-3, leaves as built).
#[test]
fn a_state_showing_a_partial_whose_content_panics_has_no_fingerprint() {
    SHOWN_CONTENT_PANICS.with(|panics| panics.set(0));
    let p = Declaration::new(ShowingBroken::ID).bind("n", toy::input("n"));
    let mut inputs = vec![toy::named("n", 3_i64)];
    inputs.extend(toy::root_scope("top", toy::members([("p", p)])));
    let mut host = Host::with_kind::<ShowingBroken>(inputs);
    let p = toy::below("top", &["p"]);
    let request = host.open(&[&p], Budget::unlimited());
    let turned = host.core.turn();
    assert!(matches!(turned, Turn::SectionsRunning(_)), "{turned:?}");
    let shown = toy::intermediates(&host.core.take_events(), request.id());
    let shown: Vec<_> = shown
        .into_iter()
        .map(|(path, shown)| (path, shown.downcast::<i64>()))
        .collect();
    assert_eq!(shown, [(p, Outcome::of(BROKEN_SHOWN))]);

    assert_eq!(host.core.state_fingerprint(), None);
    assert!(
        SHOWN_CONTENT_PANICS.with(|panics| panics.get()) >= 1,
        "describing the state met the shown value's content"
    );
}

#[test]
fn two_histories_that_show_the_same_partial_have_one_fingerprint() {
    assert_eq!(
        described(&showing::<1>(false)),
        described(&showing::<1>(true))
    );
}

/// On two cells, [x] answered, ended, and the host's value of the snapshot
/// dropped, so that the store alone holds x's answer; then the store
/// trimmed where `trimmed`, which frees it.
fn answered_and_let_go(trimmed: bool) -> Host {
    let mut host = Host::debug();
    let request = host.answered(&[&x()]);
    host.core.end(request);
    host.first = None;
    host.run();
    if trimmed {
        host.core.trim();
        host.run();
    }
    host
}

#[test]
fn a_last_answer_still_held_and_one_gone_have_two_fingerprints() {
    let (held, gone) = (answered_and_let_go(false), answered_and_let_go(true));
    assert!(held.core.last_final(&x()).is_some());
    assert!(gone.core.last_final(&x()).is_none());
    assert_ne!(described(&held), described(&gone));
}

/// The second history answers [x] again from its index.
#[test]
fn two_histories_that_give_the_same_last_answer_have_one_fingerprint() {
    let mut once = Host::debug();
    let _x = once.answered(&[&x()]);
    let mut twice = Host::debug();
    let _x = twice.answered(&[&x()]);
    let again = twice.answered(&[&x()]);
    twice.core.end(again);
    twice.run();
    assert_eq!(described(&once), described(&twice));
}

/// Two hosts of one fingerprint, each ending the request it still holds
/// (`request_once`, `request_twice`) and run to rest: their fingerprints
/// stay equal, and each raised `bookkeeping_steps` by the same amount
/// (contract 2.4).
fn assert_the_same_end_counts_alike(
    mut once: Host,
    request_once: Request,
    mut twice: Host,
    request_twice: Request,
) {
    assert_eq!(described(&once), described(&twice));
    let before = [&once, &twice].map(|host| host.core.counters().bookkeeping_steps());
    once.core.end(request_once);
    once.run();
    twice.core.end(request_twice);
    twice.run();
    let after = [&once, &twice].map(|host| host.core.counters().bookkeeping_steps());
    assert_eq!(
        described(&once),
        described(&twice),
        "the fingerprints after the end"
    );
    let rose = [after[0] - before[0], after[1] - before[1]];
    assert_eq!(
        rose[0], rose[1],
        "one fingerprint, the same end: bookkeeping steps rose by {} in one history and by {} in the other",
        rose[0], rose[1]
    );
}

/// The histories of `two_histories_that_give_the_same_last_answer_have_one_fingerprint`
/// hold contract 2.4's "raise each counter by the same amount" for `bookkeeping_steps`.
#[test]
fn two_histories_that_give_the_same_last_answer_count_alike_at_the_next_end() {
    let mut once = Host::debug();
    let x_once = once.answered(&[&x()]);
    let mut twice = Host::debug();
    let x_twice = twice.answered(&[&x()]);
    let again = twice.answered(&[&x()]);
    twice.core.end(again);
    twice.run();
    assert_the_same_end_counts_alike(once, x_once, twice, x_twice);
}

/// The histories of `two_histories_that_owe_a_request_the_final_answer_at_a_pending_path_have_one_fingerprint`
/// hold contract 2.4's "raise each counter by the same amount" for `bookkeeping_steps`.
#[test]
fn two_histories_that_owe_a_request_the_final_answer_at_a_pending_path_count_alike_at_the_next_end()
{
    let mut once = Host::with_kind::<Spent>(a_node_failing_outside_the_inputs());
    let owed_once = owed(&mut once);
    let mut twice = Host::with_kind::<Spent>(a_node_failing_outside_the_inputs());
    let owed_twice = owed(&mut twice);
    let second = owed(&mut twice);
    twice.core.end(second);
    twice.run();
    assert_the_same_end_counts_alike(once, owed_once, twice, owed_twice);
}

/// `top { x = cell[a], z = cell[b] }`, a = 1, b = 10, and u = `u`, which
/// nothing reads.
fn two_cells_apart(u: i64) -> Vec<(InputKey, Input)> {
    let members = toy::members([("x", toy::cell(&["a"])), ("z", toy::cell(&["b"]))]);
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("b", 10_i64),
        toy::named("u", u),
    ];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

/// On two cells apart, [x, z] answered; then [`last`] answered on a second
/// snapshot of the same cells, which finds it in the store, that request
/// ended and the host's value of the second snapshot dropped.
fn reached_last(last: &str) -> Host {
    let mut host = Host::of(true, two_cells_apart(0));
    let (x, z) = (toy::below("top", &["x"]), toy::below("top", &["z"]));
    let _both = host.answered(&[&x, &z]);
    let second = host.core.snapshot(two_cells_apart(1));
    let last = toy::below("top", &[last]);
    let request = host
        .core
        .evaluate(&second, toy::demand([&last]), Budget::unlimited());
    host.run();
    host.core.end(request);
    drop(second);
    host.run();
    host
}

/// Which result a store budget trims first is the one reached least
/// recently, so the order of reaches is described.
#[test]
fn two_cores_holding_the_same_results_reached_in_another_order_have_two_fingerprints() {
    let (x_last, z_last) = (reached_last("x"), reached_last("z"));
    assert_eq!(x_last.core.store_size(), z_last.core.store_size());
    assert_ne!(described(&x_last), described(&z_last));
}

/// The ruled limit, not a fault: the fingerprint names a value by its
/// content and does not see who holds its allocation, so the contract
/// promises nothing of a trim (2.4), and a walk that offers one does not
/// merge. The root scope answers with its host's own `members` input.
#[test]
fn two_cores_of_one_fingerprint_part_at_a_trim_when_only_one_s_host_holds_the_value() {
    let top = toy::at("top");
    let answered = || {
        let mut host = Host::debug();
        let request = host.answered(&[&top]);
        (host, request)
    };
    let ((mut shared, on_shared), (mut fresh, on_fresh)) = (answered(), answered());
    let first = shared.first.as_ref().expect("the host holds the first snapshot");
    let (a, two) = toy::named("a", 2_i64);
    let edited = first.edit([(a, Some(two))]);
    shared.held.push(edited);
    let renewed = fresh.core.snapshot(two_cells(2));
    fresh.held.push(renewed);
    assert_eq!(described(&shared), described(&fresh));
    for (host, request) in [(&mut shared, on_shared), (&mut fresh, on_fresh)] {
        host.core.end(request);
        host.first = None;
        host.core.trim();
    }
    assert!(shared.core.last_final(&top).is_some());
    assert!(fresh.core.last_final(&top).is_none());
}

/// On a measure over a shape, a request for [s] and a turn, which starts
/// the shape's section, held at the gate on entry; what it told taken.
fn a_section_at_the_gate() -> (Host, GateKeeper, Request) {
    let (mut host, keeper) = Host::gated_after_progress(a_measure_over_a_shape());
    let request = host.open(&[&toy::below("top", &["s"])], Budget::unlimited());
    assert_eq!(host.core.turn(), Turn::SectionsRunning(1));
    host.core.take_events();
    (host, keeper, request)
}

/// The ruled limit, not a fault: the fingerprint does not see a note of
/// progress that a resource's thread has sent and the core has not yet
/// taken in, so the contract promises nothing of which call tells it or
/// counts the work of telling it (2.4). Here the shape's section is held
/// after its note in one core and before it in the other: the two have one
/// fingerprint, and part at the next turn, where only the first tells the
/// note and counts the steps of telling it. Each tells it once, the second
/// at a later call.
#[test]
fn two_cores_of_one_fingerprint_part_at_the_next_call_when_only_one_s_kernel_has_sent_its_note() {
    let s = toy::below("top", &["s"]);
    let (mut sent, sent_keeper, on_sent) = a_section_at_the_gate();
    let (mut held, held_keeper, on_held) = a_section_at_the_gate();
    sent_keeper.let_one_through();
    sent_keeper.progressed();
    held_keeper.entered();
    assert_eq!(given(&sent, &[&s]), given(&held, &[&s]));
    assert_eq!(described(&sent), described(&held));

    let before = [&sent, &held].map(|host| host.core.counters().bookkeeping_steps());
    let turned = [&mut sent, &mut held].map(|host| host.core.turn());
    assert_eq!(turned, [Turn::SectionsRunning(1), Turn::SectionsRunning(1)]);
    let after = [&sent, &held].map(|host| host.core.counters().bookkeeping_steps());
    let told = [(&mut sent, &on_sent), (&mut held, &on_held)].map(|(host, request)| {
        let events = host.core.take_events();
        toy::notes(&events, request.id()).len()
    });
    assert_eq!(
        told,
        [1, 0],
        "only the core whose kernel sent the note tells it"
    );
    let rose = [after[0] - before[0], after[1] - before[1]];
    assert!(
        rose[0] > rose[1],
        "telling the note counts: bookkeeping steps rose by {} where it was told and by {} where it was not",
        rose[0],
        rose[1]
    );

    sent_keeper.open_after_progress();
    held_keeper.open();
    held_keeper.progressed();
    held_keeper.open_after_progress();
    let told_later = [(&mut sent, &on_sent), (&mut held, &on_held)].map(|(host, request)| {
        host.core.run();
        let events = host.core.take_events();
        let notes = toy::notes(&events, request.id());
        for (path, note) in &notes {
            assert_eq!(*path, s);
            assert_eq!(note.downcast_ref::<i64>(), Some(&1));
        }
        notes.len()
    });
    assert_eq!(
        told_later,
        [0, 1],
        "the second core tells the note at a later call"
    );
    assert!(sent.core.last_final(&s).is_some());
    assert_eq!(given(&sent, &[&s]), given(&held, &[&s]));
    assert_eq!(described(&sent), described(&held));
}

#[test]
fn a_core_holding_state_a_body_kept_gives_no_fingerprint() {
    let members = toy::members([("w", warm::warm(toy::input("t"), 0))]);
    let mut inputs = vec![toy::named("t", 5_i64)];
    inputs.extend(toy::root_scope("top", members));
    let mut host = Host::with_kind::<warm::Warm>(inputs);
    let _w = host.answered(&[&toy::below("top", &["w"])]);
    assert_eq!(host.core.state_fingerprint(), None);
}

/// Reads the i64 at "n" and answers it, having asked for last time's
/// answer where `ASKS`. Its kinds share one id, so two of them differ only
/// in whether they asked.
struct Asking<const ASKS: bool>;

impl<const ASKS: bool> Kind for Asking<ASKS> {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.asking");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        if ASKS {
            let _ = cx.previous::<i64, ()>();
        }
        Produced::Deterministic(Outcome::of(n))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `top { q = asking[n] }`, n = 3, [q] answered at rest.
fn asked<const ASKS: bool>() -> Host {
    let q = Declaration::new(Asking::<ASKS>::ID).bind("n", toy::input("n"));
    let mut inputs = vec![toy::named("n", 3_i64)];
    inputs.extend(toy::root_scope("top", toy::members([("q", q)])));
    let mut host = Host::with_kind::<Asking<ASKS>>(inputs);
    let _q = host.answered(&[&toy::below("top", &["q"])]);
    host
}

#[test]
fn a_result_whose_run_asked_for_last_time_has_a_fingerprint_other_than_one_whose_run_did_not() {
    assert_ne!(described(&asked::<true>()), described(&asked::<false>()));
}

/// Reads the constant at "tag", which tells two of its declarations apart
/// in the store's keys, then answers the value its read at "n" gave, the
/// very value: its stored result holds the allocation of the input it
/// read. So two nodes of it, tagged apart, read one input at two keys.
struct Passing;

impl Kind for Passing {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.passing");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _tag = cx.read::<i64>(&Ref::binding("tag")).await;
        Produced::Deterministic(cx.read::<i64>(&Ref::binding("n")).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `top { p = passing[n, tag 1], q = passing[n, tag 2] }`, n = 3, each
/// call making n's value anew.
fn two_passing() -> Vec<(InputKey, Input)> {
    let passing = |tag: i64| {
        Declaration::new(Passing::ID)
            .bind("n", toy::input("n"))
            .bind("tag", toy::constant(tag))
    };
    let members = toy::members([("p", passing(1)), ("q", passing(2))]);
    let mut inputs = vec![toy::named("n", 3_i64)];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

/// [p] answered on the first snapshot, then [q] and [p] on its edit by
/// u := 1, then [q] and [p] on its edit by n := 4, each request ended. The
/// edit by u := 1 is made from the host's value of the first snapshot,
/// whose n it shares, or, where `apart`, from a value of the same snapshot
/// made anew, whose n is another allocation. So q passes n through as that
/// edit holds it, and p is found in the store as it was filed on the
/// first. The answers on the edit by n := 4, which share its n in either
/// history, are the last answers at p and q: a last answer's value is
/// described as the stored result that first holds it (`Pointer`), so last
/// answers over the results that share otherwise would tell the two apart
/// too. Either way the same results are filed, ranked and reached in the
/// same order, and the host holds the same snapshots.
fn passed_through(apart: bool) -> Host {
    let mut host = Host::with_kind::<Passing>(two_passing());
    let (p, q) = (toy::below("top", &["p"]), toy::below("top", &["q"]));
    let first = host.answered(&[&p]);
    host.core.end(first);
    host.run();
    let source = match apart {
        true => host.core.snapshot(two_passing()),
        false => host
            .first
            .clone()
            .expect("the host holds the first snapshot"),
    };
    let first = host
        .first
        .as_ref()
        .expect("the host holds the first snapshot");
    let (u, one) = toy::named("u", 1_i64);
    let (n, four) = toy::named("n", 4_i64);
    let edits = [source.edit([(u, Some(one))]), first.edit([(n, Some(four))])];
    for edited in &edits {
        for path in [&q, &p] {
            host.answered_and_ended(edited, path);
        }
    }
    host.held.extend(edits);
    host
}

/// Which stored results share a value's allocation, which the store
/// charges once (`Charge`), and so what the store's size is. No walk
/// reaches two states that differ in it alone: every snapshot of a walk is
/// its first or an edit of one, which keeps the allocation of each input
/// it does not change, and of the toy kinds only a scope (`Scope`,
/// `ScopeDeclaringByRun`, `Guard`) answers with a value it read, its
/// `members` input, which no edit changes. So within a walk the stored
/// results that share an allocation are those of the scopes over one
/// `members` input, whatever the history. Here two nodes pass one input
/// through, and the store holds the same results, by content, in both.
#[test]
fn which_stored_results_share_a_value_s_allocation_is_in_the_fingerprint() {
    let (shared, apart) = (passed_through(false), passed_through(true));
    assert_ne!(described(&shared), described(&apart));
    assert_eq!(shared.core.store_size() + 1, apart.core.store_size());
}

/// Reads the i64 bound at "n", a constant, which names no place, so that
/// its run notes nothing of what changed since last time (`cx.changed`);
/// under 2 it answers n. From 2 up it takes a section on the toy kernel,
/// held at the gate where the kernel is gated, and only once the section's
/// product is in asks what it was handed from last time: it answers ten
/// times n, plus last time's answer where it was handed one.
struct Handed;

impl Kind for Handed {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.handed");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        if n < 2 {
            return Produced::Deterministic(Outcome::of(n));
        }
        let n = cx
            .exclusive(move |kernel: &mut ToyKernel, _| {
                kernel.pass_gate();
                n
            })
            .await;
        let last = match cx.previous::<i64, ()>() {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => *last,
            _ => 0,
        };
        Produced::Deterministic(Outcome::of(10 * n + last))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `top { p = handed[n] }`, the constant n = `n`.
fn handing(n: i64) -> Vec<(InputKey, Input)> {
    let p = Declaration::new(Handed::ID).bind("n", toy::constant(n));
    toy::root_scope("top", toy::members([("p", p)])).into()
}

/// On `handing(1)` and a second snapshot with n = 2: the scope answered
/// on the second; then, in the order `answered_first` says, [p] answered
/// on the first, its request ended, and a request for [p] on the second
/// given a turn, which starts p's run there and leaves it on its section,
/// held at the gate. That run was handed p's answer on the first where
/// that came first, and nothing where it came after. Both histories file
/// the same answers in the same order, reach them in the same order, end
/// with 1 the last answer at p and with the request on the second the one
/// live.
fn handed_on_the_second(answered_first: bool) -> (Host, GateKeeper, Request) {
    let (mut host, keeper) = Host::gated_with_kind::<Handed>(handing(1));
    let second = host.core.snapshot(handing(2));
    let p = toy::below("top", &["p"]);
    let top = toy::at("top");
    let scope = host
        .core
        .evaluate(&second, toy::demand([&top]), Budget::unlimited());
    host.run();
    host.core.end(scope);
    let answer_on_the_first = |host: &mut Host| {
        let request = host.open(&[&p], Budget::unlimited());
        host.core.turn();
        host.core.end(request);
        host.core.turn();
        host.core.take_events();
        let last = host.core.last_final(&p).map(|last| last.downcast::<i64>());
        assert_eq!(last, Some(Outcome::of(1)));
    };
    let start_on_the_second = |host: &mut Host| {
        let request = host
            .core
            .evaluate(&second, toy::demand([&p]), Budget::unlimited());
        assert_eq!(host.core.turn(), Turn::SectionsRunning(1));
        host.core.take_events();
        request
    };
    let on_the_second = if answered_first {
        answer_on_the_first(&mut host);
        start_on_the_second(&mut host)
    } else {
        let request = start_on_the_second(&mut host);
        answer_on_the_first(&mut host);
        request
    };
    keeper.entered();
    host.held.push(second);
    (host, keeper, on_the_second)
}

/// What a run was handed from last time decides what a body that asks for
/// it after it started does. No walk shows it: no toy kind of a walk asks
/// (`cx.previous`, `cx.changed`) or returns what it was given, and each
/// session of a walk is judged against the walk's reference meaning
/// (`merging::played`), which a kind that answers from what it was handed
/// would fail. Here the two runs of p on the second snapshot differ in
/// what they were handed alone, and each answers from it once its section
/// is let through.
#[test]
fn what_a_run_was_handed_from_last_time_is_in_the_fingerprint() {
    let (mut handed, handed_keeper, _handed) = handed_on_the_second(true);
    let (mut cold, cold_keeper, _cold) = handed_on_the_second(false);
    let p = toy::below("top", &["p"]);
    assert_eq!(given(&handed, &[&p]), given(&cold, &[&p]));
    assert_ne!(described(&handed), described(&cold));
    let mut answered = Vec::new();
    for (host, keeper) in [(&mut handed, &handed_keeper), (&mut cold, &cold_keeper)] {
        keeper.open();
        host.run();
        answered.push(host.core.last_final(&p).map(|last| last.downcast::<i64>()));
    }
    assert_eq!(answered, [Some(Outcome::of(21)), Some(Outcome::of(20))]);
}

/// Reads its node "s" and asks what it was handed from last time. Handed
/// nothing, it reads its node "x" too and answers the very value s gave,
/// opening no view. Handed something, it opens a view supposing "u", a
/// node, to be 0, through which it reads the node "a" where it was handed 1
/// and the node "b" otherwise, and answers the very value s gave. A node
/// the opener reads through its view that does not depend on the
/// supposition is a member of what its trials rested on, and is not read
/// outside its views (`Trials.outside`), where only that node's own input
/// reads go; so what it was handed decides which node is the member.
struct Steered;

impl Kind for Steered {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.steered");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let s = cx.read::<i64>(&Ref::binding("s")).await;
        let Some(previous) = cx.previous::<i64, ()>() else {
            let _ = cx.read::<i64>(&Ref::binding("x")).await;
            return Produced::Deterministic(s);
        };
        let handed_one = matches!(previous.outcome, Outcome::Value(last) if *last == 1);
        let view = cx.suppose(Substitution::of([(Ref::binding("u"), toy::supposed(0))]));
        let member = if handed_one { "a" } else { "b" };
        let _ = view.read::<i64>(&Ref::binding(member)).await;
        drop(view);
        Produced::Deterministic(s)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The places of `steering` that put a request where p's records would go.
const PRIMING: [&str; 3] = ["q1", "q2", "q3"];

/// `top { s = cell[n], a = cell[x], b = cell[x], p = steered[s, u = s, a,
/// b, x = x], c1 = cell[1], c2 = cell[2], c3 = cell[3], q1 = steered[s =
/// c1, x = 7], q2 = …, q3 = … }`, n = `n`, x = 5. a and b are of one
/// declaration, so they read alike, and their answers on one snapshot have
/// one key. A key holds no path or binding (contract 2.1), so a qi answered
/// at its own path for the first time, handed nothing, reads i, then its
/// x, 7, outside any view: the store holds the request for x
/// (`Stored::Next`) at the key after a first read of i, where the record of
/// what p's trials rested on would go on n = i (`Store::file_rested_on`).
/// p, handed something, reads s and then through its view. The contract
/// does not rule a key of a view-opener's first read through a view that
/// already holds a request (esc-11997-5). As built, `file_rested_on`
/// returns the run unfiled there, so p's run on n = 1, 2 or 3 is filed
/// nowhere, and a lookup for it there, reading its x, 5, finds nothing.
fn steering(n: i64) -> Vec<(InputKey, Input)> {
    let p = Declaration::new(Steered::ID)
        .bind("s", toy::sibling(&["s"]))
        .bind("u", toy::sibling(&["s"]))
        .bind("a", toy::sibling(&["a"]))
        .bind("b", toy::sibling(&["b"]))
        .bind("x", toy::input("x"));
    let mut members = vec![
        ("s".to_owned(), toy::cell(&["n"])),
        ("a".to_owned(), toy::cell(&["x"])),
        ("b".to_owned(), toy::cell(&["x"])),
        ("p".to_owned(), p),
    ];
    for (value, priming) in (1_i64..).zip(PRIMING) {
        let cell = format!("c{value}");
        let q = Declaration::new(Steered::ID)
            .bind("s", toy::sibling(&[&cell]))
            .bind("x", toy::constant(7));
        members.push((cell, toy::cell_over([toy::constant(value)])));
        members.push((priming.to_owned(), q));
    }
    let members = toy::members(
        members
            .iter()
            .map(|(name, declaration)| (name.as_str(), declaration.clone())),
    );
    let mut inputs = vec![toy::named("n", n), toy::named("x", 5_i64)];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

/// On a core where p's runs on n = 1, 2 and 3 are filed nowhere, as the
/// core is built for a case the contract does not rule (`steering`;
/// esc-11997-5), so that p's answers there are held by the indexes alone
/// and none is found in the store, the host holds the snapshot with n = 2
/// from the start, and first answers q1, q2 and q3 on it. [p] is answered
/// on n = 4, handed nothing, then on n = `order[0]`, then on n =
/// `order[1]`, each snapshot let go once its request ends, so that its
/// index goes; then [p] on n = 2, whose request stays live. Each run of p
/// after the first is handed the answer before it: with `order` [1, 3], p
/// on n = 2 is handed 3 and reads b through its view; with [3, 1], it is
/// handed 1 and reads a. Either way its views read x outside them and reach
/// the one stored result of a and b. Last, [s] on n = 1 and
/// then on n = 3, each let go, reach the store's results in one order in
/// both histories. Both file the same results, rank the entries the host
/// holds alike, and leave the same last answers: at p, s's value on n = 2,
/// which a stored result holds.
fn steered_after(order: [i64; 2]) -> Host {
    let builder = debug_builder_with::<Steered>();
    let mut host = Host::on(builder, steering(2));
    let (p, s) = (toy::below("top", &["p"]), toy::below("top", &["s"]));
    let primed = PRIMING.map(|priming| toy::below("top", &[priming]));
    let priming = host.answered(&primed.iter().collect::<Vec<_>>());
    host.core.end(priming);
    host.run();
    for n in [4].into_iter().chain(order) {
        host.answered_on_a_snapshot_let_go(steering(n), &p);
    }
    let _p = host.answered(&[&p]);
    for n in [1, 3] {
        host.answered_on_a_snapshot_let_go(steering(n), &s);
    }
    host
}

/// The members of what a view-opener's trials rested on (`Trials.members`),
/// which the host is told among the answer's reads (`Core::reads`,
/// `Core::readers`). Where the store files the opener's result, or a
/// lookup finds it, they are the members of the record whose key the
/// entry names (`Entry.stored_at`, described; `RestedOn::key_after`, by
/// the record's hash). So the part tells two states apart only where an
/// opener's answer names no key, its record made: a key that holds what is
/// not a result where the record would go (`Store::file_rested_on`), or an
/// answer `limit_check::children` turns into too many children. A run
/// filed nowhere for one of contract 6's other causes ("When nothing is
/// filed") keeps no record, so its answer has no members. An input member
/// is read outside the views too (`Recording::rested_on`), so only a node
/// or declaration member can differ alone. Here the key where p's record
/// would go holds a request (`steering`), so the members are what the
/// run's trials read, and what the run was handed from last time steers
/// which node that is: the two answers at p differ in it alone. No walk
/// shows it: no walk's kind asks for what it was handed.
///
/// The premise is a case the contract does not rule (task 11997's brief,
/// NOT TO BUILD; reported to Leo as esc-11997-5): `Steered`'s runs differ
/// at one key by what `previous` hands them, and the test rests on the
/// core's answer there as built, a run returned unfiled whose answer keeps
/// its members and names no key. A change that settles that case in
/// `file_rested_on` or `file_result` breaks this premise, not the
/// fingerprint. `limit_check::children` is not used: there the opener's
/// record and result are still filed, so the store would part the two
/// histories too.
#[test]
fn what_a_view_opener_s_trials_rested_on_is_in_the_fingerprint() {
    let (through_b, through_a) = (steered_after([1, 3]), steered_after([3, 1]));
    for host in [&through_b, &through_a] {
        assert_eq!(
            trim_kinds::stored(&host.core, &[Steered::ID]),
            4,
            "the results of q1, q2, q3 and p's first run, none of p's runs that read through a \
             view"
        );
    }
    let p = toy::below("top", &["p"]);
    assert_eq!(given(&through_b, &[&p]), given(&through_a, &[&p]));
    assert_ne!(described(&through_b), described(&through_a));
    let reads = [&through_b, &through_a].map(|host| {
        let held = host.first.as_ref().expect("the host holds n = 2");
        host.core.reads(held, &p)
    });
    assert_ne!(reads[0], reads[1]);
}

/// `top { p = cell[n], q = cell[n] }`, n = `n`: two nodes of one
/// declaration, so their answers on one snapshot have one key.
fn twins(n: i64) -> Vec<(InputKey, Input)> {
    let members = toy::members([("p", toy::cell(&["n"])), ("q", toy::cell(&["n"]))]);
    let mut inputs = vec![toy::named("n", n)];
    inputs.extend(toy::root_scope("top", members));
    inputs
}

/// A debug core whose host has let its first snapshot go. [p] is answered
/// on n = `order[0]`, then on n = `order[1]`, each snapshot let go once
/// its request ends, so that its index goes, and with it the order those
/// answers were filed in. Then [q] on n = 1 and on n = 3, each let go,
/// finds p's results in the store and reaches them in one order in both
/// histories. So both hold no index, store the same results, reached in
/// the same order, and have the same last answers at q and at the scope;
/// the last answer at p is its answer on n = `order[1]`.
fn last_answered_on(order: [i64; 2]) -> Host {
    let mut host = Host::of(true, twins(2));
    host.first = None;
    let (p, q) = (toy::below("top", &["p"]), toy::below("top", &["q"]));
    for n in order {
        host.answered_on_a_snapshot_let_go(twins(n), &p);
    }
    for n in [1, 3] {
        host.answered_on_a_snapshot_let_go(twins(n), &q);
    }
    host
}

/// The last final answer at a path (`Indexes.last`), which the host is
/// given by `Core::last_final`, a pending answer carries, and a run there
/// is handed (`cx.previous`). Where the snapshot it was given on is still
/// held, the order its index filed it in tells it; once that snapshot is
/// let go and its index gone, only the last-answer table does. Here the
/// two histories answer p on n = 1 and n = 3 in the two orders, and a
/// node of p's declaration then reaches both results in one order, so the
/// store's reach stamps do not tell the histories apart either.
#[test]
fn the_last_answer_at_a_path_is_in_the_fingerprint() {
    let (three, one) = (last_answered_on([1, 3]), last_answered_on([3, 1]));
    let [p, q, top] = [
        toy::below("top", &["p"]),
        toy::below("top", &["q"]),
        toy::at("top"),
    ];
    assert_eq!(given(&three, &[&q, &top]), given(&one, &[&q, &top]));
    assert_ne!(described(&three), described(&one));
    let last = [&three, &one].map(|host| {
        let last = host.core.last_final(&p);
        last.map(|last| last.downcast::<i64>())
    });
    assert_eq!(last, [Some(Outcome::of(3)), Some(Outcome::of(1))]);
}

/// A host of a core from `builder` on `store`, holding the snapshot of
/// `inputs` and its edit by n := each of `edits`: [`at`] answered on the
/// snapshot and then on each edit in turn, each request ended.
fn answered_along(
    builder: Builder,
    store: Store,
    inputs: Vec<(InputKey, Input)>,
    at: &Path,
    edits: &[i64],
) -> Host {
    let watch = Watch::default();
    let core = toy::ungated(builder.on_store(store), &watch);
    let mut host = Host::holding(core, watch, inputs);
    let first = host
        .first
        .clone()
        .expect("the host holds the first snapshot");
    host.answered_and_ended(&first, at);
    for n in edits {
        let edited = toy::edited(&first, [toy::named("n", *n)]);
        host.answered_and_ended(&edited, at);
        host.held.push(edited);
    }
    host
}

/// Two cores from `builder`, each answering [`at`] along `edits` from the
/// snapshot of `inputs`, as `answered_along` answers it: the first on an
/// empty store, so that it runs each body, and the second on what a third
/// core filed along the same calls, so that it finds each result by lookup
/// and runs none. Each copy of the store holds the same results, so both
/// file, rank and reach the same results in the same order, and hold the
/// same snapshots.
fn ran_and_found(
    builder: impl Fn() -> Builder,
    inputs: impl Fn() -> Vec<(InputKey, Input)>,
    at: &Path,
    edits: &[i64],
) -> (Host, Host) {
    let filed = answered_along(builder(), Store::default(), inputs(), at, edits);
    let store = filed.core.selected_store(|_| true);
    let ran = answered_along(builder(), Store::default(), inputs(), at, edits);
    let found = answered_along(builder(), store, inputs(), at, edits);
    (ran, found)
}

/// One in two, as a debug-mode sample is set to draw.
fn one_in_two() -> NonZeroU64 {
    NonZeroU64::new(2).expect("2 is not zero")
}

/// Where the sample of claims stands (`Reruns.claims`: which run that
/// claims determinism is drawn next, `Sample.seen % one_in`), which
/// decides which runs the debug mode re-runs. No walk shows it: no walk's
/// core sets `rerun_claims`. Here two cores sampling one in two such runs
/// answer one cell, the one by running its body, which claims determinism
/// and is drawn, and the other by finding its result in a store another
/// core filed: they give the same, and the next run that claims
/// determinism is drawn in the second alone.
#[test]
fn where_the_sample_of_claims_stands_is_in_the_fingerprint() {
    let c = toy::at("c");
    let builder = || toy::with_every_kind().rerun_claims(one_in_two());
    let inputs = || vec![toy::root("c", toy::cell(&["n"])), toy::named("n", 1_i64)];
    let (ran, found) = ran_and_found(builder, inputs, &c, &[]);
    assert_eq!(given(&ran, &[&c]), given(&found, &[&c]));
    let reruns = [&ran, &found].map(|host| host.core.counters().determinism_reruns());
    assert_eq!(reruns, [1, 0], "the cell's run is the first drawn");
    assert_ne!(described(&ran), described(&found));
}

/// Reads the i64 at "n". Handed a value from last time, it returns that
/// very value again (contract 5.6), not claimed deterministic; otherwise
/// it answers n, claimed deterministic. It keeps no state beside its
/// result, so a core holding its results has a fingerprint, and it states
/// no tolerance. It hashes its value, so its result's content holds no
/// nonce.
struct Returning;

impl Kind for Returning {
    type Out = i64;
    const ID: KindId = KindId("fingerprint.returning");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        if let Some(Previous {
            outcome: Outcome::Value(last),
            ..
        }) = cx.previous::<i64, ()>()
        {
            return Produced::NotDeterministic(Outcome::Value(last));
        }
        Produced::Deterministic(Outcome::of(n))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Where the sample of results returned again stands
/// (`Reruns.returned_again`: which run that returns last time's value
/// again is drawn next, `Sample.seen % one_in`). No walk shows it: no
/// walk's core sets `rerun_returned_again`. Here two cores sampling one in
/// two such runs answer a `Returning` root on n = 1 and then on n = 2, the
/// one by running both bodies, the second of which returns 1 again and is
/// drawn, and the other by finding both results in a store another core
/// filed along the same calls, as a result returned again is found on a
/// later snapshot: they give the same, and the next run that returns a
/// value again is drawn in the second alone.
#[test]
fn where_the_sample_of_results_returned_again_stands_is_in_the_fingerprint() {
    let r = toy::at("r");
    let builder = || with_every_kind_and::<Returning>().rerun_returned_again(one_in_two());
    let inputs = || {
        let returning = Declaration::new(Returning::ID).bind("n", toy::input("n"));
        vec![toy::root("r", returning), toy::named("n", 1_i64)]
    };
    let (ran, found) = ran_and_found(builder, inputs, &r, &[2]);
    assert_eq!(given(&ran, &[&r]), given(&found, &[&r]));
    let last = ran.core.last_final(&r).map(|last| last.downcast::<i64>());
    assert_eq!(last, Some(Outcome::of(1)), "n = 2's run returned 1 again");
    let reruns = [&ran, &found].map(|host| host.core.counters().tolerance_reruns());
    assert_eq!(reruns, [1, 0], "n = 2's run is the first drawn");
    assert_ne!(described(&ran), described(&found));
}

/// `top { x = cell[a], y = cell[x, b] }`, a = 1, b = 10, and u = 0, which
/// nothing reads.
fn two_cells_beside_u() -> Vec<(InputKey, Input)> {
    let mut inputs = two_cells(1);
    inputs.push(toy::named("u", 0_i64));
    inputs
}

/// On two cells beside u, [x] answered on the first snapshot, S0. Then,
/// with no turn, [x] opened on S1 = S0 edited by a := 2 and on S2 = S1
/// edited by u := 1; the request on S1 ended; and [x] opened on S3, with
/// a = 1 and u = 1, made as S0 edited by u := 1 where `from_the_first` and
/// as S2 edited by a := 1 otherwise. S3's index inherits from its source's,
/// and its confirmation, started at that open, waits for a turn to take it
/// on: from S0 it walks from u alone, which nothing reads; from S2, whose
/// own confirmation was never taken on, it walks from a and u. The host
/// holds every snapshot. The request on S3 comes back; it was told
/// nothing.
fn confirming_one_index(from_the_first: bool) -> (Host, Request) {
    let mut host = Host::of(true, two_cells_beside_u());
    let _first = host.answered(&[&x()]);
    let first = host
        .first
        .clone()
        .expect("the host holds the first snapshot");
    let opened = |host: &mut Host, on: Snapshot| {
        let request = host
            .core
            .evaluate(&on, toy::demand([&x()]), Budget::unlimited());
        let told = toy::answers(&host.core.take_events(), request.id());
        host.held.push(on);
        (request, told)
    };
    let s1 = toy::edited(&first, [toy::named("a", 2_i64)]);
    let (on_s1, _) = opened(&mut host, s1.clone());
    let s2 = toy::edited(&s1, [toy::named("u", 1_i64)]);
    let (_on_s2, _) = opened(&mut host, s2.clone());
    host.core.end(on_s1);
    host.core.take_events();
    let s3 = match from_the_first {
        true => toy::edited(&first, [toy::named("u", 1_i64)]),
        false => toy::edited(&s2, [toy::named("a", 1_i64)]),
    };
    let (on_s3, told) = opened(&mut host, s3);
    assert!(
        told.is_empty(),
        "S3's request waits for its confirmation: {told:?}"
    );
    (host, on_s3)
}

/// What a confirmation under way still has to check (`Confirming`). Here
/// one index on S3 is under confirmation in both histories, from S0 or
/// from S2, and the two hold the same snapshots, answers and store. Two
/// correct cores tell the same answers on one snapshot, so the two
/// confirmations part only in the work each run does: the counter of
/// index entries touched (contract 2.4) rises by different amounts. No
/// walk reaches two sessions of one account that differ in it
/// alone: the account names the snapshot each index inherited from and
/// each held value was edited from (the snapshot-function skill, "Shown
/// to fail").
#[test]
fn a_confirmation_under_way_from_another_source_is_in_the_fingerprint() {
    let (mut from_s0, on_s3_from_s0) = confirming_one_index(true);
    let (mut from_s2, on_s3_from_s2) = confirming_one_index(false);
    assert_eq!(
        given(&from_s0, &[&x(), &y()]),
        given(&from_s2, &[&x(), &y()])
    );
    assert_ne!(described(&from_s0), described(&from_s2));

    let touched = |host: &Host| host.core.counters().index_entries_touched();
    let before = [&from_s0, &from_s2].map(touched);
    let told = [
        (&mut from_s0, &on_s3_from_s0),
        (&mut from_s2, &on_s3_from_s2),
    ]
    .map(|(host, on_s3)| {
        host.core.run();
        let answer = toy::the_answer(&host.core.take_events(), on_s3, &x());
        answer.downcast::<i64>()
    });
    let one = Answer::Final(Outcome::of(1));
    assert_eq!(told, [one.clone(), one], "S3 is told x = 1 in both");
    let after = [&from_s0, &from_s2].map(touched);
    let rose = [after[0] - before[0], after[1] - before[1]];
    assert_ne!(
        rose[0], rose[1],
        "two confirmations, the same run: index entries touched rose by {} from S0 and by {} from S2",
        rose[0], rose[1]
    );
}

/// On a measure over a shape, with its toy kernel gated: where
/// `turned_between`, [s] opened and turned, its section held at the gate,
/// that request ended, and [s] opened again and turned, which starts a
/// second run's section behind the first; otherwise [s] opened twice, the
/// first request ended, and a turn, which starts the one run's section,
/// held at the gate. Either way the core holds one request, for [s], whose
/// run waits on its section. The first history's first section is in
/// flight with no body to hand its product to.
fn one_request_waiting_on_s(turned_between: bool) -> (Host, GateKeeper, Request) {
    let (mut host, keeper) = Host::gated(a_measure_over_a_shape());
    let s = toy::below("top", &["s"]);
    let first = host.open(&[&s], Budget::unlimited());
    let live = if turned_between {
        assert_eq!(host.core.turn(), Turn::SectionsRunning(1));
        keeper.entered();
        host.core.end(first);
        let live = host.open(&[&s], Budget::unlimited());
        assert_eq!(host.core.turn(), Turn::SectionsRunning(2));
        live
    } else {
        let live = host.open(&[&s], Budget::unlimited());
        host.core.end(first);
        assert_eq!(host.core.turn(), Turn::SectionsRunning(1));
        keeper.entered();
        live
    };
    host.core.take_events();
    (host, keeper, live)
}

/// A section in flight whose body was dropped (`InFlight`). Here the
/// first history's request waits on the second section of two in flight,
/// and the second's on the only one. A wait hands over the earliest
/// section, and a product only to a task that waits on its serial: the
/// first history is told nothing and still has a section running, while
/// the second is told s. No walk reliably reaches two sessions of one
/// account that differ in it alone: the one family whose sessions have an
/// account while sections may run, a trial that makes a box, accounts for
/// the boxes the ungated kernel has made, so whether two such sessions
/// share an account depends on how far the kernel's thread has got (the
/// snapshot-function skill, "Shown to fail").
#[test]
fn a_section_in_flight_whose_body_was_dropped_is_in_the_fingerprint() {
    let s = toy::below("top", &["s"]);
    let (mut dropped, dropped_keeper, on_dropped) = one_request_waiting_on_s(true);
    let (mut one, one_keeper, on_one) = one_request_waiting_on_s(false);
    assert_eq!(given(&dropped, &[&s]), given(&one, &[&s]));
    assert_ne!(described(&dropped), described(&one));

    let waited = [
        (&mut dropped, &dropped_keeper, &on_dropped),
        (&mut one, &one_keeper, &on_one),
    ]
    .map(|(host, keeper, request)| {
        keeper.open();
        let turned = host.core.wait();
        let told = toy::answers(&host.core.take_events(), request.id());
        let told: Vec<_> = told.into_iter().map(|(path, _)| path).collect();
        (turned, told)
    });
    assert_eq!(
        waited,
        [
            (Turn::SectionsRunning(1), vec![]),
            (Turn::Idle, vec![s.clone()]),
        ],
        "only the section of a body still live hands its product to a request"
    );
    drop(dropped_keeper);
    drop(one_keeper);
    for (host, request) in [(&mut dropped, on_dropped), (&mut one, on_one)] {
        host.run();
        host.core.end(request);
        host.run();
    }
}

/// On a measure over a shape, with its toy kernel gated, the host having
/// let go of its first snapshot: [s] asked on a snapshot of side `side`
/// and turned, its section held at the gate; the snapshot let go and the
/// request ended, which drops s's run while its section runs; then the
/// section let through and waited out with no body to hand its product
/// to, and the core run to rest. The core then holds no snapshot, no
/// request and no work, and the scope `top`, worked out on the way to s,
/// in its store.
fn s_dropped_mid_section_on_side(side: i64) -> Host {
    let (mut host, keeper) = Host::gated(a_measure_over_a_shape());
    host.first = None;
    let s = toy::below("top", &["s"]);
    let on = host.core.snapshot(a_measure_over_a_shape_of_side(side));
    let request = host
        .core
        .evaluate(&on, toy::demand([&s]), Budget::unlimited());
    assert_eq!(host.core.turn(), Turn::SectionsRunning(1));
    keeper.entered();
    drop(on);
    host.core.end(request);
    keeper.open();
    assert_eq!(host.core.wait(), Turn::Idle);
    drop(keeper);
    host.run();
    host
}

/// Where runs dropped at a request's end while their section ran had
/// asked that section (`DroppedSections`, since #11941). Each history
/// dropped s's run at its request's end while its section ran, on a
/// snapshot of side 1 or of side 2, and remembers the key that section
/// was asked at, which the side read before it sets. The two give the host
/// the same, and their fingerprints differ. The next request for [s] on a
/// snapshot of side 1 starts s's section at the first history's key: the
/// first counts it as a section started again after a request ended
/// (`Counters::sections_started_again_after_a_request_ended`), the second
/// counts none, and both are told s.
#[test]
fn where_a_run_was_dropped_at_a_request_s_end_while_its_section_ran_is_in_the_fingerprint() {
    let s = toy::below("top", &["s"]);
    let mut at_side_one = s_dropped_mid_section_on_side(1);
    let mut at_side_two = s_dropped_mid_section_on_side(2);
    assert_eq!(given(&at_side_one, &[&s]), given(&at_side_two, &[&s]));
    assert_ne!(described(&at_side_one), described(&at_side_two));

    let next = [&mut at_side_one, &mut at_side_two].map(|host| {
        let before = host
            .core
            .counters()
            .sections_started_again_after_a_request_ended();
        host.answered_on_a_snapshot_let_go(a_measure_over_a_shape_of_side(1), &s);
        let after = host
            .core
            .counters()
            .sections_started_again_after_a_request_ended();
        (after - before, host.core.last_final(&s).is_some())
    });
    assert_eq!(
        next,
        [(1, true), (0, true)],
        "only the history that dropped s's run at the key the next run asks its section at counts the section started again"
    );
}

/// Two hosts in one state but for the result a narrower first request
/// remembered on their source, which still holds for it (task #12070):
/// each made one sibling of its source and let it go, one demanding A,
/// which raced and was remembered, the other A and B, which covered the
/// source's roots and remembered nothing. Their fingerprints differ, and
/// the next first request for A costs them otherwise.
#[test]
fn a_remembered_result_that_still_holds_for_its_source_is_part_of_the_state() {
    let (a, b) = (narrowing_host::r("A"), narrowing_host::r("B"));
    let mut remembering = narrowing_host::Host::new(10);
    let mut covering = narrowing_host::Host::new(10);
    remembering.sibling(std::slice::from_ref(&a));
    covering.sibling(&[a.clone(), b]);
    remembering.core.run();
    covering.core.run();
    let fingerprints = [&remembering, &covering].map(|host| host.core.state_fingerprint());
    assert!(fingerprints.iter().all(Option::is_some), "{fingerprints:?}");
    assert_ne!(fingerprints[0], fingerprints[1]);
    let next = [&mut remembering, &mut covering].map(|host| host.sibling(std::slice::from_ref(&a)));
    assert_ne!(
        next[0], next[1],
        "the next first request for A costs them otherwise"
    );
}

/// A core whose source S, of the solve under a declaring run with u = 2,
/// holds a live request for e, the solve and x, and whose child of S, u
/// from 2 to 3, has opened a request for the solve and x alone and has
/// been given no turn, so that e, back-read by the view opener, has left
/// its index not yet confirmed. Where `shared`, a sibling
/// made the same first request before it and was ended and let go, so
/// that the child took the result the sibling's race remembered on S, and
/// holds e in that result's shared list; otherwise its own race noted e.
fn left_unconfirmed(shared: bool) -> (Core, [Snapshot; 2], [Request; 2]) {
    let e = toy::member("e");
    let solve = toy::below("root", &["e", "i", "solve"]);
    let x = toy::below("root", &["e", "i", "x"]);
    let mut core = narrowing_host::builder().build();
    let source = core.snapshot(narrowing_host::under_a_declaring_run(2));
    let (live, _) = toy::evaluate_to_idle(&mut core, &source, &[&e, &solve, &x]);
    let edit = || toy::edited(&source, [toy::named("u", 3_i64)]);
    if shared {
        let sibling = edit();
        let request = core.evaluate(&sibling, toy::demand([&solve, &x]), Budget::unlimited());
        core.end(request);
        drop(sibling);
        core.run();
        core.take_events();
    }
    let child = edit();
    let request = core.evaluate(&child, toy::demand([&solve, &x]), Budget::unlimited());
    core.take_events();
    (core, [source, child], [live, request])
}

/// Two cores in one state but for how the child holds e, the entry left
/// not yet confirmed: noted by its own race, or in the list of a
/// remembered result it took. Each entry of that list is a bookkeeping
/// step as the walk takes it up (`Counters::bookkeeping_steps`), and one
/// its race noted is not, so their next turns count otherwise and their
/// fingerprints differ.
#[test]
fn an_entry_left_unconfirmed_in_a_remembered_result_s_list_is_part_of_the_state() {
    let mut cores = [false, true].map(left_unconfirmed);
    let fingerprints = cores.each_ref().map(|(core, ..)| core.state_fingerprint());
    assert!(fingerprints.iter().all(Option::is_some), "{fingerprints:?}");
    assert_ne!(fingerprints[0], fingerprints[1]);
    let steps = cores.each_mut().map(|(core, ..)| {
        let before = core.counters().bookkeeping_steps();
        core.turn();
        core.take_events();
        core.counters().bookkeeping_steps() - before
    });
    assert_ne!(
        steps[0], steps[1],
        "their next turns count bookkeeping steps otherwise"
    );
    for (mut core, _snapshots, requests) in cores {
        core.run();
        for request in requests {
            core.end(request);
        }
        core.run();
    }
}

/// The step of the child a call declares at its site 1, and of a member a
/// scope declares there.
fn site() -> Step {
    toy::call_step(&[1], None)
}

/// Root scope top with the cells b over what `over` names, and x over b,
/// beside `others`.
fn x_over_b(
    over: Binding,
    others: impl IntoIterator<Item = (&'static str, Declaration)>,
) -> Vec<(InputKey, Input)> {
    let named = [
        ("b", toy::cell_over([over])),
        ("x", toy::cell_over([toy::sibling(&["b"])])),
    ];
    let members = toy::members(named.into_iter().chain(others));
    toy::root_scope("top", members).into_iter().collect()
}

/// `x_over_b`, b over the node one step below m, a cell of 1: declared by
/// the run of m, a call, where `by_a_run`, and by the value of m, a scope,
/// otherwise.
fn b_over_a_node_below_m(by_a_run: bool) -> Vec<(InputKey, Input)> {
    let m = if by_a_run {
        let site = toy::site(&[1], false, 1, toy::cell_over([]));
        toy::call([], Binding::Constant(toy::input_of(Calls(vec![site]))))
    } else {
        let one = toy::cell_over([toy::constant(1)]);
        let members = toy::input_of(toy::Members([(site(), one)].into()));
        Declaration::new(toy::Scope::ID).bind("members", Binding::Constant(members))
    };
    let below = Binding::Declarer(vec![Step::named("m"), site()]);
    x_over_b(below, [("m", m)])
}

/// [x] answered where b reads the node below m, declared by a run or not as
/// `by_a_run` says; then, on an edit that has b read the last of three
/// cells of 1, the first request ended and its snapshot let go. b is
/// answered again there, alike, and x confirmed as it was filed on the
/// snapshot before, raised above b. Then [x] on both snapshots of the node
/// below m, each let go, in one order in both histories. So both hold the
/// index of the edited snapshot alone, store the same results, reached in
/// the same order, and have the same last answers.
fn x_confirmed_from(by_a_run: bool) -> (Host, Request) {
    let mut host = Host::of(true, b_over_a_node_below_m(by_a_run));
    let first = host.answered(&[&x()]);
    let over = |term: Binding| toy::cell_over([term]);
    let cells = [
        ("t0", over(toy::constant(1))),
        ("t1", over(toy::sibling(&["t0"]))),
        ("t2", over(toy::sibling(&["t1"]))),
    ];
    let from = host.first.take().expect("the host holds the first");
    let edited = toy::edited(&from, x_over_b(toy::sibling(&["t2"]), cells));
    let on_x = toy::demand([&x()]);
    let request = host.core.evaluate(&edited, on_x, Budget::unlimited());
    host.run();
    host.held.push(edited);
    drop(from);
    host.core.end(first);
    host.run();
    for by_a_run in [true, false] {
        host.answered_on_a_snapshot_let_go(b_over_a_node_below_m(by_a_run), &x());
    }
    (host, request)
}

/// Whether something above an entry in the order of a confirmation may
/// change it (`Entry.may_change_from_above`). It stays on an entry
/// confirmed after what gave it is gone, so history can part two states in
/// it alone: here x read a child a run declared, through b, before the edit
/// or did not. It decides what a later confirmation takes for unchanged, so
/// how much work that does.
#[test]
fn whether_something_above_an_entry_may_change_it_is_in_the_fingerprint() {
    let (declared_by_a_run, _on_x) = x_confirmed_from(true);
    let (declared_by_a_value, _on_x_too) = x_confirmed_from(false);
    let b = toy::below("top", &["b"]);
    let paths = [&x(), &b, &toy::at("top")];
    assert_eq!(
        given(&declared_by_a_run, &paths),
        given(&declared_by_a_value, &paths)
    );
    assert_ne!(
        described(&declared_by_a_run),
        described(&declared_by_a_value)
    );
}
