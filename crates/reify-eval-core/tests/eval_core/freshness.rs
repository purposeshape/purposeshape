//! Freshness (contract 9): what the host is told of a path while its
//! answer is not final, and what becomes of such an answer.

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Event, Failure, Hash128, Input,
    InputKey, Kind, KindId, Outcome, Path, Produced, Request, Snapshot, Turn,
};

use crate::slow::{self, ITERATIONS, SPENT, Slow};
use crate::toy::{self, Cell, Contented, Filed, Got, Measure, Shape, ToyKernel, Watch};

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

    fn size(_out: &Self::Out) -> u64 {
        1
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
    let runs = core.counters().body_runs(Below::ID);
    assert_eq!(runs, 2, "c's run, dropped, and its display of f's partial");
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

/// Works in one section on the toy kernel: three times, reads `cancelled`,
/// reports i and emits 10 i; then waits at the kernel's gate, reads
/// `cancelled` again and answers 40. Nothing in the section waits on the
/// core.
struct Looping;

impl Kind for Looping {
    type Out = i64;
    const ID: KindId = KindId("freshness.looping");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let last = cx
            .exclusive(|kernel: &mut ToyKernel, section| {
                for i in 1..=3_i64 {
                    kernel.cancelled(section);
                    section.progress(i);
                    section.emit(10 * i);
                }
                kernel.pass_gate();
                kernel.cancelled(section);
                40_i64
            })
            .await;
        Produced::Deterministic(Outcome::of(last))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The i64 of each intermediate answer among `events` that went to
/// `request`, with its path.
fn shown_i64(events: &[Event], request: &Request) -> Vec<(Path, Outcome<i64>)> {
    toy::intermediates(events, request.id())
        .into_iter()
        .map(|(path, outcome)| (path, outcome.downcast()))
        .collect()
}

#[test]
fn exclusive_section_handle_offers_cancelled_progress_emit_without_waiting() {
    for end_the_request in [true, false] {
        let watch = Watch::default();
        let builder = Builder::new()
            .kind::<Looping>()
            .expect("a fresh builder has no kinds");
        let (mut core, keeper) = toy::gated(builder, &watch);
        let snapshot = core.snapshot([toy::root("loop", Declaration::new(Looping::ID))]);
        let at = toy::at("loop");
        let request = core.evaluate(&snapshot, toy::roots(&["loop"]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        keeper.entered();
        assert_eq!(core.turn(), Turn::SectionsRunning(1));

        let events = core.take_events();
        let noted: Vec<_> = toy::notes(&events, request.id())
            .into_iter()
            .map(|(path, note)| (path, note.downcast_ref::<i64>().copied()))
            .collect();
        let each_turn = (1..=3).map(|i| (at.clone(), Some(i))).collect::<Vec<_>>();
        assert_eq!(noted, each_turn);
        let partials = [10, 20, 30].map(|partial| (at.clone(), Outcome::of(partial)));
        assert_eq!(shown_i64(&events, &request), partials.to_vec());
        assert!(
            toy::answers(&events, request.id()).is_empty(),
            "the section still runs"
        );

        if end_the_request {
            core.end(request);
            keeper.open();
            core.drain();
            assert!(watch.saw_cancelled());
            assert_eq!(Filed::in_store(&core).of(Looping::ID), 0);
        } else {
            keeper.open();
            core.run();
            let events = core.take_events();
            let told = toy::the_answer(&events, &request, &at).downcast::<i64>();
            assert_eq!(told, Answer::Final(Outcome::of(40)));
            assert!(toy::intermediates(&events, request.id()).is_empty());
            assert_eq!(Filed::in_store(&core).of(Looping::ID), 1);
            core.end(request);
        }
    }
}

#[test]
fn a_body_s_partial_is_told_as_intermediate_then_final() {
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let f = of_r("f");
    let s = core.snapshot(model(420));
    let first = core.evaluate(&s, toy::demand([&f]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let events = core.take_events();
    let partial = (f.clone(), Outcome::of(slow::estimate(420)));
    assert_eq!(shown_i64(&events, &first), vec![partial.clone()]);
    assert!(toy::answers(&events, first.id()).is_empty());

    let second = core.evaluate(&s, toy::demand([&f]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let events = core.take_events();
    assert_eq!(shown_i64(&events, &second), vec![partial]);

    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    for request in [&first, &second] {
        let told = toy::the_answer(&events, request, &f).downcast::<i64>();
        assert_eq!(told, Answer::Final(Outcome::of(420)));
        assert!(toy::intermediates(&events, request.id()).is_empty());
    }
    core.end(first);
    core.end(second);
}

/// Emits a bool, which is not its result's type, then reads the i64 at
/// "n" and answers it.
struct EmitsAnotherType;

impl Kind for EmitsAnotherType {
    type Out = i64;
    const ID: KindId = KindId("freshness.emits_another_type");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        cx.emit(true);
        toy::produced_int(toy::read_int(cx, "n").await)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_partial_of_another_type_than_the_kind_s_result_ends_the_run_naming_both_types() {
    let mut core = Builder::new()
        .kind::<EmitsAnotherType>()
        .expect("a fresh builder has no kinds")
        .build();
    let snapshot = core.snapshot([
        toy::named("n", 1_i64),
        toy::root(
            "e",
            Declaration::new(EmitsAnotherType::ID).bind("n", toy::input("n")),
        ),
    ]);
    let at = toy::at("e");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&at]);
    assert!(toy::intermediates(&events, request.id()).is_empty());
    let wrong = Failure::WrongType {
        expected: std::any::type_name::<i64>(),
        found: std::any::type_name::<bool>(),
    };
    assert_eq!(toy::failed(toy::the_answer(&events, &request, &at)), wrong);
    core.end(request);
}

/// Root scope R of a solve `s` over the unknown `x`, whose one constraint
/// `c` reads `f`, a slow node over `x`, less 300: the first of the
/// candidates 100 and 400 under which `f` is at least 300 is the solution.
fn solve_over_slow() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("x0", 0_i64),
        toy::named("problem", toy::ints([100, 400], 1)),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell(&["x0"])),
            ("f", slow::slow(toy::sibling(&["x"]))),
            (
                "c",
                toy::cell_over([toy::sibling(&["f"]), toy::constant(-300)]),
            ),
            ("s", toy::solve_over(&["x"], &[&["c"]])),
        ]),
    ));
    inputs
}

#[test]
fn a_partial_published_under_a_view_is_told_to_nobody() {
    let builder = || slow::with_slow(toy::with_solve());
    let solved = of_r("s");
    let mut core = toy::ungated(builder(), &Watch::default());
    let snapshot = core.snapshot(solve_over_slow());
    let request = core.evaluate(&snapshot, toy::demand([&solved]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let shown = events
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Answered {
                    answer: Answer::Intermediate(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!(shown, 0);
    let told = toy::got(toy::the_answer(&events, &request, &solved));
    assert_eq!(told, Got::solution(400));
    core.end(request);

    let mut fresh = toy::ungated(builder(), &Watch::default());
    let snapshot = fresh.snapshot(solve_over_slow());
    let request = fresh.evaluate(&snapshot, toy::demand([&solved]), Budget::unlimited());
    fresh.run();
    let fresh_told = toy::got(toy::the_answer(&fresh.take_events(), &request, &solved));
    assert_eq!(told, fresh_told);
    fresh.end(request);
}

/// Whether what `value` names is below `BOUND`.
fn below_bound(value: Binding) -> Declaration {
    Declaration::new(Below::ID)
        .bind("value", value)
        .bind("bound", toy::constant(BOUND))
}

/// The inputs of contract Example 7 as toy kinds, with "n" set to 420 and
/// "unrelated", which nothing reads, to 1: root scopes R and Q, identical
/// instances, each of `p`, slow over "n", which publishes 350 before it
/// answers 420; `peak`, a cell over p; `verdict`, whether peak is below
/// `BOUND`; and `extra` with it.
fn example_7(extra: &[(&str, Declaration)]) -> Vec<(InputKey, Input)> {
    let members = || {
        let mut members = toy::members([
            ("p", slow::slow(toy::input("n"))),
            ("peak", toy::cell_over([toy::sibling(&["p"])])),
            ("verdict", below_bound(toy::sibling(&["peak"]))),
        ]);
        members.0.extend(toy::members(extra.iter().cloned()).0);
        members
    };
    let mut inputs = vec![toy::named("n", 420_i64), toy::named("unrelated", 1_i64)];
    inputs.extend(toy::root_scope("R", members()));
    inputs.extend(toy::root_scope("Q", members()));
    inputs
}

/// The bool of each intermediate answer among `events` that went to
/// `request`, with its path.
fn shown_bool(events: &[Event], request: &Request) -> Vec<(Path, Outcome<bool>)> {
    toy::intermediates(events, request.id())
        .into_iter()
        .map(|(path, outcome)| (path, outcome.downcast()))
        .collect()
}

#[test]
fn reader_of_an_emitted_partial_is_recomputed_when_the_input_becomes_final() {
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let [peak, verdict] = ["peak", "verdict"].map(of_r);
    let s = core.snapshot(example_7(&[]));
    let watching = core.evaluate(&s, toy::demand([&verdict]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let events = core.take_events();
    let partial_verdict = (verdict.clone(), Outcome::of(350 < BOUND));
    assert_eq!(shown_bool(&events, &watching), vec![partial_verdict]);
    let peeking = core.evaluate(&s, toy::demand([&peak]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let events = core.take_events();
    assert_eq!(
        shown_i64(&events, &peeking),
        vec![(peak.clone(), Outcome::of(350))]
    );
    let filed = Filed::in_store(&core);
    assert_eq!((filed.of(Cell::ID), filed.of(Below::ID)), (0, 0));

    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    let told = toy::the_answer(&events, &watching, &verdict).downcast::<bool>();
    assert_eq!(told, Answer::Final(Outcome::of(420 < BOUND)));
    let told = toy::the_answer(&events, &peeking, &peak).downcast::<i64>();
    assert_eq!(told, Answer::Final(Outcome::of(420)));
    core.end(watching);
    core.end(peeking);

    let s2 = toy::edited(&s, [toy::named("unrelated", 2_i64)]);
    let kinds = [Slow::ID, Cell::ID, Below::ID];
    let before = toy::Work::of(&core, &kinds);
    let told = toy::answer_alone_and_end(&mut core, &s2, &verdict).downcast::<bool>();
    assert_eq!(told, Answer::Final(Outcome::of(420 < BOUND)));
    let [q_p, q_peak, q_verdict] = ["p", "peak", "verdict"].map(|name| toy::below("Q", &[name]));
    let told = toy::answers_to(&mut core, &s2, &[&q_p, &q_peak, &q_verdict]);
    let ints: Vec<_> = told[..2].iter().cloned().map(toy::got).collect();
    assert_eq!(ints, [Got::Int(420), Got::Int(420)]);
    let told = told[2].clone().downcast::<bool>();
    assert_eq!(told, Answer::Final(Outcome::of(420 < BOUND)));
    let runs = toy::Work::of(&core, &kinds).since(&before).runs();
    assert_eq!(
        runs, 0,
        "no body runs for S2 or for the identical instances"
    );
}

#[test]
fn a_reader_whose_display_would_wait_on_unanswered_work_is_shown_nothing_and_starts_no_work() {
    let asked_later = toy::cell(&["unrelated"]);
    let over = |terms: &[&str]| toy::cell_over(terms.iter().map(|term| toy::sibling(&[term])));
    let resolved_while_held = |reader: Declaration| {
        let extra = [("later", asked_later.clone()), ("reader", reader)];
        let (mut core, keeper) = toy::gated(builder(), &Watch::default());
        let s = core.snapshot(example_7(&extra));
        let reading = of_r("reader");
        let request = core.evaluate(&s, toy::demand([&reading]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        let shown = shown_i64(&core.take_events(), &request);
        let resolved = core.counters().paths_resolved();
        keeper.let_one_through();
        core.run();
        core.end(request);
        (shown, resolved)
    };
    let (shown, resolved) = resolved_while_held(over(&["peak", "later"]));
    assert_eq!(shown, vec![], "its display would wait on `later`");
    let (shown, resolved_without_later) = resolved_while_held(over(&["peak"]));
    assert_eq!(shown, vec![(of_r("reader"), Outcome::of(350))]);
    assert_eq!(
        resolved, resolved_without_later,
        "the display resolved no path"
    );
}

#[test]
fn readers_that_read_each_other_through_a_partial_end_their_display() {
    let over = |terms: &[&str]| toy::cell_over(terms.iter().map(|term| toy::sibling(&[term])));
    let extra = [("a", over(&["peak", "b"])), ("b", over(&["peak", "a"]))];
    let [a, b] = ["a", "b"].map(of_r);
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let s = core.snapshot(example_7(&extra));
    let request = core.evaluate(&s, toy::demand([&a, &b]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    let told: Vec<_> = [&a, &b]
        .map(|path| toy::got(toy::answer_at(&events, &request, path)))
        .to_vec();
    core.end(request);

    let mut fresh = toy::ungated(builder(), &Watch::default());
    let s = fresh.snapshot(example_7(&extra));
    let request = fresh.evaluate(&s, toy::demand([&a, &b]), Budget::unlimited());
    fresh.run();
    let events = fresh.take_events();
    let fresh_told: Vec<_> = [&a, &b]
        .map(|path| toy::got(toy::answer_at(&events, &request, path)))
        .to_vec();
    assert_eq!(told, fresh_told);
    fresh.end(request);
}

/// What a body was given from last time at its path, as it reports it.
#[derive(Debug, PartialEq)]
struct Recalled(Option<i64>);

/// Reports, as a note of progress, the i64 `cx.previous` gives it, then
/// works as slow does.
struct Recalling;

impl Kind for Recalling {
    type Out = i64;
    const ID: KindId = KindId("freshness.recalling");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let given = cx.previous::<i64, ()>().map(|previous| previous.outcome);
        let recalled = match given {
            Some(Outcome::Value(value)) => Some(*value),
            _ => None,
        };
        cx.progress(Recalled(recalled));
        <Slow as Kind>::run(cx).await
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn intermediate_answer_becomes_final_in_its_snapshot_and_descendants() {
    let builder = || {
        builder()
            .kind::<Recalling>()
            .expect("the recalling kind's id is its own")
    };
    let inputs = |n: i64, unrelated: i64| {
        let mut inputs = vec![toy::named("n", n), toy::named("unrelated", unrelated)];
        inputs.extend(toy::root_scope(
            "R",
            toy::members([
                (
                    "x",
                    Declaration::new(Recalling::ID).bind("n", toy::input("n")),
                ),
                ("r", toy::cell_over([toy::sibling(&["x"])])),
            ]),
        ));
        inputs
    };
    let [x, r] = ["x", "r"].map(of_r);
    let (mut core, keeper, faults) = toy::gated_with_faults(builder(), &Watch::default());
    let s0 = core.snapshot(inputs(420, 1));
    let a = core.evaluate(&s0, toy::demand([&r]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let partial = vec![(r.clone(), Outcome::of(slow::estimate(420)))];
    assert_eq!(shown_i64(&core.take_events(), &a), partial);

    let s1 = toy::edited(&s0, [toy::named("unrelated", 2_i64)]);
    let b = core.evaluate(&s1, toy::demand([&r]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(shown_i64(&core.take_events(), &b), partial);

    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    for (request, snapshot_inputs) in [(&a, inputs(420, 1)), (&b, inputs(420, 2))] {
        let (fresh, _) = toy::fresh_on_kernel(builder(), snapshot_inputs, std::slice::from_ref(&r));
        let told = toy::the_answer(&events, request, &r).downcast::<i64>();
        assert_eq!(told, Answer::Final(Outcome::of(fresh[0])));
    }
    assert_eq!(core.counters().body_runs(Recalling::ID), 1, "one run of x");
    core.end(a);
    core.end(b);

    let s2 = toy::edited(&s1, [toy::named("n", 300_i64)]);
    faults.arm(1);
    let c = core.evaluate(&s2, toy::demand([&r]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    let told = toy::the_answer(&events, &c, &r).downcast::<i64>();
    assert_eq!(
        told,
        spent(Some(Outcome::of(420))),
        "the last final, never the partial"
    );
    let recalled: Vec<_> = toy::notes(&events, c.id())
        .into_iter()
        .filter_map(|(path, note)| {
            let recalled = note.downcast_ref::<Recalled>()?;
            Some((path, recalled.0))
        })
        .collect();
    assert_eq!(
        recalled,
        vec![(x, Some(420))],
        "previous gives the last final"
    );
    core.end(c);
}
