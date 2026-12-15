//! What an answer read, and what read it (contract 2.4, 4.2, 6; PRD 5.2,
//! 12.2): `Core::reads` lists the places the answer at a path read, in the
//! order it read them.

use std::num::NonZeroU64;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Event, Input, InputKey, Kind, KindId,
    Limit, Outcome, Path, Produced, Read, Ref, Snapshot, Space, Step, StepKey, Turn, Wanted,
};

use crate::kernels::{Kernel, Made};
use crate::toy::{self, Calls, Cell};

fn value(value: i64) -> Answer<i64> {
    Answer::Final(Outcome::of(value))
}

/// The i64 answer at `at` to a fresh request for it alone on `snapshot`,
/// the request left live.
fn i64_alone(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<i64> {
    toy::answer_alone(core, snapshot, at).downcast()
}

/// Root scope R: the cell p1 over "nine", and the scope D, whose binding b
/// names R/p1 and whose members are "D.members": the cell sib over "five",
/// and the cell C, which reads, in its binding order, sib through its
/// declarer, the input "seven", what D's binding b names, passed along, and
/// a constant; it reads nothing at its unset bindings.
fn passed_along() -> Vec<(InputKey, Input)> {
    let c = toy::cell_over([
        toy::sibling(&["sib"]),
        toy::input("seven"),
        Binding::Passed(Ref::binding("b")),
        toy::constant(1),
    ]);
    let d = toy::scope("D.members").bind("b", toy::sibling(&["p1"]));
    let mut inputs = vec![
        toy::named("five", 5_i64),
        toy::named("seven", 7_i64),
        toy::named("nine", 9_i64),
        toy::named(
            "D.members",
            toy::members([("sib", toy::cell(&["five"])), ("C", c)]),
        ),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("p1", toy::cell(&["nine"])), ("D", d)]),
    ));
    inputs
}

/// Contract 2.1 and 4.4, PRD 13.2 point 30: the declaration of the
/// declarer a passed binding walked through comes before the place its ref
/// reached; a constant and an unset binding name no place.
#[test]
fn reads_lists_each_place_a_body_read_in_the_order_it_read_them() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(passed_along());
    let c = toy::below("R", &["D", "C"]);

    assert_eq!(i64_alone(&mut core, &snapshot, &c), value(22));
    assert_eq!(
        core.reads(&snapshot, &c),
        [
            Read::Answer(toy::below("R", &["D", "sib"])),
            Read::Input(InputKey::named("seven")),
            Read::Declaration(toy::below("R", &["D"])),
            Read::Answer(toy::below("R", &["p1"])),
        ]
    );
}

/// Root scope R declaring the cell c over "a".
fn one_cell() -> Vec<(InputKey, Input)> {
    one_cell_beside(0)
}

/// `one_cell`, beside the input "unread" of `unread`, which nothing reads:
/// a snapshot is named by its inputs, so another value makes another
/// snapshot.
fn one_cell_beside(unread: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("a", 2_i64), toy::named("unread", unread)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("c", toy::cell(&["a"]))]),
    ));
    inputs
}

/// A path's own declaration is read from its parent's answer, or from a
/// root's snapshot input, to work the path out; its body never asks for
/// it.
#[test]
fn reads_does_not_list_a_path_s_own_declaration() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(one_cell());
    let c = toy::below("R", &["c"]);

    assert_eq!(i64_alone(&mut core, &snapshot, &c), value(2));
    assert_eq!(
        core.reads(&snapshot, &c),
        [Read::Input(InputKey::named("a"))]
    );
    assert_eq!(
        core.reads(&snapshot, &toy::at("R")),
        [Read::Input(InputKey::named("R.members"))]
    );
}

/// An answer exists in a snapshot only once it is final there (contract
/// 4.4). A path never asked, a path answered on another snapshot only and
/// a snapshot never evaluated list nothing; nor do an absent path and a
/// path answered too deep, which no body produced and which read only
/// their own declarations.
#[test]
fn reads_of_a_path_with_no_answer_in_the_snapshot_is_empty() {
    let mut core = toy::with_scope().build();
    let asked = core.snapshot(one_cell_beside(0));
    let other = core.snapshot(one_cell_beside(1));
    let never = core.snapshot(one_cell_beside(2));
    let c = toy::below("R", &["c"]);
    let missing = toy::below("R", &["missing"]);

    assert_eq!(i64_alone(&mut core, &asked, &c), value(2));
    assert_eq!(
        i64_alone(&mut core, &asked, &missing),
        Answer::Final(Outcome::Absent)
    );
    toy::answer_alone(&mut core, &other, &toy::at("R"));

    assert_eq!(core.reads(&asked, &c), [Read::Input(InputKey::named("a"))]);
    assert_eq!(core.reads(&asked, &toy::below("R", &["never"])), []);
    assert_eq!(core.reads(&other, &c), []);
    assert_eq!(core.reads(&never, &c), []);
    assert_eq!(core.reads(&asked, &missing), []);

    let mut core = toy::with_scope().build();
    let mut inputs = one_cell();
    inputs.push(toy::limit(Limit::Depth, 0));
    let shallow = core.snapshot(inputs);
    toy::answer_alone(&mut core, &shallow, &c);
    assert_eq!(core.counters().body_runs(Cell::ID), 0, "c is too deep");
    assert_eq!(core.reads(&shallow, &c), []);
}

/// Contract 4.2: a result found in the store answers at its own place, so
/// the places its reads name are its own, not those of the run that filed
/// it.
#[test]
fn reads_of_a_result_found_in_the_store_names_its_own_places() {
    let mut core = toy::with_scope().build();
    let instance = toy::members([
        ("x", toy::cell(&["five"])),
        ("y", toy::cell_over([toy::sibling(&["x"])])),
    ]);
    let mut inputs = vec![toy::named("five", 5_i64), toy::named("instance", instance)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("A", toy::scope("instance")), ("B", toy::scope("instance"))]),
    ));
    let snapshot = core.snapshot(inputs);
    let (a, b) = (toy::below("R", &["A", "y"]), toy::below("R", &["B", "y"]));

    assert_eq!(i64_alone(&mut core, &snapshot, &a), value(5));
    assert_eq!(core.counters().body_runs(Cell::ID), 2);
    assert_eq!(i64_alone(&mut core, &snapshot, &b), value(5));
    assert_eq!(
        core.counters().body_runs(Cell::ID),
        2,
        "B/y and B/x are found in the store"
    );

    assert_eq!(
        core.reads(&snapshot, &a),
        [Read::Answer(toy::below("R", &["A", "x"]))]
    );
    assert_eq!(
        core.reads(&snapshot, &b),
        [Read::Answer(toy::below("R", &["B", "x"]))]
    );
}

/// The step of the `OutOfOrder` child made on kernel `index`.
fn made_step(index: u64) -> Step {
    Step::new(Space::Named("test.out_of_order"), StepKey::Index(index))
}

/// Declares one `Made` child on each of the three kernels in one
/// `read_all`, at the steps 2, 0 and 1 in that order, which is not the
/// order of steps, and answers the sum of what they make.
struct OutOfOrder;

impl Kind for OutOfOrder {
    type Out = i64;
    const ID: KindId = KindId("test.out_of_order");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let made = |kind: KindId| Declaration::new(kind).bind("side", toy::input("side"));
        let children = [
            Wanted::child(made_step(2), made(Made::<2>::ID)),
            Wanted::child(made_step(0), made(Made::<0>::ID)),
            Wanted::child(made_step(1), made(Made::<1>::ID)),
        ];
        let mut sum = 0;
        for read in cx.read_all::<i64>(&children).await {
            match read {
                Outcome::Value(value) => sum += *value,
                other => return Produced::Deterministic(other),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }
}

/// Contract 2.3: all three children start before the parent's one wait
/// completes, the parent's body waits once, and its reads record the
/// children in the order given, which is not the order of their steps. The
/// core re-runs the parent's body to check its claim, and that re-run asks
/// for what the first run asked.
#[test]
fn read_all_of_child_declarations_starts_every_child_before_waiting() {
    let builder = Builder::new()
        .kind::<OutOfOrder>()
        .and_then(|builder| builder.kind::<Made<0>>())
        .and_then(|builder| builder.kind::<Made<1>>())
        .and_then(|builder| builder.kind::<Made<2>>())
        .expect("distinct kinds");
    let mut core = builder.debug_mode().rerun_claims(NonZeroU64::MIN).build();
    core.add_resource(|| Kernel::<0>);
    core.add_resource(|| Kernel::<1>);
    core.add_resource(|| Kernel::<2>);
    let snapshot = core.snapshot([
        toy::named("side", 2_i64),
        toy::root("T", Declaration::new(OutOfOrder::ID)),
    ]);
    let at = toy::at("T");

    let request = core.evaluate(&snapshot, toy::demand([&at]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(3));
    assert_eq!(core.counters().sections(), 3);
    let told = toy::answers(&core.take_events(), request.id());
    assert!(told.is_empty(), "{told:?}");

    core.run();
    let events = core.take_events();
    let answer = toy::the_answer(&events, &request, &at);
    assert_eq!(answer.downcast::<i64>(), value(12));
    assert_eq!(core.counters().body_runs(OutOfOrder::ID), 1);
    let claims_failed = events
        .iter()
        .filter(|event| matches!(event, Event::ClaimFailed { .. }));
    assert_eq!(claims_failed.count(), 0, "{events:?}");
    assert_eq!(
        core.reads(&snapshot, &at),
        [
            Read::Child(made_step(2)),
            Read::Child(made_step(0)),
            Read::Child(made_step(1)),
        ]
    );
}

/// Contract 7.1: a call reads its terms and its sites, then each child it
/// declares with `cx.child`, at its step, in the order declared: the site
/// [2] before the site [1].
#[test]
fn reads_lists_a_child_a_body_declared_with_cx_child_at_its_step() {
    let mut core = toy::with_calls().build();
    let calls = Calls(vec![
        toy::site(&[2], false, 0, toy::cell(&[])),
        toy::site(&[1], false, 10, toy::cell(&[])),
    ]);
    let snapshot = core.snapshot([
        toy::named("a", 3_i64),
        toy::named("calls", calls),
        toy::root("call", toy::call([toy::input("a")], toy::input("calls"))),
    ]);
    let call = toy::at("call");

    assert_eq!(i64_alone(&mut core, &snapshot, &call), value(3 + 3 + 13));
    assert_eq!(
        core.reads(&snapshot, &call),
        [
            Read::Input(InputKey::named("a")),
            Read::Input(InputKey::named("calls")),
            Read::Child(toy::call_step(&[2], None)),
            Read::Child(toy::call_step(&[1], None)),
        ]
    );
    let child = call.child(toy::call_step(&[1], None));
    assert_eq!(core.reads(&snapshot, &child), []);
}
