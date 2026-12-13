//! The fingerprint of a core's state (`Core::state_fingerprint`), driven
//! through the host's calls on toy cores built as the snapshot-function
//! walk builds them: every toy kind, the toy kernel making boxes without
//! waiting, an empty store. It answers only in the debug mode, and is
//! equal for two histories that reach one state, whatever the serials and
//! handles each history made on the way.

use reify_eval_core::{Budget, Core, Event, Input, InputKey, Path, Request, Snapshot, Store};

use crate::toy::{self, Watch};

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

fn x() -> Path {
    toy::below("top", &["x"])
}

fn y() -> Path {
    toy::below("top", &["y"])
}

/// A host of one core of every toy kind on an empty store, and of the
/// snapshot of two cells with a = 1.
struct Host {
    core: Core,
    _watch: Watch,
    /// Until the host forgets it.
    first: Option<Snapshot>,
}

impl Host {
    /// A host whose core is in the debug mode, as the walk's are.
    fn debug() -> Self {
        Self::built(true)
    }

    fn built(debug: bool) -> Self {
        let watch = Watch::default();
        let builder = toy::with_every_kind().on_store(Store::default());
        let builder = if debug { builder.debug_mode() } else { builder };
        let mut core = toy::ungated(builder, &watch);
        let first = core.snapshot(two_cells(1));
        Self {
            core,
            _watch: watch,
            first: Some(first),
        }
    }

    /// A request for `paths` on the first snapshot, which may spend
    /// `budget`.
    fn open(&mut self, paths: &[&Path], budget: Budget) -> Request {
        let demand = toy::demand(paths.iter().copied());
        let first = self.first.as_ref().expect("the host holds the first snapshot");
        self.core.evaluate(first, demand, budget)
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
