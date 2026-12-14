//! Freshness (contract 9): what the host is told of a path while its
//! answer is not final, and what becomes of such an answer.

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Event, Failure, Hash128, Input, InputKey, Kind,
    KindId, Outcome, Path, Produced, Request, Snapshot, Turn,
};

use crate::slow::{self, ITERATIONS, SPENT, Slow};
use crate::toy::{self, Cell, Contented, Filed, Measure, Shape, Watch};

/// The bound the toy constraint of these tests holds its value below.
const BOUND: i64 = 400;

/// Whether the i64 at "value" is below the i64 at "bound": a toy
/// constraint. Absent at either is its answer, and a failed read makes it
/// blocked by the ref.
struct Below;

impl Kind for Below {
    type Out = bool;
    const ID: KindId = KindId("freshness.below");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<bool> {
        let mut read = [0; 2];
        for (slot, name) in read.iter_mut().zip(["value", "bound"]) {
            *slot = match toy::read_int(cx, name).await {
                Ok(Some(value)) => value,
                Ok(None) => return Produced::Deterministic(Outcome::Absent),
                Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            };
        }
        let [value, bound] = read;
        Produced::Deterministic(Outcome::of(value < bound))
    }

    fn content(out: &bool) -> Option<Hash128> {
        Some(out.content())
    }
}

/// Every toy kind of root scopes, the slow kind and `Below`.
fn builder() -> Builder {
    slow::with_slow(toy::with_scope())
        .kind::<Below>()
        .expect("the constraint's id is its own")
}

/// The inputs of root scope R, with the input "n" set to `n` and the input
/// "unrelated", which nothing reads, to 1. R's members: `f`, slow over
/// "n"; `c` and `c_again`, one declaration at two paths, whether f is below
/// `BOUND`; `reader` and `other_reader`, cells over f; `apart`, a cell
/// over "unrelated".
fn model(n: i64) -> Vec<(InputKey, Input)> {
    let below_bound = || {
        Declaration::new(Below::ID)
            .bind("value", toy::sibling(&["f"]))
            .bind("bound", toy::constant(BOUND))
    };
    let reader = || toy::cell_over([toy::sibling(&["f"])]);
    let mut inputs = vec![toy::named("n", n), toy::named("unrelated", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("f", slow::slow(toy::input("n"))),
            ("c", below_bound()),
            ("c_again", below_bound()),
            ("reader", reader()),
            ("other_reader", reader()),
            ("apart", toy::cell(&["unrelated"])),
        ]),
    ));
    inputs
}

/// The path of R's member `name`.
fn of_r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// A request for `paths` on `snapshot`, run until nothing is running,
/// and the events of that run.
fn run_request(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> (Request, Vec<Event>) {
    let request = core.evaluate(
        snapshot,
        toy::demand(paths.iter().copied()),
        Budget::unlimited(),
    );
    core.run();
    (request, core.take_events())
}

/// The events of running `core` until nothing is running, taken after
/// every turn and every wait.
fn run_watching(core: &mut Core) -> Vec<Event> {
    let mut told = Vec::new();
    let mut turn = core.turn();
    loop {
        told.extend(core.take_events());
        if turn == Turn::Idle {
            return told;
        }
        turn = core.wait();
    }
}

/// The pending answer of a path whose run met the slow kind's transient
/// fault, with `last` the last final result its path had.
fn spent<T: ?Sized>(last: Option<Outcome<T>>) -> Answer<T> {
    Answer::Pending {
        last,
        failure: SPENT,
    }
}

#[test]
fn a_pending_answer_carries_the_last_final_result_of_its_path() {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let [f, reader, other_reader] = ["f", "reader", "other_reader"].map(of_r);
    let s1 = core.snapshot(model(420));
    let (first, events) = run_request(&mut core, &s1, &[&f, &reader]);
    for path in [&f, &reader] {
        let told = toy::answer_at(&events, &first, path).downcast::<i64>();
        assert_eq!(told, Answer::Final(Outcome::of(420)), "at {path:?}");
    }
    core.end(first);

    let s2 = toy::edited(&s1, [toy::named("n", 300_i64)]);
    faults.arm(1);
    let (second, events) = run_request(&mut core, &s2, &[&f, &reader, &other_reader]);
    for path in [&f, &reader] {
        let told = toy::answer_at(&events, &second, path).downcast::<i64>();
        assert_eq!(told, spent(Some(Outcome::of(420))), "at {path:?}");
    }
    let never_answered = toy::answer_at(&events, &second, &other_reader).downcast::<i64>();
    assert_eq!(never_answered, spent(None));
    core.end(second);
}

#[test]
fn a_transient_failure_does_not_survive_into_a_later_snapshot() {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let [c, c_again] = ["c", "c_again"].map(of_r);
    let s = core.snapshot(model(420));
    faults.arm(1);
    let (request, mut told) = run_request(&mut core, &s, &[&c]);
    let at_c = toy::answer_at(&told, &request, &c).downcast::<bool>();
    assert_eq!(at_c, spent(None));
    assert_eq!(core.counters().body_runs(Below::ID), 1);
    let filed = Filed::in_store(&core);
    assert_eq!((filed.of(Below::ID), filed.of(Slow::ID)), (0, 0));
    core.end(request);

    let s2 = toy::edited(&s, [toy::named("unrelated", 2_i64)]);
    let (request, events) = run_request(&mut core, &s2, &[&c]);
    let at_c = toy::answer_at(&events, &request, &c).downcast::<bool>();
    assert_eq!(at_c, Answer::Final(Outcome::of(420 < BOUND)));
    told.extend(events);
    let runs = core.counters().body_runs(Below::ID);

    let (again, events) = run_request(&mut core, &s2, &[&c_again]);
    let at_c_again = toy::answer_at(&events, &again, &c_again).downcast::<bool>();
    assert_eq!(at_c_again, Answer::Final(Outcome::of(420 < BOUND)));
    assert_eq!(core.counters().body_runs(Below::ID), runs);
    told.extend(events);
    let blocked = told.iter().filter(|event| {
        matches!(
            event,
            Event::Answered {
                answer: Answer::Final(Outcome::Failure(Failure::BlockedBy { .. })),
                ..
            }
        )
    });
    assert_eq!(blocked.count(), 0);
    core.end(request);
    core.end(again);
}

#[test]
fn progress_reaches_watcher_and_never_changes_result_or_key() {
    let [f, reader] = ["f", "reader"].map(of_r);
    let demanded = [&f, &reader];
    let mut watched = toy::ungated(builder(), &Watch::default());
    let s = watched.snapshot(model(420));
    let request = watched.evaluate(&s, toy::demand(demanded), Budget::unlimited());
    let told = run_watching(&mut watched);
    let notes: Vec<_> = toy::notes(&told, request.id())
        .into_iter()
        .map(|(path, note)| (path, note.downcast_ref::<(i64, i64)>().copied()))
        .collect();
    let each_iteration: Vec<_> = (1..=ITERATIONS)
        .map(|i| (f.clone(), Some((i, slow::residual(420, i)))))
        .collect();
    assert_eq!(notes, each_iteration);

    let mut unwatched = toy::ungated(builder(), &Watch::default());
    let s_again = unwatched.snapshot(model(420));
    let again = unwatched.evaluate(&s_again, toy::demand(demanded), Budget::unlimited());
    unwatched.run();
    let told_again = unwatched.take_events();
    for path in demanded {
        let watched_answer = toy::answer_at(&told, &request, path).downcast::<i64>();
        let unwatched_answer = toy::answer_at(&told_again, &again, path).downcast::<i64>();
        assert_eq!(watched_answer, unwatched_answer, "at {path:?}");
    }
    let looked_up = |core: &Core| {
        let counters = core.counters();
        (counters.store_lookups(), counters.index_entries_touched())
    };
    assert_eq!(looked_up(&watched), looked_up(&unwatched));
    watched.end(request);
    unwatched.end(again);

    for store in [watched.into_store(), unwatched.into_store()] {
        let mut found = builder().on_store(store).build();
        let equal = found.snapshot(model(420));
        let answer = toy::answer_alone_and_end(&mut found, &equal, &reader);
        assert_eq!(answer.downcast::<i64>(), Answer::Final(Outcome::of(420)));
        let counters = found.counters();
        let runs = (counters.body_runs(Cell::ID), counters.body_runs(Slow::ID));
        assert_eq!(runs, (0, 0));
    }
}

#[test]
fn a_section_s_progress_reaches_a_request_that_demands_only_a_reader_of_its_node() {
    let builder = toy::with_scope()
        .kind::<Shape>()
        .and_then(|builder| builder.kind::<Measure>())
        .expect("distinct kinds");
    let (mut core, keeper) = toy::gated_after_progress(builder, &Watch::default());
    let [made, measured, apart] = ["box", "measured", "apart"].map(of_r);
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("unrelated", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("box", toy::shape("side")),
            ("measured", toy::measure(toy::sibling(&["box"]))),
            ("apart", toy::cell(&["unrelated"])),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let reading = core.evaluate(&snapshot, toy::demand([&measured]), Budget::unlimited());
    let other = core.evaluate(&snapshot, toy::demand([&apart]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    keeper.progressed();
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    let events = core.take_events();
    let notes = toy::notes(&events, reading.id());
    assert_eq!(notes.len(), 1, "one note, for the box the measure reads");
    assert_eq!(notes[0].0, made);
    assert_eq!(notes[0].1.downcast_ref::<i64>(), Some(&2));
    assert!(toy::notes(&events, other.id()).is_empty());
    keeper.open_after_progress();
    core.run();
    core.end(reading);
    core.end(other);
}

#[test]
fn a_body_s_progress_reaches_a_request_that_demands_only_a_reader_of_its_node() {
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let [f, reader, apart] = ["f", "reader", "apart"].map(of_r);
    let s = core.snapshot(model(420));
    let reading = core.evaluate(&s, toy::demand([&reader]), Budget::unlimited());
    let other = core.evaluate(&s, toy::demand([&apart]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    let events = core.take_events();
    let noted: Vec<_> = toy::notes(&events, reading.id())
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    let each_iteration = usize::try_from(ITERATIONS).expect("a few iterations");
    assert_eq!(noted, vec![f; each_iteration]);
    assert!(toy::notes(&events, other.id()).is_empty());
    keeper.let_one_through();
    core.run();
    core.end(reading);
    core.end(other);
}
