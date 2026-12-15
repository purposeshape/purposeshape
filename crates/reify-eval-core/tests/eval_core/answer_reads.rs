//! What an answer read, and what read it (contract 2.4, 4.2, 6; PRD 5.2,
//! 12.2): `Core::reads` lists the places the answer at a path read, in the
//! order it read them.

use std::num::NonZeroU64;
use std::slice;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Event, Input, InputKey, Kind, KindId,
    Limit, Outcome, Path, Produced, Read, Ref, Snapshot, Space, Step, StepKey, Substitution, Turn,
    Wanted,
};

use crate::kernels::{Kernel, Made};
use crate::toy::{self, Calls, Cell, Got, Part};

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

/// The inputs of the root call "call" over "a", whose site [2] declares
/// a cell given its sum, then its site [1] a cell given its sum plus 10.
fn two_sited_call_inputs() -> Vec<(InputKey, Input)> {
    let calls = Calls(vec![
        toy::site(&[2], false, 0, toy::cell(&[])),
        toy::site(&[1], false, 10, toy::cell(&[])),
    ]);
    vec![
        toy::named("a", 3_i64),
        toy::named("calls", calls),
        toy::root("call", toy::call([toy::input("a")], toy::input("calls"))),
    ]
}

/// A core with calls, a snapshot of `two_sited_call_inputs` and the call's
/// path.
fn two_sited_call() -> (Core, Snapshot, Path) {
    let mut core = toy::with_calls().build();
    let snapshot = core.snapshot(two_sited_call_inputs());
    (core, snapshot, toy::at("call"))
}

/// Contract 7.1: a call reads its terms and its sites, then each child it
/// declares with `cx.child`, at its step, in the order declared: the site
/// [2] before the site [1].
#[test]
fn reads_lists_a_child_a_body_declared_with_cx_child_at_its_step() {
    let (mut core, snapshot, call) = two_sited_call();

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

/// Root scope R: the cell a over "one", the cell b over a, and the cell c
/// over a and b.
fn a_b_c(one: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("one", one)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("a", toy::cell(&["one"])),
            ("b", toy::cell_over([toy::sibling(&["a"])])),
            (
                "c",
                toy::cell_over([toy::sibling(&["a"]), toy::sibling(&["b"])]),
            ),
        ]),
    ));
    inputs
}

/// The path of R's member `name`.
fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// Contract 4.4: the readers of a path are the answers of the snapshot
/// whose reads name it, sorted by path.
#[test]
fn readers_is_every_answer_in_the_snapshot_that_read_the_path() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(a_b_c(1));

    assert_eq!(i64_alone(&mut core, &snapshot, &r("c")), value(2));
    assert_eq!(core.readers(&snapshot, &r("a")), [r("b"), r("c")]);
    assert_eq!(core.readers(&snapshot, &r("b")), [r("c")]);
    assert_eq!(core.readers(&snapshot, &r("c")), []);
}

/// PRD 13.2 point 30: turning a passed binding into a path reads the
/// declaration of each declarer it walks through, so the node that read
/// through a declarer is among its readers, as well as among the readers
/// of the place the binding reached.
#[test]
fn readers_of_a_declarer_includes_each_node_that_walked_through_its_declaration() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(passed_along());
    let c = toy::below("R", &["D", "C"]);

    assert_eq!(i64_alone(&mut core, &snapshot, &c), value(22));
    assert_eq!(
        core.readers(&snapshot, &toy::below("R", &["D"])),
        slice::from_ref(&c)
    );
    assert_eq!(core.readers(&snapshot, &r("p1")), [c]);
}

/// Contract 7.1: a run reads each child it declares, so the child's
/// reader is its declarer.
#[test]
fn readers_of_a_body_declared_child_is_its_declarer() {
    let (mut core, snapshot, call) = two_sited_call();

    assert_eq!(i64_alone(&mut core, &snapshot, &call), value(3 + 3 + 13));
    for site in [2, 1] {
        let child = call.child(toy::call_step(&[site], None));
        assert_eq!(core.readers(&snapshot, &child), slice::from_ref(&call));
    }
}

/// A reader is listed once, however many of its reads name the path.
#[test]
fn readers_lists_a_reader_once_however_often_it_read() {
    let mut core = toy::with_scope().build();
    let mut inputs = vec![toy::named("one", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("a", toy::cell(&["one"])),
            (
                "x",
                toy::cell_over([toy::sibling(&["a"]), toy::sibling(&["a"])]),
            ),
        ]),
    ));
    let snapshot = core.snapshot(inputs);

    assert_eq!(i64_alone(&mut core, &snapshot, &r("x")), value(2));
    assert_eq!(
        core.reads(&snapshot, &r("x")),
        [Read::Answer(r("a")), Read::Answer(r("a"))]
    );
    assert_eq!(core.readers(&snapshot, &r("a")), [r("x")]);
}

/// An answer of another snapshot is no reader in this one, even where the
/// two read the same place.
#[test]
fn readers_counts_only_answers_of_the_snapshot_asked() {
    let mut core = toy::with_scope().build();
    let with_reader = core.snapshot(a_b_c(1));
    let without = core.snapshot(a_b_c(2));

    assert_eq!(i64_alone(&mut core, &with_reader, &r("b")), value(1));
    assert_eq!(i64_alone(&mut core, &without, &r("a")), value(2));
    assert_eq!(core.readers(&with_reader, &r("a")), [r("b")]);
    assert_eq!(core.readers(&without, &r("a")), []);
}

/// The path `read`, made by the answer at `reader`, is at: the path an
/// answer or a declaration names, or the child's below the reader; none
/// for an input.
fn read_at(reader: &Path, read: &Read) -> Option<Path> {
    match read {
        Read::Answer(path) | Read::Declaration(path) => Some(path.clone()),
        Read::Child(step) => Some(reader.child(step.clone())),
        Read::Input(_) => None,
    }
}

/// Asserts that, in `snapshot`, `readers` is the inverse of `reads` over
/// `answered` and every path their reads are at: each answer is a reader
/// of each path a read of it is at, and each reader of such a path has a
/// read at it.
fn assert_readers_invert_reads(core: &Core, snapshot: &Snapshot, answered: &[Path]) {
    let mut places = Vec::new();
    for reader in answered {
        for read in core.reads(snapshot, reader) {
            let Some(at) = read_at(reader, &read) else {
                continue;
            };
            let readers = core.readers(snapshot, &at);
            assert!(
                readers.contains(reader),
                "{reader:?} read {at:?}: {readers:?}"
            );
            places.push(at);
        }
    }
    places.extend(answered.iter().cloned());
    for at in &places {
        for reader in core.readers(snapshot, at) {
            let reads = core.reads(snapshot, &reader);
            let at_it = reads
                .iter()
                .any(|read| read_at(&reader, read).as_ref() == Some(at));
            assert!(at_it, "{reader:?} is a reader of {at:?} but read {reads:?}");
        }
    }
}

#[test]
fn readers_is_the_inverse_of_reads_on_a_small_design() {
    let mut core = toy::with_calls().build();
    let mut inputs = passed_along();
    inputs.extend(two_sited_call_inputs());
    let snapshot = core.snapshot(inputs);
    let call = toy::at("call");
    let answered = [
        toy::at("R"),
        r("p1"),
        r("D"),
        toy::below("R", &["D", "sib"]),
        toy::below("R", &["D", "C"]),
        call.clone(),
        call.child(toy::call_step(&[2], None)),
        call.child(toy::call_step(&[1], None)),
    ];

    let demanded: Vec<&Path> = answered.iter().collect();
    toy::answers_to(&mut core, &snapshot, &demanded);
    assert_readers_invert_reads(&core, &snapshot, &answered);
}

/// An instance of a solve: the cell u over "u" (the unknown), the cell k
/// over "k", which does not depend on the candidate, the constraint c over
/// u and k, and the solve s over u under c. Of the candidates -5 and 1, only
/// 1 makes c, which is u + k, no less than zero.
fn solve_instance() -> toy::Members {
    toy::members([
        ("u", toy::cell(&["u"])),
        ("k", toy::cell(&["k"])),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), toy::sibling(&["k"])]),
        ),
        ("s", toy::solve_over(&["u"], &[&["c"]])),
    ])
}

/// Root scope R: the instances A and B of `solve_instance`, beside the
/// input "unread" of `unread`, which nothing reads.
fn two_solves(unread: i64) -> Vec<(InputKey, Input)> {
    let problem = toy::problem([vec![Part::Int(-5)], vec![Part::Int(1)]], 1);
    let mut inputs = vec![
        toy::named("u", 0_i64),
        toy::named("k", 1_i64),
        toy::named("problem", problem),
        toy::named("instance", solve_instance()),
        toy::named("unread", unread),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("A", toy::scope("instance")), ("B", toy::scope("instance"))]),
    ));
    inputs
}

/// What the solve of instance `at` reads: before its first view, the
/// problem; then the members of what its trials rested on, in the order
/// first read (contract 6, sixth to eighth bullets). The instance's answer
/// is one: c, which depended on the candidate, read its own declaration
/// from it, and it did not depend. k is one: c read it, and it did not
/// depend. u is none, being supposed, and c none, having depended; nor is
/// "k", which k read, since k did not depend.
fn solve_reads(at: &str) -> Vec<Read> {
    vec![
        Read::Input(InputKey::named("problem")),
        Read::Answer(r(at)),
        Read::Answer(toy::below("R", &[at, "k"])),
    ]
}

fn solved(value: i64) -> Got {
    Got::Solved(vec![Part::Int(value)])
}

/// PRD 12.2: a view-opener's reads are its reads before its first view,
/// then the members of what its trials rested on.
#[test]
fn reads_of_a_view_opener_lists_its_reads_before_the_view_then_the_members_its_trials_rested_on() {
    let mut core = toy::with_solve().build();
    let snapshot = core.snapshot(two_solves(0));
    let s = toy::below("R", &["A", "s"]);

    assert_eq!(
        toy::got(toy::answer_alone(&mut core, &snapshot, &s)),
        solved(1)
    );
    assert_eq!(core.reads(&snapshot, &s), solve_reads("A"));
    assert_eq!(
        core.readers(&snapshot, &toy::below("R", &["A", "k"])),
        slice::from_ref(&s)
    );
}

/// Contract 6: a solve found in the store by the record of what its trials
/// rested on lists that record's members, named at its own place.
#[test]
fn reads_of_a_view_opener_found_in_the_store_by_its_record_names_the_members_at_its_own_place() {
    let mut core = toy::with_solve().build();
    let first = core.snapshot(two_solves(0));
    let (a, b) = (toy::below("R", &["A", "s"]), toy::below("R", &["B", "s"]));
    let a_alone = |core: &mut Core, snapshot: &Snapshot| {
        toy::got(toy::answer_alone_and_end(core, snapshot, &a))
    };
    assert_eq!(a_alone(&mut core, &first), solved(1));
    let runs = core.counters().body_runs(toy::Solve::ID);

    let unrelated = toy::edited(&first, [toy::named("unread", 1_i64)]);
    assert_eq!(a_alone(&mut core, &unrelated), solved(1));
    assert_eq!(
        core.counters().body_runs(toy::Solve::ID),
        runs,
        "found by its record"
    );
    assert_eq!(core.reads(&unrelated, &a), solve_reads("A"));

    assert_eq!(
        toy::got(toy::answer_alone(&mut core, &unrelated, &b)),
        solved(1)
    );
    assert_eq!(
        core.counters().body_runs(toy::Solve::ID),
        runs,
        "B/s is found too"
    );
    assert_eq!(core.reads(&unrelated, &b), solve_reads("B"));
}

/// Reads the i64 at "x", then opens a view supposing "u" to be 1 and never
/// reads through it, and answers what it read: what it rested on is
/// recorded nowhere (contract 6, "When nothing is filed").
struct Unread;

impl Kind for Unread {
    type Out = i64;
    const ID: KindId = KindId("test.unread_view");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let x = toy::read_int(cx, "x").await;
        let _view = cx.suppose(Substitution::of([(Ref::binding("u"), toy::supposed(1))]));
        toy::produced_int(x)
    }
}

#[test]
fn reads_of_a_view_opener_with_no_record_lists_only_its_reads_before_the_view() {
    let builder = toy::with_scope().kind::<Unread>().expect("its own kind id");
    let mut core = builder.build();
    let mut inputs = vec![toy::named("x", 4_i64)];
    let unread = Declaration::new(Unread::ID)
        .bind("u", toy::sibling(&["w"]))
        .bind("x", toy::input("x"));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("v", unread), ("w", toy::cell(&["x"]))]),
    ));
    let snapshot = core.snapshot(inputs);

    assert_eq!(i64_alone(&mut core, &snapshot, &r("v")), value(4));
    assert_eq!(
        core.reads(&snapshot, &r("v")),
        [Read::Input(InputKey::named("x"))]
    );
}
