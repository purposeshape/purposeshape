//! The two questions of freshness the text leaves to Leo (the task's
//! notes: "escalate it, do not choose"), each pinned as its smallest
//! model, asserting only what the crate does as built. Nothing in the gate
//! depends on either answer yet.

use reify_eval_core::{
    Answer, Budget, Builder, Demand, Event, Input, InputKey, Kind, Outcome, Path, RequestId,
};

use crate::slow::{self, SPENT, Slow};
use crate::toy::{self, Cell, Watch};

/// The toy kinds of root scopes and slow.
fn builder() -> Builder {
    slow::with_slow(toy::with_scope())
}

/// Root scope R: `f`, slow over the input "n" = 420, and `c`, a cell over
/// f.
fn model() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("n", 420_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("f", slow::slow(toy::input("n"))),
            ("c", toy::cell_over([toy::sibling(&["f"])])),
        ]),
    ));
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

/// Q-C10: does a request told "pending" for a path still want it? Smallest
/// model: f fails outside the inputs once; request A, demanding c, is told
/// pending; request B, on the same snapshot, demanding c, is told the
/// final answer, which the snapshot's index then holds. As built
/// (`finish::failed_outside` settles A), A is told nothing more at c: its
/// pending answer is its last word there, and a host wanting c opens a new
/// request. The other reading keeps A wanting c and tells it the final
/// answer once the snapshot has one; the gate's `Mismatch::Twice`
/// (sequences/session.rs) would then need an exception.
#[test]
fn q_c10_a_request_told_pending_for_a_path_is_not_told_its_final_when_another_request_computes_it()
{
    let (mut core, faults) = toy::ungated_with_faults(builder(), &Watch::default());
    let c = toy::below("R", &["c"]);
    let snapshot = core.snapshot(model());
    faults.arm(1);
    let a = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let pending = Answer::Pending {
        last: None,
        failure: SPENT,
    };
    let intermediate = Answer::Intermediate(Outcome::of(slow::estimate(420)));
    assert_eq!(told_at(&events, a.id(), &c), vec![intermediate, pending]);

    let b = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        told_at(&events, b.id(), &c).last(),
        Some(&Answer::Final(Outcome::of(420)))
    );
    assert_eq!(
        told_at(&events, a.id(), &c),
        vec![],
        "A is told nothing more at c"
    );

    let runs = core.counters().body_runs(Cell::ID);
    let third = core.evaluate(&snapshot, Demand::of([c.clone()]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        told_at(&events, third.id(), &c),
        vec![Answer::Final(Outcome::of(420))]
    );
    assert_eq!(
        core.counters().body_runs(Cell::ID),
        runs,
        "c is in the snapshot's index"
    );
    assert_eq!(told_at(&events, a.id(), &c), vec![]);
    for request in [a, b, third] {
        core.end(request);
    }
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
