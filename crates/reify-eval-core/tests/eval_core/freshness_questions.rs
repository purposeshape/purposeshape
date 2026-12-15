//! The two questions of freshness the text left to Leo (Q-C10 and
//! Q-C22), each with the models on which he ruled them on 2026-12-15
//! (esc-10574-4; contract 9 and Part C). Q-C10, "Told the final
//! (Recommended)": a request told a path pending because of a failure
//! outside the inputs still demands it, and is told its final answer once
//! its snapshot has one, not the intermediate answers on the way. Q-C22,
//! "Keep nothing, as built (Recommended)": nothing of a dropped run is kept,
//! the intermediate answers shown from its partial included.

use reify_eval_core::{
    Answer, Budget, Builder, Cx, Declaration, Demand, Event, Hash128, Input, InputKey, Kind,
    KindId, Outcome, Path, Produced, RequestId,
};

use crate::slow::{self, SPENT, Slow};
use crate::toy::{self, Cell, Contented, Watch};

/// Reads the i64 at "first", then answers the i64 at "then": a reader of
/// what "then" names that does not wait on it until "first" is answered. A
/// failed read of "first" makes it blocked by the ref.
struct ThenRead;

impl Kind for ThenRead {
    type Out = i64;
    const ID: KindId = KindId("freshness_questions.then_read");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        if let Err(failure) = toy::read_int(cx, "first").await {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        toy::produced_int(toy::read_int(cx, "then").await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy kinds of root scopes, slow and `ThenRead`.
fn builder() -> Builder {
    slow::with_slow(toy::with_scope())
        .kind::<ThenRead>()
        .expect("then-read's id is its own")
}

/// The members of a root scope: `f`, slow over the input "n", and `c`, a
/// cell over f.
fn slow_and_cell() -> [(&'static str, Declaration); 2] {
    [
        ("f", slow::slow(toy::input("n"))),
        ("c", toy::cell_over([toy::sibling(&["f"])])),
    ]
}

/// Root scope R: `f`, slow over the input "n" = 420, and `c`, a cell over
/// f.
fn model() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("n", 420_i64)];
    inputs.extend(toy::root_scope("R", toy::members(slow_and_cell())));
    inputs
}

/// Every answer `request` was told at `at` among `events`, in order,
/// intermediate ones included.
fn told_at(events: &[Event], request: RequestId, at: &Path) -> Vec<Answer<i64>> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if *to == request && path == at => Some(answer.clone().downcast::<i64>()),
            _ => None,
        })
        .collect()
}

/// The pending answer of a path whose run met slow's transient fault, with
/// `last` the last final result its path had.
fn spent(last: Option<i64>) -> Answer<i64> {
    Answer::Pending {
        last: last.map(Outcome::of),
        failure: SPENT,
    }
}

fn final_of(value: i64) -> Answer<i64> {
    Answer::Final(Outcome::of(value))
}

/// Q-C10, the two-request model: f fails outside the inputs once; request
/// A, demanding c, is told pending; request B, on the same snapshot,
/// demanding c, is told the final answer, which the snapshot's index then
/// holds. As ruled ("Told the final (Recommended)", esc-10574-4): "A
/// request told that a path is pending because of a failure outside the
/// inputs still demands it, and the core starts no work for it on that
/// account. When its snapshot comes to have a final answer at that path,
/// the request is told it; it is not told the intermediate answers on the
/// way." So A is told the final with B, and nothing between: B's run's
/// intermediate answer goes to B only.
#[test]
fn a_request_told_pending_is_told_the_final_when_another_request_on_its_snapshot_computes_it() {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let c = toy::below("R", &["c"]);
    let snapshot = core.snapshot(model());
    faults.arm(1);
    let a = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let intermediate = Answer::Intermediate(Outcome::of(slow::estimate(420)));
    assert_eq!(
        told_at(&events, a.id(), &c),
        vec![intermediate.clone(), spent(None)]
    );
    let runs = core.counters().body_runs(Slow::ID);

    let b = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        told_at(&events, b.id(), &c),
        vec![intermediate, final_of(420)]
    );
    assert_eq!(
        told_at(&events, a.id(), &c),
        vec![final_of(420)],
        "A is told the final, and nothing between its pending and it"
    );
    assert_eq!(
        core.counters().body_runs(Slow::ID),
        runs + 1,
        "f ran again for B, not for A"
    );

    let runs = core.counters().body_runs(Cell::ID);
    let third = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, third.id(), &c), vec![final_of(420)]);
    assert_eq!(
        core.counters().body_runs(Cell::ID),
        runs,
        "c is in the snapshot's index"
    );
    assert_eq!(told_at(&events, a.id(), &c), vec![], "A is told c once");
    for request in [a, b, third] {
        core.end(request);
    }
}

/// Root scope R: `f`, slow over the input "n" = 420; `c`, a cell over f;
/// `s`, slow over the input "m" = 7; and `d`, which reads s and then c.
fn read_after_slow() -> Vec<(InputKey, Input)> {
    let then_read = Declaration::new(ThenRead::ID)
        .bind("first", toy::sibling(&["s"]))
        .bind("then", toy::sibling(&["c"]));
    let [f, c] = slow_and_cell();
    let mut inputs = vec![toy::named("n", 420_i64), toy::named("m", 7_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([f, c, ("s", slow::slow(toy::input("m"))), ("d", then_read)]),
    ));
    inputs
}

/// Q-C10, the model that decided the ruling: ONE request demands c and d;
/// f fails outside the inputs once while s, which d reads before c, is
/// held at the kernel's gate, so d does not yet wait on c and the request
/// is told c pending. Once s is let through, d's read of c works c out
/// again (`Executor::ensure`), f's new run meets no fault, and d is told a
/// final computed from c. As ruled ("Told the final (Recommended)",
/// esc-10574-4), the request, which still demands c, is told c's final
/// answer too, equal to what d read, and not the intermediate answers on
/// the way.
#[test]
fn a_request_told_pending_is_told_the_final_when_its_own_later_read_works_the_path_out() {
    let (mut core, keeper, faults) = toy::gated_with_faults(builder(), &Watch::default());
    let [c, d] = ["c", "d"].map(|name| toy::below("R", &[name]));
    let snapshot = core.snapshot(read_after_slow());
    faults.arm(1);
    let a = core.evaluate(
        &snapshot,
        Demand::of([c.clone(), d.clone()]),
        Budget::unlimited(),
    );
    core.turn();
    keeper.let_one_through();
    core.wait();
    let mut events = core.take_events();
    assert_eq!(
        told_at(&events, a.id(), &c).last(),
        Some(&spent(None)),
        "f's last step met the fault while s's is held"
    );
    let finals_at_d = |events: &[Event]| {
        told_at(events, a.id(), &d)
            .into_iter()
            .filter(|answer| matches!(answer, Answer::Final(_)))
            .count()
    };
    assert_eq!(finals_at_d(&events), 0, "d still waits on s");

    drop(keeper);
    core.run();
    events.extend(core.take_events());
    let at_d = told_at(&events, a.id(), &d);
    assert_eq!(at_d.last(), Some(&final_of(420)), "d read c's final");
    let at_c = told_at(&events, a.id(), &c);
    let pending = at_c
        .iter()
        .position(|answer| *answer == spent(None))
        .expect("c was told pending");
    assert_eq!(
        at_c[pending + 1..],
        [final_of(420)],
        "after its pending, c is told the final d read, and nothing else"
    );
    core.end(a);
}

/// Q-C10, a demand that drops the path: after the request's pending at c,
/// its demand is replaced by one without c (keeping `apart`), and another
/// request computes c: the request, no longer demanding c, is told nothing
/// at c. Its demand then adds c again, and it is told c's final, which the
/// snapshot's index answers with no new run: the ruled "A host that wants
/// the path worked out again removes it from the request's demand and adds
/// it again" (esc-10574-4).
#[test]
fn a_request_that_no_longer_demands_a_path_told_pending_is_not_told_its_final() {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let [c, apart] = ["c", "apart"].map(|name| toy::below("R", &[name]));
    let mut inputs = vec![toy::named("n", 420_i64), toy::named("unrelated", 1_i64)];
    let [f, cell] = slow_and_cell();
    inputs.extend(toy::root_scope(
        "R",
        toy::members([f, cell, ("apart", toy::cell(&["unrelated"]))]),
    ));
    let snapshot = core.snapshot(inputs);
    faults.arm(1);
    let a = core.evaluate(
        &snapshot,
        Demand::of([c.clone(), apart.clone()]),
        Budget::unlimited(),
    );
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, a.id(), &c).last(), Some(&spent(None)));
    assert_eq!(told_at(&events, a.id(), &apart), vec![final_of(1)]);

    core.replace_demand(&a, Demand::of([apart.clone()]));
    let b = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, b.id(), &c).last(), Some(&final_of(420)));
    assert_eq!(
        told_at(&events, a.id(), &c),
        vec![],
        "A no longer demands c"
    );

    let runs = (
        core.counters().body_runs(Slow::ID),
        core.counters().body_runs(Cell::ID),
    );
    core.replace_demand(&a, Demand::of([c.clone(), apart.clone()]));
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, a.id(), &c), vec![final_of(420)]);
    assert_eq!(told_at(&events, a.id(), &apart), vec![], "still demanded");
    assert_eq!(
        (
            core.counters().body_runs(Slow::ID),
            core.counters().body_runs(Cell::ID)
        ),
        runs,
        "the snapshot's index answers c"
    );
    core.end(a);
    core.end(b);
}

/// Q-C10 on an inheriting snapshot (the ruling: "Draw the fault switch on
/// an inheriting snapshot too"): S1 answers c over f and a live request on
/// S1 keeps it; S2 = S1 with n changed inherits c, whose re-check awaits f,
/// which runs again and meets the fault (`Confirming::dropped`); request A
/// on S2 is told c pending, with S1's final as its last. Request B on S2
/// demanding c is then told the final, and so is A, which still demands
/// it.
#[test]
fn a_request_told_pending_during_the_recheck_of_an_inherited_entry_is_told_the_final_when_it_is_worked_out()
 {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let c = toy::below("R", &["c"]);
    let s1 = core.snapshot(model());
    let keeping = core.evaluate(&s1, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        told_at(&events, keeping.id(), &c).last(),
        Some(&final_of(420))
    );

    let s2 = toy::edited(&s1, [toy::named("n", 300_i64)]);
    // Two faults: f's re-check differs at n, so the walk runs f again, with
    // nothing waiting on it, and that run spends the first fault; c's
    // re-check then awaits f's next run, which spends the second. Armed for
    // one, that next run meets none and A is told c's final at once.
    faults.arm(2);
    let a = core.evaluate(&s2, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    faults.arm(0);
    let events = core.take_events();
    assert_eq!(
        told_at(&events, a.id(), &c).last(),
        Some(&spent(Some(420))),
        "c's re-check awaited f, whose run met the fault"
    );

    let b = core.evaluate(&s2, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, b.id(), &c).last(), Some(&final_of(300)));
    assert_eq!(
        told_at(&events, a.id(), &c),
        vec![final_of(300)],
        "A still demands c, and is told its final"
    );
    for request in [keeping, a, b] {
        core.end(request);
    }
}

/// Q-C10, two identical instances (the ruled sentence: "Of two identical
/// instances, one may stay pending while the other is final, until it is
/// demanded again"): root scopes R and S each hold f, slow over "n", and c,
/// a cell over f. S's c joins the run of R's c; R's f meets the fault, so
/// R's c is told pending and S's c, released, runs its own body and is
/// told final. R's c stays pending, since its own snapshot has no final at
/// its path. Removing it from the demand and adding it again tells it the
/// final, which the store answers, with no cell body run.
#[test]
fn of_two_identical_instances_one_may_stay_pending_until_it_is_demanded_again() {
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let [c, c2] = ["R", "S"].map(|root| toy::below(root, &["c"]));
    let mut inputs = vec![toy::named("n", 420_i64)];
    for root in ["R", "S"] {
        inputs.extend(toy::root_scope(root, toy::members(slow_and_cell())));
    }
    let snapshot = core.snapshot(inputs);
    faults.arm(1);
    let a = core.evaluate(
        &snapshot,
        Demand::of([c.clone(), c2.clone()]),
        Budget::unlimited(),
    );
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, a.id(), &c).last(), Some(&spent(None)));
    assert_eq!(told_at(&events, a.id(), &c2).last(), Some(&final_of(420)));
    assert!(
        !told_at(&events, a.id(), &c).contains(&final_of(420)),
        "R's c stays pending: its snapshot has no final at its path"
    );

    let runs = core.counters().body_runs(Cell::ID);
    core.replace_demand(&a, Demand::of([c2.clone()]));
    core.replace_demand(&a, Demand::of([c.clone(), c2.clone()]));
    core.run();
    let events = core.take_events();
    assert_eq!(told_at(&events, a.id(), &c), vec![final_of(420)]);
    assert_eq!(
        core.counters().body_runs(Cell::ID),
        runs,
        "the store answers R's c"
    );
    core.end(a);
}

/// Q-C22: what is a reader shown after the run whose partial it was shown
/// is dropped? Smallest model: f publishes 350 and is held in its last
/// step; c, over f, is shown `Intermediate(350)` to request A. A's demand
/// is replaced by nothing, which drops f and c, and then by c again, f
/// running again from the start and not yet past its emit. As built
/// (contract 2.5: "Cancelling a body is dropping it. Nothing it did is
/// stored"), A is told nothing new at c until f's new run publishes. The
/// other reading keeps the intermediate answers of a dropped run's readers
/// and tells `Intermediate(350)` at once. Its form with a transient
/// failure: f fails outside the inputs after emitting, and A is told c
/// pending after its intermediate answer.
#[test]
fn q_c22_a_reader_shown_intermediate_on_a_dropped_run_s_partial_goes_back_to_pending() {
    let c = toy::below("R", &["c"]);
    let partial = || Answer::Intermediate(Outcome::of(slow::estimate(420)));
    {
        let (mut core, keeper) = toy::gated(builder(), &Watch::default());
        let snapshot = core.snapshot(model());
        let a = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
        core.turn();
        assert_eq!(told_at(&core.take_events(), a.id(), &c), vec![partial()]);

        core.replace_demand(&a, Demand::of([]));
        core.replace_demand(&a, Demand::of([c.clone()]));
        assert_eq!(
            told_at(&core.take_events(), a.id(), &c),
            vec![],
            "nothing kept of the dropped run"
        );
        assert_eq!(
            core.counters().body_runs(Slow::ID),
            1,
            "f's new run has not started"
        );
        drop(keeper);
        core.run();
        core.end(a);
    }

    let (mut core, keeper, faults) = toy::gated_with_faults(builder(), &Watch::default());
    let snapshot = core.snapshot(model());
    faults.arm(1);
    let a = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.turn();
    keeper.let_one_through();
    core.run();
    let pending = Answer::Pending {
        last: None,
        failure: SPENT,
    };
    assert_eq!(
        told_at(&core.take_events(), a.id(), &c),
        vec![partial(), pending]
    );
    core.end(a);
}
