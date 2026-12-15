//! What an answer read, and what read it (contract 2.4, 4.2, 6; PRD 5.2,
//! 12.2): `Core::reads` lists the places the answer at a path read, in the
//! order it read them.

use reify_eval_core::{
    Answer, Binding, Core, Input, InputKey, Kind, Limit, Outcome, Path, Read, Ref, Snapshot,
};

use crate::toy::{self, Cell};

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
