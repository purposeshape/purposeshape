//! Trimming the store (contract 2.4, 5.5): `Core::trim` drops every
//! result nothing live holds, with what leads only to it, and a thing such
//! a result held goes back to its resource's thread; what a live
//! snapshot's index or a running body holds stays. Every count of live
//! boxes is read after a drain.

use std::ops::RangeInclusive;

use reify_eval_core::{
    Answer, Budget, Core, Cx, Declaration, Event, Failure, Hash128, Input, InputKey, Kind, KindId,
    Outcome, Path, Produced, Ref, Request, Snapshot, Turn,
};

use crate::toy::{
    self, BoxShape, Cell, Contented, Measure, NondetShape, Scope, Shape, Solve, ToyKernel, Watch,
    Work, World,
};
use crate::trim_kinds::{self, Referring, Refers, ShapeFrom, Weighed};

/// The kinds whose body runs the tests of a shape made from another count.
const MADE_FROM: [KindId; 3] = [NondetShape::ID, ShapeFrom::ID, Measure::ID];

/// The i64 a request for `at` alone on a new snapshot of `inputs` is told,
/// run until no section is; the request is then ended, and the snapshot
/// and what was told dropped, so that nothing the host holds keeps a
/// result.
fn told_and_let_go(core: &mut Core, inputs: Vec<(InputKey, Input)>, at: &Path) -> i64 {
    let snapshot = core.snapshot(inputs);
    let request = core.evaluate(&snapshot, toy::demand([at]), Budget::unlimited());
    core.run();
    let told = toy::told_i64(&core.take_events(), &request, std::slice::from_ref(at));
    core.end(request);
    told[0]
}

#[test]
fn trimming_a_nonce_result_leaves_its_dependents_reclaimable() {
    let watch = Watch::default();
    let mut core = toy::ungated(trim_kinds::with_shapes_from(), &watch);
    let g = toy::member("g");
    let inputs = trim_kinds::made_from(toy::nondet_shape("side"));
    assert_eq!(told_and_let_go(&mut core, inputs.clone(), &g), 512);
    core.drain();
    assert_eq!(
        watch.live_boxes(),
        2,
        "the store owns m's box and f's until they are trimmed"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();
    core.drain();

    assert_eq!(watch.live_boxes(), 0, "the kernel holds nothing");
    assert_eq!(trim_kinds::stored(&core, &MADE_FROM), 0);
    assert!(core.counters().results_trimmed() > trimmed);
    let before = Work::of(&core, &MADE_FROM);
    assert_eq!(told_and_let_go(&mut core, inputs, &g), 512);
    let runs = Work::of(&core, &MADE_FROM).since(&before);
    assert_eq!(
        MADE_FROM.map(|kind| runs.runs_of(kind)),
        [1, 1, 1],
        "m, f and g each run once more"
    );
}

#[test]
fn remade_nondeterministic_result_gets_new_content_and_downstream_reruns() {
    let (watch, world) = (Watch::default(), World::default());
    let mut core = toy::ungated_in(trim_kinds::with_shapes_from(), &watch, &world);
    let i = toy::member("g");
    let inputs = trim_kinds::made_from(toy::nondet_shape("side"));
    let first = told_and_let_go(&mut core, inputs.clone(), &i);
    let before = Work::of(&core, &MADE_FROM);
    assert_eq!(told_and_let_go(&mut core, inputs.clone(), &i), first);
    assert_eq!(
        Work::of(&core, &MADE_FROM).since(&before).runs(),
        0,
        "untrimmed, the store finds every result again"
    );

    core.trim();
    core.drain();
    assert_eq!(world.live_boxes(), 0, "F's box and D's are released");
    let before = Work::of(&core, &MADE_FROM);
    let again = told_and_let_go(&mut core, inputs.clone(), &i);
    let runs = Work::of(&core, &MADE_FROM).since(&before);
    assert_eq!(
        MADE_FROM.map(|kind| runs.runs_of(kind)),
        [1, 1, 1],
        "F is remade with a new nonce, so the keys of D and I that read it are new"
    );
    assert_eq!(again, first);

    let store = core.selected_store(|result| !result.deterministic());
    let fresh_watch = Watch::default();
    let builder = trim_kinds::with_shapes_from().on_store(store);
    let mut fresh = toy::ungated_in(builder, &fresh_watch, &world);
    assert_eq!(told_and_let_go(&mut fresh, inputs, &i), again);
    assert_eq!(
        fresh.counters().body_runs(NondetShape::ID),
        0,
        "the fresh core finds F as it was remade"
    );
}

/// How many ticks the shape whose body is dropped is started for.
const TICKS: i64 = 6;

#[test]
fn every_shape_produced_for_a_dropped_body_is_released() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_toys(), &watch);
    let mut running: Option<Request> = None;
    for side in 1..=TICKS {
        let snapshot = core.snapshot([
            toy::named("side", side),
            toy::root("box", toy::shape("side")),
        ]);
        let request = core.evaluate(&snapshot, toy::roots(&["box"]), Budget::unlimited());
        core.turn();
        if let Some(previous) = running.replace(request) {
            core.end(previous);
            keeper.open();
        }
        keeper.entered();
    }
    keeper.open();
    core.drain();
    drop(core.take_events());

    assert_eq!(watch.sides_in_order(), Vec::from_iter(1..=TICKS));
    trim_kinds::assert_kernel_holds_what_is_stored(&core, &watch, &[Shape::ID]);
    assert_eq!(
        watch.live_boxes(),
        1,
        "only the box of the request still live, which the store holds"
    );
}

/// Makes a box of the side it reads at "side" in a section, then, holding
/// it, reads the box at "then", and answers 1.
struct MakeThenWait;

impl Kind for MakeThenWait {
    type Out = i64;
    const ID: KindId = KindId("trim.make_then_wait");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let Outcome::Value(side) = cx.read::<i64>(&Ref::binding("side")).await else {
            return Produced::Deterministic(Outcome::Absent);
        };
        let side = *side;
        let _made = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        let _then = cx.read::<BoxShape>(&Ref::binding("then")).await;
        Produced::Deterministic(Outcome::of(1_i64))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_shape_a_body_made_and_held_while_it_waited_is_released_when_the_body_is_dropped() {
    let watch = Watch::default();
    let builder = toy::with_every_kind()
        .kind::<MakeThenWait>()
        .expect("distinct kinds");
    let (mut core, keeper) = toy::gated(builder, &watch);
    let made = Declaration::new(MakeThenWait::ID)
        .bind("side", toy::input("side"))
        .bind("then", toy::sibling(&["other"]));
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("other", 3_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([("made", made), ("other", toy::shape("other"))]),
    ));
    let snapshot = core.snapshot(inputs);
    let request = core.evaluate(
        &snapshot,
        toy::demand([&toy::member("made")]),
        Budget::unlimited(),
    );
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    assert_eq!(
        core.wait(),
        Turn::SectionsRunning(1),
        "the body holds its box and waits on the other shape's"
    );
    keeper.entered();

    core.end(request);
    keeper.open();
    core.drain();

    assert_eq!(watch.sides_in_order(), [2, 3]);
    trim_kinds::assert_kernel_holds_what_is_stored(&core, &watch, &[Shape::ID]);
    assert_eq!(watch.live_boxes(), 0);
}

/// Every kind the guards of what keeps a result count the runs of.
const TOY_RUNS: [KindId; 4] = [Cell::ID, Scope::ID, Shape::ID, Measure::ID];

/// The i64s a request for `paths` on `snapshot` is told, run until no
/// section is and then ended, with whether the debug mode disagreed with
/// any answer told, and the body runs of `TOY_RUNS` it took.
fn told_again(core: &mut Core, snapshot: &Snapshot, paths: &[Path]) -> (Vec<i64>, bool, u64) {
    let before = Work::of(core, &TOY_RUNS);
    let request = core.evaluate(snapshot, toy::demand(paths), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let told = toy::told_i64(&events, &request, paths);
    let disagreed = !toy::disagreements(&events).is_empty();
    core.end(request);
    (
        told,
        disagreed,
        Work::of(core, &TOY_RUNS).since(&before).runs(),
    )
}

#[test]
fn a_trim_removes_nothing_a_held_snapshot_answered() {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind().debug_mode(), &watch);
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("x", 3_i64),
        toy::named("y", 4_i64),
        toy::root("c", toy::cell(&["x", "y"])),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("s", toy::shape("side")),
            ("m", toy::measure(toy::sibling(&["s"]))),
        ]),
    ));
    let paths = [toy::member("m"), toy::at("c")];
    let held = core.snapshot(inputs.clone());
    let (told, disagreed, _) = told_again(&mut core, &held, &paths);
    assert_eq!((told, disagreed), (vec![8, 7], false));
    let trimmed = core.counters().results_trimmed();

    core.trim();
    core.drain();

    assert_eq!(core.counters().results_trimmed(), trimmed);
    assert_eq!(watch.live_boxes(), 1, "the held snapshot's box");
    let made_again = core.snapshot(inputs);
    for snapshot in [&held, &made_again] {
        assert_eq!(
            told_again(&mut core, snapshot, &paths),
            (vec![8, 7], false, 0),
            "answered with no body run, and re-derived from the store in agreement"
        );
    }
}

/// A root "q" that is a cell of the input x, set to `x`, divided by the
/// input zero, set to 0: the cell's own failure, `DIVISION_BY_ZERO`, at a
/// key that holds x's content.
fn divided_by_zero(x: i64) -> Vec<(InputKey, Input)> {
    vec![
        toy::named("x", x),
        toy::named("zero", 0_i64),
        toy::root("q", toy::divided(toy::cell(&["x"]), toy::input("zero"))),
    ]
}

/// The failure a request for `at` alone on `snapshot` is told, run until
/// no section is and then ended, with the body runs of `kind` it took;
/// the debug mode must agree with what was told.
fn failed_again(core: &mut Core, snapshot: &Snapshot, at: &Path, kind: KindId) -> (Failure, u64) {
    let runs = core.counters().body_runs(kind);
    let (request, events) = toy::evaluate_to_idle(core, snapshot, &[at]);
    let failure = toy::failed(toy::the_answer(&events, &request, at));
    assert!(
        toy::disagreements(&events).is_empty(),
        "{at:?} re-derived in agreement"
    );
    core.end(request);
    (failure, core.counters().body_runs(kind) - runs)
}

#[test]
fn a_failure_a_held_snapshot_answered_survives_a_trim() {
    let mut core = toy::with_cell().debug_mode().build();
    let q = toy::at("q");
    let held = core.snapshot(divided_by_zero(6));
    let failure = toy::failed(toy::answer_alone_and_end(&mut core, &held, &q));
    assert_eq!(
        failure,
        Failure::OfKind {
            kind: Cell::ID,
            code: toy::DIVISION_BY_ZERO
        }
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    assert_eq!(core.counters().results_trimmed(), trimmed);
    let made_again = core.snapshot(divided_by_zero(6));
    for snapshot in [&held, &made_again] {
        assert_eq!(
            failed_again(&mut core, snapshot, &q, Cell::ID),
            (failure.clone(), 0),
            "found, not run"
        );
    }
}

/// Contract 5.5, as ruled (Leo, 2026-12-14, esc-10573-3, R4: "#11996
/// keeps such results by place instead of by content"): a failure is kept
/// from a trim by the entries that were answered from it, not by another
/// that answers with an equal failure. The model: a held snapshot of q
/// over x = 6 and a let-go one over x = 7 each answer q with the cell's
/// division by zero, at keys that differ by x. One trim removes the let-go
/// snapshot's failure alone. The held snapshot asked again finds its own
/// with no body run; a snapshot over x = 7 made again runs the cell once
/// more.
#[test]
fn equal_failures_at_unrelated_keys_do_not_keep_one_another() {
    let mut core = toy::with_cell().debug_mode().build();
    let q = toy::at("q");
    let division_by_zero = Failure::OfKind {
        kind: Cell::ID,
        code: toy::DIVISION_BY_ZERO,
    };
    let held = core.snapshot(divided_by_zero(6));
    let answered = toy::answer_alone_and_end(&mut core, &held, &q);
    assert_eq!(toy::failed(answered), division_by_zero);
    let let_go = core.snapshot(divided_by_zero(7));
    let answered = toy::answer_alone_and_end(&mut core, &let_go, &q);
    assert_eq!(toy::failed(answered), division_by_zero);
    drop(let_go);
    assert_eq!(
        trim_kinds::stored(&core, &[Cell::ID]),
        2,
        "one failure at each key"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        1,
        "the let-go snapshot's failure, which no live entry was answered from"
    );
    assert_eq!(trim_kinds::stored(&core, &[Cell::ID]), 1);
    let made_again = core.snapshot(divided_by_zero(7));
    for (snapshot, ran) in [(&held, 0), (&made_again, 1)] {
        assert_eq!(
            failed_again(&mut core, snapshot, &q, Cell::ID),
            (division_by_zero.clone(), ran),
            "the held snapshot's failure is found; the let-go one's was trimmed, so the cell runs again"
        );
    }
}

/// Root scope "root" with a toy solve over t whose one constraint is c, a
/// cell over t; t is the solution's first part. The problem at the input
/// "problem" offers `candidates`, each an int; where none is zero or more,
/// no candidate holds. The solve reads the problem, then reads c through
/// each trial's view, so it is filed after the record of what its trials
/// rested on, at a key that holds the problem's content.
fn solved_among(candidates: RangeInclusive<i64>) -> Vec<(InputKey, Input)> {
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", toy::solve_over(&["t"], &[&["c"]])),
            ("t", toy::solved_int(toy::sibling(&["solve"]), 0)),
            ("c", toy::cell_over([toy::sibling(&["t"])])),
        ]),
    ));
    inputs.push(toy::named("problem", toy::ints(candidates, 1)));
    inputs
}

/// Contract 5.5, as ruled (Leo, 2026-12-14, esc-10573-3, R4: "#11996
/// keeps such results by place instead of by content"), for a
/// view-opener's failure, which is filed after the record of what its
/// trials rested on: the entry its filing run made keeps it, and so does
/// the entry of a lookup whose check of that record held; an equal failure
/// another solve filed after a record of its own keeps nothing. The model:
/// a solve among -3..=-1 on a held snapshot, and one among -5..=-4 on a
/// let-go one, each told that no candidate holds. One trim keeps the held
/// snapshot's failure, by its filing run's entry alone. A second snapshot
/// among -3..=-1, held, with an input nothing reads beside, so that it has
/// an index of its own (a snapshot is its inputs' content), finds that
/// failure through the record; the first is let go, and the solve among
/// -5..=-4 runs and is let go again. A second trim keeps the failure by
/// the second snapshot's entry alone.
#[test]
fn a_solve_s_failure_is_kept_by_the_entries_answered_from_it_after_its_record() {
    let mut core = toy::with_solve().debug_mode().build();
    let solve = toy::member("solve");
    let no_candidate_holds = Failure::OfKind {
        kind: Solve::ID,
        code: toy::NO_CANDIDATE_HOLDS,
    };
    let held_by_its_run = core.snapshot(solved_among(-3..=-1));
    assert_eq!(
        failed_again(&mut core, &held_by_its_run, &solve, Solve::ID),
        (no_candidate_holds.clone(), 1)
    );
    let let_go = core.snapshot(solved_among(-5..=-4));
    assert_eq!(
        failed_again(&mut core, &let_go, &solve, Solve::ID),
        (no_candidate_holds.clone(), 1)
    );
    drop(let_go);
    assert_eq!(
        trim_kinds::stored(&core, &[Solve::ID]),
        2,
        "one failure after each record"
    );

    core.trim();

    assert_eq!(
        trim_kinds::stored(&core, &[Solve::ID]),
        1,
        "the failure the held snapshot's run filed stays, kept by that run's entry"
    );
    let mut beside_an_unread_input = solved_among(-3..=-1);
    beside_an_unread_input.push(toy::named("unread", 1_i64));
    let held_by_its_check = core.snapshot(beside_an_unread_input);
    assert_eq!(
        failed_again(&mut core, &held_by_its_check, &solve, Solve::ID),
        (no_candidate_holds.clone(), 0),
        "found after the record its check held"
    );
    drop(held_by_its_run);
    let let_go = core.snapshot(solved_among(-5..=-4));
    assert_eq!(
        failed_again(&mut core, &let_go, &solve, Solve::ID),
        (no_candidate_holds.clone(), 1),
        "the let-go snapshot's failure was trimmed, so the solve runs again"
    );
    drop(let_go);
    assert_eq!(trim_kinds::stored(&core, &[Solve::ID]), 2);

    core.trim();

    assert_eq!(
        trim_kinds::stored(&core, &[Solve::ID]),
        1,
        "the failure stays, kept by the entry of the lookup whose check held"
    );
    let made_again = core.snapshot(solved_among(-3..=-1));
    assert_eq!(
        failed_again(&mut core, &made_again, &solve, Solve::ID),
        (no_candidate_holds, 0),
        "the failure kept is the one among -3..=-1"
    );
}

/// Reads the i64 at "side", makes a box of that side in a section on the
/// toy kernel, keeps the box beside its result, and answers absent: an
/// absent result whose trim releases a box. Reading no i64, it answers
/// absent with no box.
struct AbsentBesideABox;

impl Kind for AbsentBesideABox {
    type Out = i64;
    const ID: KindId = KindId("trim.absent_beside_a_box");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let Outcome::Value(side) = cx.read::<i64>(&Ref::binding("side")).await else {
            return Produced::Deterministic(Outcome::Absent);
        };
        let side = *side;
        let (handle, built_on) = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        let made = BoxShape {
            handle,
            volume: side * side * side,
            built_on,
        };
        cx.keep(made, 1);
        Produced::Deterministic(Outcome::Absent)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core with the toy kinds and `AbsentBesideABox`, in the debug mode,
/// whose toy kernel `watch` sees and makes boxes without waiting.
fn with_absent_beside_a_box(watch: &Watch) -> Core {
    let builder = toy::with_toys()
        .kind::<AbsentBesideABox>()
        .expect("distinct kinds")
        .debug_mode();
    toy::ungated(builder, watch)
}

/// A root "a" that is an `AbsentBesideABox` of the input side, set to
/// `side`: its key holds side's content.
fn absent_beside_a_box(side: i64) -> Vec<(InputKey, Input)> {
    let made = Declaration::new(AbsentBesideABox::ID).bind("side", toy::input("side"));
    vec![toy::named("side", side), toy::root("a", made)]
}

/// Asks for `at` alone on `snapshot`, runs until no section is, checks
/// that it was told absent with no disagreement, and ends the request,
/// dropping what was told; returns the body runs of `AbsentBesideABox` it
/// took.
fn told_absent_and_ended(core: &mut Core, snapshot: &Snapshot, at: &Path) -> u64 {
    let runs = core.counters().body_runs(AbsentBesideABox::ID);
    let (request, events) = toy::evaluate_to_rest(core, snapshot, &[at]);
    assert!(
        matches!(
            toy::the_answer(&events, &request, at),
            Answer::Final(Outcome::Absent)
        ),
        "{at:?} is told absent"
    );
    assert!(toy::disagreements(&events).is_empty());
    drop(events);
    core.end(request);
    core.counters().body_runs(AbsentBesideABox::ID) - runs
}

/// Contract 5.5, as ruled (Leo, 2026-12-14, esc-10573-3, R4: "#11996
/// keeps such results by place instead of by content"): an absent result
/// is kept from a trim by the entries that were answered from it, not by
/// another that answers absent too. The model: a held snapshot over
/// side = 2 and a let-go one over side = 3 each answer a absent, each
/// result keeping its own box beside it, at keys that differ by side. One
/// trim removes the let-go snapshot's result and releases its box alone;
/// the held snapshot asked again is answered with no body run.
#[test]
fn an_absent_answer_a_held_snapshot_shows_keeps_only_the_result_it_was_answered_from() {
    let watch = Watch::default();
    let mut core = with_absent_beside_a_box(&watch);
    let a = toy::at("a");
    let held = core.snapshot(absent_beside_a_box(2));
    assert_eq!(told_absent_and_ended(&mut core, &held, &a), 1);
    let let_go = core.snapshot(absent_beside_a_box(3));
    assert_eq!(told_absent_and_ended(&mut core, &let_go, &a), 1);
    drop(let_go);
    core.drain();
    assert_eq!(trim_kinds::stored(&core, &[AbsentBesideABox::ID]), 2);
    assert_eq!(watch.live_boxes(), 2, "one box beside each absent result");
    let trimmed = core.counters().results_trimmed();

    core.trim();
    core.drain();

    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        1,
        "the let-go snapshot's absent result, which no live entry was answered from"
    );
    assert_eq!(trim_kinds::stored(&core, &[AbsentBesideABox::ID]), 1);
    assert_eq!(watch.live_boxes(), 1, "the held snapshot's box");
    assert_eq!(
        told_absent_and_ended(&mut core, &held, &a),
        0,
        "the result the held snapshot was answered from stayed"
    );
}

/// Contract 5.5, as ruled (Leo, 2026-12-14, esc-10573-3, R4: "#11996
/// keeps such results by place instead of by content"): an absent answer
/// no body produced keeps no stored result. The model: a held snapshot
/// with no input "nothing" answers it absent, settled with no run; a
/// let-go snapshot over side = 3 leaves a's absent result with its box in
/// the store. One trim removes that result, and once drained the kernel
/// holds no box.
#[test]
fn an_absent_answer_no_body_produced_keeps_no_stored_absent_result() {
    let watch = Watch::default();
    let mut core = with_absent_beside_a_box(&watch);
    let nothing = toy::at("nothing");
    let held = core.snapshot(Vec::<(InputKey, Input)>::new());
    assert_eq!(told_absent_and_ended(&mut core, &held, &nothing), 0);
    let let_go = core.snapshot(absent_beside_a_box(3));
    assert_eq!(told_absent_and_ended(&mut core, &let_go, &toy::at("a")), 1);
    drop(let_go);
    core.drain();
    assert_eq!(trim_kinds::stored(&core, &[AbsentBesideABox::ID]), 1);
    assert_eq!(watch.live_boxes(), 1, "the box beside a's absent result");
    let trimmed = core.counters().results_trimmed();

    core.trim();
    core.drain();

    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        1,
        "a's absent result, which no live entry was answered from"
    );
    assert_eq!(trim_kinds::stored(&core, &[AbsentBesideABox::ID]), 0);
    assert_eq!(watch.live_boxes(), 0);
}

/// Reads the box at "shape", then, holding it, the box at "then", and
/// answers the first box's volume as the kernel measures it then.
struct HoldsAcross;

impl Kind for HoldsAcross {
    type Out = i64;
    const ID: KindId = KindId("trim.holds_across");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let Outcome::Value(shape) = cx.read::<BoxShape>(&Ref::binding("shape")).await else {
            return Produced::Deterministic(Outcome::Absent);
        };
        let _then = cx.read::<BoxShape>(&Ref::binding("then")).await;
        let volume = cx
            .exclusive(move |kernel: &mut ToyKernel, _| kernel.measure(shape.handle.0))
            .await;
        Produced::Deterministic(Outcome::of(volume))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_shape_a_running_body_holds_across_a_wait_survives_a_trim() {
    let watch = Watch::default();
    let builder = toy::with_every_kind()
        .kind::<HoldsAcross>()
        .expect("distinct kinds")
        .debug_mode();
    let (mut core, keeper) = toy::gated(builder, &watch);
    let holds = Declaration::new(HoldsAcross::ID)
        .bind("shape", toy::sibling(&["a"]))
        .bind("then", toy::sibling(&["b"]));
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("other", 3_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("a", toy::shape("side")),
            ("b", toy::shape("other")),
            ("h", holds),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let h = toy::member("h");
    let request = core.evaluate(&snapshot, toy::demand([&h]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    assert_eq!(
        core.wait(),
        Turn::SectionsRunning(1),
        "h holds a's box and waits on b's"
    );
    keeper.entered();

    core.trim();

    assert_eq!(
        trim_kinds::stored(&core, &[Shape::ID]),
        1,
        "a's result stays while h holds it"
    );
    keeper.open();
    core.run();
    let events = core.take_events();
    assert_eq!(toy::told_i64(&events, &request, &[h]), [8]);
    assert!(toy::disagreements(&events).is_empty());
}

#[test]
fn a_result_only_a_dropped_snapshot_reached_is_trimmed_and_its_box_released() {
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_toys().debug_mode(), &watch);
    let snapshot = core.snapshot([
        toy::named("side", 2_i64),
        toy::root("box", toy::shape("side")),
    ]);
    let request = core.evaluate(&snapshot, toy::roots(&["box"]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        toy::the_value::<BoxShape>(&events, &request, &toy::at("box")).volume,
        8
    );
    assert!(toy::disagreements(&events).is_empty());
    drop(events);
    core.end(request);
    drop(snapshot);
    core.drain();
    assert_eq!(
        watch.live_boxes(),
        1,
        "the store owns its results until they are trimmed"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();
    core.drain();

    assert_eq!(core.counters().results_trimmed() - trimmed, 1);
    assert_eq!(trim_kinds::stored(&core, &[Shape::ID]), 0);
    assert_eq!(watch.live_boxes(), 0);
    assert!(toy::disagreements(&core.take_events()).is_empty());
}

/// Root scope "root" with m, a shape of side 2, and r, a `Refers` of m,
/// whose value holds m's box; r alone is asked for, on a core whose toy
/// kernel `watch` sees. The request is then ended and the snapshot and
/// what was told dropped, so that nothing live holds r, and only r holds
/// m.
fn referred_and_let_go(watch: &Watch) -> Core {
    let mut core = toy::ungated(trim_kinds::with_shapes_from(), watch);
    let mut inputs = vec![toy::named("side", 2_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("m", toy::shape("side")),
            ("r", trim_kinds::refers(toy::sibling(&["m"]))),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let r = toy::member("r");
    let request = core.evaluate(&snapshot, toy::demand([&r]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        toy::the_value::<Referring>(&events, &request, &r).0.volume,
        8,
        "r holds m's box"
    );
    drop(events);
    core.end(request);
    core.drain();
    assert_eq!(trim_kinds::stored(&core, &[Shape::ID, Refers::ID]), 2);
    assert_eq!(watch.live_boxes(), 1);
    core
}

/// Contract 5.5, sentence 1, as ruled (Leo, 2026-12-14, esc-10573-3, R4):
/// `core.trim()` trims every result that nothing holds, among them one
/// that only another stored result refers to, which the same trim removes
/// (note N1 of that ruling). r's value holds m's box: one trim leaves
/// neither result in the store, and once drained the kernel holds no box.
/// Under a store budget: a request for a cell, whose budget of 1 byte fits
/// only once both are gone, is not ended, and both are trimmed: r when it
/// opens, and m, which only r held, when the cell is filed.
#[test]
fn a_trim_removes_a_result_held_only_by_another_result_it_removes() {
    let watch = Watch::default();
    let mut core = referred_and_let_go(&watch);

    core.trim();
    core.drain();

    assert_eq!(
        trim_kinds::stored(&core, &[Shape::ID, Refers::ID]),
        0,
        "r is trimmed, and then m, which only r held"
    );
    assert_eq!(watch.live_boxes(), 0);

    let watch = Watch::default();
    let mut core = referred_and_let_go(&watch);
    let snapshot = core.snapshot([toy::named("x", 7_i64), toy::root("c", toy::cell(&["x"]))]);
    let c = toy::at("c");
    let budget = Budget::unlimited().with_store_memory(1);
    let request = core.evaluate(&snapshot, toy::demand([&c]), budget);
    core.run();
    let events = core.take_events();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::Ended { .. })),
        "the request is not ended"
    );
    assert_eq!(
        toy::told_i64(&events, &request, std::slice::from_ref(&c)),
        [7]
    );
    core.drain();
    assert_eq!(trim_kinds::stored(&core, &[Shape::ID, Refers::ID]), 0);
    assert_eq!(watch.live_boxes(), 0);
    assert_eq!(core.store_size(), 1, "the cell alone");
}

/// A root `at` that is a `Weighed` of the input `n`, set to `value`: its
/// result costs the store |value| bytes.
fn weighed_root(at: &str, n: &str, value: i64) -> Vec<(InputKey, Input)> {
    vec![
        toy::named(n, value),
        toy::root(at, trim_kinds::weighed(toy::input(n))),
    ]
}

/// Contract 5.5, sentence 1, as ruled (Leo, 2026-12-14, esc-10573-3, R4):
/// `core.trim()` trims every result that nothing holds, whatever it costs.
/// The model: a `Weighed` root w over n = 0 is told 0 and let go, so its
/// result is stored, costs the store 0 bytes, and nothing holds it. One
/// trim removes it, and the same inputs asked for again run w's body
/// again. Reproduces review finding review:10573:3642e1c0e43b (a trim
/// driven by the store's size runs no pass while the store costs 0 bytes,
/// so a 0-byte result nothing holds stays).
#[test]
fn a_trim_removes_a_zero_byte_result_nothing_holds() {
    let mut core = trim_kinds::with_weighed().build();
    let w = toy::at("w");
    assert_eq!(told_and_let_go(&mut core, weighed_root("w", "n", 0), &w), 0);
    assert_eq!(trim_kinds::stored(&core, &[Weighed::ID]), 1);
    assert_eq!(core.store_size(), 0, "w's result costs the store 0 bytes");
    let trimmed = core.counters().results_trimmed();

    core.trim();

    assert_eq!(
        trim_kinds::stored(&core, &[Weighed::ID]),
        0,
        "nothing holds w's result, so the trim removes it"
    );
    assert_eq!(core.counters().results_trimmed() - trimmed, 1);
    let runs = core.counters().body_runs(Weighed::ID);
    assert_eq!(told_and_let_go(&mut core, weighed_root("w", "n", 0), &w), 0);
    assert_eq!(
        core.counters().body_runs(Weighed::ID) - runs,
        1,
        "the store finds nothing, so w's body runs again"
    );
}

/// As `a_trim_removes_a_zero_byte_result_nothing_holds`, where a result
/// that costs bytes comes before the 0-byte one in the trim order. The
/// model: a `Weighed` root b over nb = 5 is told and let go, then a
/// `Weighed` root a over na = 0, so a is reached later than b, and both
/// only outside views (least recently reached first). The store holds both
/// at 5 bytes. One trim removes both, so the store costs 0 bytes, and a
/// asked for again runs its body again. Reproduces review finding
/// review:10573:3642e1c0e43b (a trim driven by the store's size stops once
/// b's 5 bytes are gone, leaving a).
#[test]
fn a_trim_removes_a_zero_byte_result_after_a_costly_one_in_trim_order() {
    let mut core = trim_kinds::with_weighed().build();
    let (a, b) = (toy::at("a"), toy::at("b"));
    assert_eq!(
        told_and_let_go(&mut core, weighed_root("b", "nb", 5), &b),
        5
    );
    assert_eq!(
        told_and_let_go(&mut core, weighed_root("a", "na", 0), &a),
        0
    );
    assert_eq!(trim_kinds::stored(&core, &[Weighed::ID]), 2);
    assert_eq!(core.store_size(), 5, "b's 5 bytes and a's 0");
    let trimmed = core.counters().results_trimmed();

    core.trim();

    assert_eq!(
        trim_kinds::stored(&core, &[Weighed::ID]),
        0,
        "nothing holds a or b, so the trim removes both"
    );
    assert_eq!(core.store_size(), 0);
    assert_eq!(core.counters().results_trimmed() - trimmed, 2);
    let runs = core.counters().body_runs(Weighed::ID);
    assert_eq!(
        told_and_let_go(&mut core, weighed_root("a", "na", 0), &a),
        0
    );
    assert_eq!(
        core.counters().body_runs(Weighed::ID) - runs,
        1,
        "the store finds nothing for a, so its body runs again"
    );
}

thread_local! {
    /// How many times a `Serial` body has run on this thread.
    static SERIALS: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// Reads the i64 at "x" and answers the number of its run on this thread,
/// 1 for the first: a value no run gives again, so it says honestly that
/// it is not deterministic.
struct Serial;

impl Kind for Serial {
    type Out = i64;
    const ID: KindId = KindId("trim.serial");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _ = cx.read::<i64>(&Ref::binding("x")).await;
        let serial = SERIALS.with(|runs| {
            runs.set(runs.get() + 1);
            runs.get()
        });
        Produced::NotDeterministic(Outcome::of(serial))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Q-C8 (catalogue section 6), put to Leo by leaf ρ: is a final answer its
/// snapshot's for good across a snapshot made again with the same inputs?
/// Ruled (Leo, 2026-12-14, esc-10573-3, R3, "Only while held"): an answer
/// is its snapshot's for good only while the snapshot is live, and a
/// snapshot made again after it was let go is a new evaluation of the same
/// inputs (contract 3.1, 3.2, 4.4). This pins it. A `Serial` node n over x = 1:
/// a snapshot answers 1, and the host lets it go. A snapshot made again
/// with the same inputs answers 1 too, since the store finds the first
/// result. Let go again and trimmed, nothing holds that result, so a
/// snapshot made again after the trim runs n's body again and answers 2.
#[test]
fn q_c8_a_snapshot_made_again_after_a_trim_answers_a_remade_nondeterministic_result() {
    let mut core = toy::with_cell()
        .kind::<Serial>()
        .expect("trim.serial is not a toy kind id")
        .build();
    let n = toy::at("n");
    let inputs = || {
        vec![
            toy::root("n", Declaration::new(Serial::ID).bind("x", toy::input("x"))),
            toy::named("x", 1_i64),
        ]
    };
    let first = told_and_let_go(&mut core, inputs(), &n);
    let again = told_and_let_go(&mut core, inputs(), &n);
    assert_eq!(
        [first, again],
        [1, 1],
        "without a trim, a snapshot made again finds the first result"
    );
    let trimmed = core.counters().results_trimmed();

    core.trim();

    assert!(core.counters().results_trimmed() > trimmed);
    assert_eq!(
        told_and_let_go(&mut core, inputs(), &n),
        2,
        "after the trim, the same inputs answer a remade result"
    );
    assert_eq!(core.counters().body_runs(Serial::ID), 2);
}

/// Root scope R with the members c_0 … c_{n-1}, each a cell over an input
/// of its own a_k = k, and the paths of those members.
fn n_cells(n: u64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let names: Vec<String> = (0..n).map(|k| format!("c{k}")).collect();
    let cells: Vec<(String, Declaration)> = names
        .iter()
        .enumerate()
        .map(|(k, name)| (name.clone(), toy::cell(&[&format!("a{k}")])))
        .collect();
    let members = toy::members(
        cells
            .iter()
            .map(|(name, cell)| (name.as_str(), cell.clone())),
    );
    let mut inputs: Vec<(InputKey, Input)> = (0..n)
        .map(|k| toy::named(&format!("a{k}"), i64::try_from(k).expect("small")))
        .collect();
    inputs.extend(toy::root_scope("R", members));
    let paths = names.iter().map(|name| toy::below("R", &[name])).collect();
    (inputs, paths)
}

/// n cells in root scope R (`n_cells`), each demanded by one live request
/// run to rest, whose answers are a fresh core's. A trim then removes
/// nothing: the open index holds every result. To decide so it looks at
/// each of the n + 1 entries of that index, R's and each cell's, for the
/// failures and absent outcomes they keep (`Indexes::failure_and_absent_keys`),
/// and, in its one pass, at each of the n + 1 stored results twice, once
/// for what holds its value and once to decide whether it is kept
/// (`trim::unkept`). Leo's ruling of 2026-12-23 (esc-11515-13, item 53)
/// makes this task count the entries and stored results a trim reads,
/// each look a bookkeeping step: 3n + 3 for the trim, where it took none.
#[test]
fn a_trim_counts_a_bookkeeping_step_for_each_entry_and_stored_result_it_looks_at() {
    let sizes = [10_u64, 100, 1000];
    for n in sizes {
        let (inputs, paths) = n_cells(n);
        let demanded: Vec<&Path> = paths.iter().collect();
        let mut core = toy::with_scope().build();
        let snapshot = core.snapshot(inputs.clone());
        let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &demanded);
        let told = toy::told_i64(&events, &request, &paths);
        let mut fresh = toy::with_scope().build();
        let fresh_snapshot = fresh.snapshot(inputs);
        let (fresh_request, fresh_events) =
            toy::evaluate_to_rest(&mut fresh, &fresh_snapshot, &demanded);
        let expected = toy::told_i64(&fresh_events, &fresh_request, &paths);
        assert_eq!(told, expected, "every answer is a fresh core's, at n = {n}");
        let trimmed = core.counters().results_trimmed();
        let before = core.counters().bookkeeping_steps();
        core.trim();
        assert_eq!(
            core.counters().results_trimmed(),
            trimmed,
            "the trim removes nothing a live request's index holds, at n = {n}"
        );
        let entries = n + 1;
        let results = n + 1;
        assert_eq!(
            core.counters().bookkeeping_steps() - before,
            entries + 2 * results,
            "the trim's bookkeeping steps at n = {n}: the {entries} entries of the index, and \
             the {results} stored results looked at twice"
        );
        core.end(request);
        fresh.end(fresh_request);
    }
}
