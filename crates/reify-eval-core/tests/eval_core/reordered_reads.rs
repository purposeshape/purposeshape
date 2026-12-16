//! O2's "in the same order" (contract 2.2; record row R03b of
//! docs/evaluation-core-contract.requirements.md): a body that asks for the
//! same things in another order on another run costs reuse, never an
//! answer. Each test runs one scenario twice, once with a kind that starts
//! each run at another of its requests and once with its steady twin, and
//! compares every answer told with a fresh evaluation: a new core on an
//! empty store asked for that one path alone on a snapshot of the same
//! inputs. The twin's counts show that the scenario reached the path of
//! the core it is named for. Where the other order costs reuse (a lookup
//! that misses, a joined run in flight), the rotating mode's own counts
//! show that the core saw that order.

use std::cell::Cell as Counted;

use reify_eval_core::{
    Binding, Budget, Builder, Core, Cx, Declaration, Failure, Hash128, Input, InputKey, Kind,
    KindId, Outcome, Path, Produced, Request, Snapshot, Step, Turn,
};

use crate::toy::{self, Contented, Got, Watch};

thread_local! {
    /// How many runs of the rotating kind have started on this thread.
    static ROTATING_RUNS: Counted<u64> = const { Counted::new(0) };
}

/// The number of the rotating kind's run starting now, counted from 1.
fn next_run() -> u64 {
    ROTATING_RUNS.with(|runs| {
        runs.set(runs.get() + 1);
        runs.get()
    })
}

/// Starts the rotating kind's count of runs again, as each test does first.
fn reset_runs() {
    ROTATING_RUNS.with(|runs| runs.set(0));
}

/// The code of the kind's failure when its child failed.
const CHILD_FAILED: &str = "blocked by its child k";

/// Asks three things, one request at a time: the i64 at binding "0", the
/// i64 at binding "1", and its child at step "k", a toy cell over the
/// input k divided by the input ten. It answers their sum: absent adds
/// nothing, a failed read makes it blocked by the ref it read, and a
/// failed child is its own failure `CHILD_FAILED`. Its steady mode always
/// asks in that order. Its rotating mode starts its N-th run on this
/// thread at request N mod 3 and goes round, so two runs in a row ask the
/// same three things in different orders: it stands for the record's
/// example, a body that collects what it reads in a map and reads it in
/// the map's order. Its answer does not depend on the order, so its claim
/// of determinism is true. Each mode is a kind of its own.
struct Reads<const ROTATES: bool>;

/// The kind that asks in another order on each run.
type Rotating = Reads<true>;
/// Its steady twin, which always asks in one order.
type Steady = Reads<false>;

/// The declaration of the kind's child at step "k".
fn child_k() -> Declaration {
    toy::divided(toy::cell(&["k"]), toy::input("ten"))
}

/// What the kind's request number `request` gives it: the value, or none
/// where it is absent; a failure is the kind's answer.
async fn ask(cx: &Cx, request: u64, kind: KindId) -> Result<Option<i64>, Failure> {
    match request {
        0 => toy::read_int(cx, "0").await,
        1 => toy::read_int(cx, "1").await,
        _ => match cx.child::<i64>(Step::named("k"), child_k()).await {
            Outcome::Value(value) => Ok(Some(*value)),
            Outcome::Absent => Ok(None),
            Outcome::Failure(_) => Err(Failure::OfKind {
                kind,
                code: CHILD_FAILED,
            }),
        },
    }
}

impl<const ROTATES: bool> Kind for Reads<ROTATES> {
    type Out = i64;
    const ID: KindId = if ROTATES {
        KindId("reordered_reads.rotating")
    } else {
        KindId("reordered_reads.steady")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let start = if ROTATES { next_run() % 3 } else { 0 };
        let mut sum = 0;
        for at in 0..3 {
            match ask(cx, (start + at) % 3, Self::ID).await {
                Ok(Some(value)) => sum += value,
                Ok(None) => {}
                Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy cells and scopes, and both modes of the kind.
fn with_scope_and_reads() -> Builder {
    toy::with_scope()
        .kind::<Rotating>()
        .and_then(|builder| builder.kind::<Steady>())
        .expect("the test's kind ids are distinct")
}

/// The kind in mode `ROTATES`, its "0" bound to `zero` and its "1" to
/// `one`.
fn reads<const ROTATES: bool>(zero: Binding, one: Binding) -> Declaration {
    Declaration::new(Reads::<ROTATES>::ID)
        .bind("0", zero)
        .bind("1", one)
}

/// One answer told: the inputs of its snapshot, its path and what it was
/// told there.
type Told = (Vec<(InputKey, Input)>, Path, Got);

/// What one scenario was told, and what it cost.
#[derive(Debug, Default)]
struct Session {
    /// Each answer told, in order.
    told: Vec<Told>,
    /// The body runs of the kind in each step of the scenario, in order.
    runs: Vec<u64>,
    /// The body runs of the toy cell in each step, in order.
    cells: Vec<u64>,
}

impl Session {
    /// Records that `at` was told `answer` on a snapshot of `inputs`.
    fn told(&mut self, inputs: &[(InputKey, Input)], at: &Path, answer: Got) {
        self.told.push((inputs.to_vec(), at.clone(), answer));
    }

    /// Records the body runs of `kind` and of the toy cell on `core` since
    /// `before`, as one step, and gives the counts to measure the next step
    /// from.
    fn step(&mut self, core: &Core, kind: KindId, before: (u64, u64)) -> (u64, u64) {
        let now = (
            core.counters().body_runs(kind),
            core.counters().body_runs(toy::Cell::ID),
        );
        self.runs.push(now.0 - before.0);
        self.cells.push(now.1 - before.1);
        now
    }

    /// The body runs of the kind over the whole scenario.
    fn all_runs(&self) -> u64 {
        self.runs.iter().sum()
    }
}

/// The answer at `at` of a new core built by `builder` on an empty store,
/// asked for that one path alone on a snapshot of `inputs`.
fn fresh(builder: fn() -> Builder, inputs: &[(InputKey, Input)], at: &Path) -> Got {
    let mut core = builder().build();
    let snapshot = core.snapshot(inputs.iter().cloned());
    toy::got(toy::answer_alone_and_end(&mut core, &snapshot, at))
}

/// Every answer `session` was told equals the fresh answer there, and the
/// kind's rotating mode cost at least the body runs of its steady twin.
fn assert_as_fresh_in_both_modes(
    steady: &Session,
    rotating: &Session,
    fresh: impl Fn(&[(InputKey, Input)], &Path) -> Got,
) {
    for (mode, session) in [("steady", steady), ("rotating", rotating)] {
        assert!(
            !session.told.is_empty(),
            "{mode}: the scenario told answers"
        );
        for (inputs, at, told) in &session.told {
            assert_eq!(
                *told,
                fresh(inputs, at),
                "{mode}: {at:?} is told what a fresh evaluation answers"
            );
        }
    }
    assert!(
        rotating.all_runs() >= steady.all_runs(),
        "asking in another order costs body runs, never saves them: rotating {:?}, steady {:?}",
        rotating.runs,
        steady.runs
    );
}

/// The inputs every design shares beside its own: a = 1, k = 30 and
/// ten = 10, so the child k answers 3.
fn shared_inputs() -> Vec<(InputKey, Input)> {
    vec![
        toy::named("a", 1_i64),
        toy::named("k", 30_i64),
        toy::named("ten", 10_i64),
    ]
}

/// Root scope R whose member w is the kind over input a (term "0") and
/// input b (term "1"), with b set to `b`.
fn w_over_a_and_b<const ROTATES: bool>(b: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = shared_inputs();
    inputs.push(toy::named("b", b));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("w", reads::<ROTATES>(toy::input("a"), toy::input("b")))]),
    ));
    inputs
}

/// The values b takes in turn in `lookups_that_miss`.
const B_IN_TURN: [i64; 4] = [10, 20, 10, 20];

/// R/w asked on four snapshots, each made by the host (nothing inherited)
/// and each in a request of its own ended at rest, with b set to 10, 20,
/// 10 and 20 in turn: each lookup follows the chains filed by runs that
/// may have asked in another order.
fn lookups_that_miss<const ROTATES: bool>() -> Session {
    let mut core = with_scope_and_reads().build();
    let w = toy::below("R", &["w"]);
    let mut session = Session::default();
    let mut runs = (0, 0);
    for b in B_IN_TURN {
        let inputs = w_over_a_and_b::<ROTATES>(b);
        let snapshot = core.snapshot(inputs.iter().cloned());
        let answer = toy::got(toy::answer_alone_and_end(&mut core, &snapshot, &w));
        assert_eq!(answer, Got::Int(1 + b + 3), "w = a + b + k/ten at b = {b}");
        session.told(&inputs, &w, answer);
        runs = session.step(&core, Reads::<ROTATES>::ID, runs);
    }
    session
}

/// Two identical instance scopes R/i0 and R/i1 over the input "instance",
/// each holding x = cell[a] and w, the kind over sibling x (term "0") and
/// input b (term "1"), with b set to `b`.
fn identical_instances<const ROTATES: bool>(b: i64) -> Vec<(InputKey, Input)> {
    let instance = toy::members([
        ("x", toy::cell(&["a"])),
        ("w", reads::<ROTATES>(toy::sibling(&["x"]), toy::input("b"))),
    ]);
    let mut inputs = shared_inputs();
    inputs.push(toy::named("b", b));
    inputs.push(toy::named("instance", instance));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("i0", toy::scope("instance")),
            ("i1", toy::scope("instance")),
        ]),
    ));
    inputs
}

/// i0/w and i1/w demanded together in one request on a snapshot of
/// `inputs`, on `core`: the second one's lookup joins the first one's run
/// in flight. Each answer is recorded in `session`.
fn demanded_together(core: &mut Core, inputs: &[(InputKey, Input)], session: &mut Session) {
    let (w0, w1) = (toy::below("R", &["i0", "w"]), toy::below("R", &["i1", "w"]));
    let snapshot = core.snapshot(inputs.iter().cloned());
    let answers = toy::answers_to(core, &snapshot, &[&w0, &w1]);
    for (at, answer) in [&w0, &w1].into_iter().zip(answers) {
        session.told(inputs, at, toy::got(answer));
    }
}

/// Joins of a run in flight (src/in_progress.rs). First, on a fresh core,
/// i0/w and i1/w are demanded together on a snapshot with b = 10. Then, on
/// another core, a session files i0/w's chain on a snapshot with b = 20,
/// and i0/w and i1/w are demanded together on one with b = 10: the run
/// that i0/w's missed lookup starts may ask in another order than the
/// chain filed, which i1/w's lookup follows to it. Four steps: the first
/// core's request, then the second core's filing and its joint request.
fn joins<const ROTATES: bool>() -> Session {
    let kind = Reads::<ROTATES>::ID;
    let mut session = Session::default();

    let mut core = with_scope_and_reads().build();
    demanded_together(&mut core, &identical_instances::<ROTATES>(10), &mut session);
    session.step(&core, kind, (0, 0));

    let mut core = with_scope_and_reads().build();
    let filed = identical_instances::<ROTATES>(20);
    let snapshot = core.snapshot(filed.iter().cloned());
    let w0 = toy::below("R", &["i0", "w"]);
    let answer = toy::got(toy::answer_alone_and_end(&mut core, &snapshot, &w0));
    session.told(&filed, &w0, answer);
    let runs = session.step(&core, kind, (0, 0));
    demanded_together(&mut core, &identical_instances::<ROTATES>(10), &mut session);
    session.step(&core, kind, runs);
    session
}

#[test]
fn a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_lookups_that_miss() {
    reset_runs();
    let steady = lookups_that_miss::<false>();
    let rotating = lookups_that_miss::<true>();
    assert_as_fresh_in_both_modes(&steady, &rotating, |inputs, at| {
        fresh(with_scope_and_reads, inputs, at)
    });
    assert_eq!(
        steady.runs,
        [1, 1, 0, 0],
        "the steady twin answers the third and fourth snapshots from the store"
    );
    assert_eq!(
        rotating.runs,
        [1, 1, 0, 1],
        "the core saw the other order: the rotating mode misses the fourth snapshot and runs \
         again, its result at b = 20 not found again where its twin's was"
    );
}

#[test]
fn a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_a_joined_run_in_flight()
{
    reset_runs();
    let steady = joins::<false>();
    let rotating = joins::<true>();
    assert_as_fresh_in_both_modes(&steady, &rotating, |inputs, at| {
        fresh(with_scope_and_reads, inputs, at)
    });
    for (mode, session) in [("steady", &steady), ("rotating", &rotating)] {
        let told: Vec<&Got> = session.told.iter().map(|(_, _, got)| got).collect();
        assert_eq!(
            told,
            [
                &Got::Int(14),
                &Got::Int(14),
                &Got::Int(24),
                &Got::Int(14),
                &Got::Int(14)
            ],
            "{mode}: w = x + b + k/ten, x = a"
        );
    }
    assert_eq!(
        steady.runs,
        [1, 1, 1],
        "the steady twin runs once for two instances demanded together, on a fresh core and after \
         a chain filed with another b"
    );
    assert_eq!(
        rotating.runs,
        [1, 1, 2],
        "the core saw the other order: after the chain filed in another order the rotating mode \
         runs for both instances demanded together, where its twin runs once"
    );
}

/// A request for `paths` on `snapshot`, run to idle and left live for the
/// caller to end, with what it was told at each path, in order.
fn asked_live(core: &mut Core, snapshot: &Snapshot, paths: &[Path]) -> (Request, Vec<Got>) {
    let demanded: Vec<&Path> = paths.iter().collect();
    let (request, events) = toy::evaluate_to_idle(core, snapshot, &demanded);
    let told = paths
        .iter()
        .map(|at| toy::got(toy::answer_at(&events, &request, at)))
        .collect();
    (request, told)
}

/// A chain of snapshots on one core built with the toy cells and scopes and
/// both modes of the kind: the first made by the host from `inputs`, each
/// later one edited from the one before by the next of `edits`. On each,
/// `paths` are asked in one request, and the request on the snapshot before
/// stays live until the new one's is at rest, so each new snapshot inherits
/// what was kept (contract 4.4). One step per snapshot.
fn edit_chain(
    kind: KindId,
    inputs: Vec<(InputKey, Input)>,
    edits: &[Vec<(InputKey, Input)>],
    paths: &[Path],
) -> Session {
    let mut core = with_scope_and_reads().build();
    let mut session = Session::default();
    let mut snapshot = core.snapshot(inputs.iter().cloned());
    let (mut live, told) = asked_live(&mut core, &snapshot, paths);
    for (at, answer) in paths.iter().zip(told) {
        session.told(&inputs, at, answer);
    }
    let mut runs = session.step(&core, kind, (0, 0));
    let mut inputs = inputs;
    for edit in edits {
        inputs = toy::with_changed(&inputs, edit);
        snapshot = toy::edited(&snapshot, edit.iter().cloned());
        let (request, told) = asked_live(&mut core, &snapshot, paths);
        for (at, answer) in paths.iter().zip(told) {
            session.told(&inputs, at, answer);
        }
        runs = session.step(&core, kind, runs);
        core.end(std::mem::replace(&mut live, request));
    }
    core.end(live);
    session
}

/// Root scope R with x = cell[a] / ten, w the kind over sibling x (term
/// "0") and input b (term "1"), and y = cell[w], a reader the request
/// keeps: a = 10, b = 5, k = 30, ten = 10 and an input "unread" nothing
/// reads, so x = 1, w = 1 + 5 + 3 = 9 and y = 9.
fn kept_reader<const ROTATES: bool>() -> Vec<(InputKey, Input)> {
    let mut inputs = toy::with_changed(&shared_inputs(), &[toy::named("a", 10_i64)]);
    inputs.push(toy::named("b", 5_i64));
    inputs.push(toy::named("unread", 1_i64));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::divided(toy::cell(&["a"]), toy::input("ten"))),
            ("w", reads::<ROTATES>(toy::sibling(&["x"]), toy::input("b"))),
            ("y", toy::cell_over([toy::sibling(&["w"])])),
        ]),
    ));
    inputs
}

/// The edits of `confirmations`, in turn: a 10 → 11 (x stays 1: a cutoff),
/// b 5 → 6, k 30 → 40 (the child k becomes 4), the input nothing reads,
/// and a 11 → 20 (x becomes 2).
fn confirming_edits() -> Vec<Vec<(InputKey, Input)>> {
    vec![
        vec![toy::named("a", 11_i64)],
        vec![toy::named("b", 6_i64)],
        vec![toy::named("k", 40_i64)],
        vec![toy::named("unread", 2_i64)],
        vec![toy::named("a", 20_i64)],
    ]
}

/// y and w asked on each snapshot of an edit chain over `kept_reader`
/// (src/confirm.rs, confirming.rs; contract 4.4): what each new snapshot
/// inherits is confirmed outward from what its edit changed.
fn confirmations<const ROTATES: bool>() -> Session {
    let paths = [toy::below("R", &["y"]), toy::below("R", &["w"])];
    edit_chain(
        Reads::<ROTATES>::ID,
        kept_reader::<ROTATES>(),
        &confirming_edits(),
        &paths,
    )
}

#[test]
fn a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_confirmation_after_edits()
 {
    reset_runs();
    let steady = confirmations::<false>();
    let rotating = confirmations::<true>();
    assert_as_fresh_in_both_modes(&steady, &rotating, |inputs, at| {
        fresh(with_scope_and_reads, inputs, at)
    });
    for (mode, session) in [("steady", &steady), ("rotating", &rotating)] {
        let told: Vec<&Got> = session.told.iter().map(|(_, _, got)| got).collect();
        let expected = [9, 9, 9, 9, 10, 10, 11, 11, 11, 11, 12, 12].map(Got::Int);
        assert_eq!(
            told,
            expected.iter().collect::<Vec<_>>(),
            "{mode}: y and w on each snapshot"
        );
    }
    assert_eq!(
        (steady.runs[1], steady.runs[4]),
        (0, 0),
        "the steady twin is confirmed without running after the cutoff edit and after the edit of \
         an input nothing reads: {:?}",
        steady.runs
    );
}

/// Root scope R whose member w is the kind over input a (term "0") and
/// input b (term "1"): a = 1, b = 5, k = 100 and ten = 10, so the child k
/// answers 10 and w = 16.
fn declaring<const ROTATES: bool>() -> Vec<(InputKey, Input)> {
    let mut inputs = toy::with_changed(&shared_inputs(), &[toy::named("k", 100_i64)]);
    inputs.push(toy::named("b", 5_i64));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("w", reads::<ROTATES>(toy::input("a"), toy::input("b")))]),
    ));
    inputs
}

/// w and its child R/w/k asked on each snapshot of an edit chain over
/// `declaring` (contract 7.1: an inherited child is declared again 'as the
/// run would declare it (O2)'). The edits: k 100 → 101 (the child stays
/// 10, so w is confirmed without running while its child is worked out
/// again at its path), b 5 → 6, and k 101 → 120 (the child becomes 12).
/// Across the rotating mode's runs the recorded order puts the child before
/// or after the read the edit changed.
fn redeclared<const ROTATES: bool>() -> Session {
    let edits = [
        vec![toy::named("k", 101_i64)],
        vec![toy::named("b", 6_i64)],
        vec![toy::named("k", 120_i64)],
    ];
    let paths = [toy::below("R", &["w"]), toy::below("R", &["w", "k"])];
    edit_chain(Reads::<ROTATES>::ID, declaring::<ROTATES>(), &edits, &paths)
}

#[test]
fn a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_where_its_child_is_declared_again()
 {
    reset_runs();
    let steady = redeclared::<false>();
    let rotating = redeclared::<true>();
    assert_as_fresh_in_both_modes(&steady, &rotating, |inputs, at| {
        fresh(with_scope_and_reads, inputs, at)
    });
    for (mode, session) in [("steady", &steady), ("rotating", &rotating)] {
        let told: Vec<&Got> = session.told.iter().map(|(_, _, got)| got).collect();
        let expected = [16, 10, 16, 10, 17, 10, 19, 12].map(Got::Int);
        assert_eq!(
            told,
            expected.iter().collect::<Vec<_>>(),
            "{mode}: w and w/k on each snapshot"
        );
    }
    assert_eq!(
        steady.runs[1], 0,
        "after k 100 -> 101 the steady twin is confirmed without running: {:?}",
        steady.runs
    );
    assert!(
        steady.cells[1] > 0,
        "while its child's cell runs again at its path: {:?}",
        steady.cells
    );
}

/// The toy kinds with the toy kernel's shape and measure, and both modes of
/// the kind.
fn with_every_kind_and_reads() -> Builder {
    toy::with_every_kind()
        .kind::<Rotating>()
        .and_then(|builder| builder.kind::<Steady>())
        .expect("the test's kind ids are distinct")
}

/// Root scope R whose member w is the kind over input a (term "0") and m
/// (term "1"), m measuring the box s, a toy shape of side `side`: w = a +
/// side³ + k/ten.
fn over_a_box<const ROTATES: bool>(a: i64, side: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = toy::with_changed(&shared_inputs(), &[toy::named("a", a)]);
    inputs.push(toy::named("side", side));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("w", reads::<ROTATES>(toy::input("a"), toy::sibling(&["m"]))),
            ("m", toy::measure(toy::sibling(&["s"]))),
            ("s", toy::shape("side")),
        ]),
    ));
    inputs
}

/// Two cycles on one core whose toy kernel holds each section on entry:
/// in each, a request for R/w is opened and turned until the shape's
/// section is held, the request is ended, which drops w's body with the
/// shape's, the section is let through, and a new request for R/w is run
/// to rest, the shape's section run again let through too. The second
/// cycle's snapshot changes a and the side, so w's lookup misses at a and
/// its body runs again before it reaches the box. One step per cycle.
fn dropped_and_run_again<const ROTATES: bool>() -> Session {
    let kind = Reads::<ROTATES>::ID;
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(with_every_kind_and_reads(), &watch);
    let w = toy::below("R", &["w"]);
    let mut session = Session::default();
    let mut runs = (0, 0);
    for (a, side) in [(1, 2), (2, 3)] {
        let inputs = over_a_box::<ROTATES>(a, side);
        let snapshot = core.snapshot(inputs.iter().cloned());
        let dropped = core.evaluate(&snapshot, toy::demand([&w]), Budget::unlimited());
        assert_eq!(
            core.turn(),
            Turn::SectionsRunning(1),
            "the shape's section is held"
        );
        keeper.entered();
        core.end(dropped);
        keeper.open();
        core.drain();
        core.take_events();
        let request = core.evaluate(&snapshot, toy::demand([&w]), Budget::unlimited());
        assert_eq!(
            core.turn(),
            Turn::SectionsRunning(1),
            "the shape dropped with w runs again, and its section is held"
        );
        keeper.let_one_through();
        core.run();
        let answer = toy::got(toy::answer_at(&core.take_events(), &request, &w));
        assert_eq!(
            answer,
            Got::Int(a + side * side * side + 3),
            "w at side {side}"
        );
        session.told(&inputs, &w, answer);
        runs = session.step(&core, kind, runs);
        core.end(request);
    }
    core.drain();
    assert_eq!(
        watch.sides_in_order(),
        [2, 2, 3, 3],
        "each box was made by the dropped run and again by the new request"
    );
    session
}

#[test]
fn a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_when_its_body_is_dropped_and_run_again()
 {
    reset_runs();
    let steady = dropped_and_run_again::<false>();
    let rotating = dropped_and_run_again::<true>();
    assert_as_fresh_in_both_modes(&steady, &rotating, |inputs, at| {
        let (told, _) = toy::fresh_on_kernel(
            with_every_kind_and_reads(),
            inputs.to_vec(),
            std::slice::from_ref(at),
        );
        Got::Int(told[0])
    });
    assert_eq!(
        steady.runs,
        [2, 2],
        "in each cycle the steady twin's body runs once, is dropped, and runs again"
    );
}
