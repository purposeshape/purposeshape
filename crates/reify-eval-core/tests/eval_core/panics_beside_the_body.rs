//! A panic in a function a kind supplies beside its body (`content`,
//! `declares`, `steps`, `size`) never leaves the core through a host call:
//! the core contains it as it contains a body's, and reports it naming the
//! function and carrying the panic's message (contract 9, O17; Leo's
//! ruling of 2026-12-15). On a value a run has just produced the panic is a failure
//! outside the inputs (`OutsideFailure::FunctionPanicked`); on a result
//! already stored it is a failure given at the path that needed the
//! function in the snapshot's index only (`Failure::FunctionPanicked`), as
//! Leo ruled (2026-12-20, esc-12076-3, Q1 = B). Every toy here breaks O17
//! on purpose; each counts the panics it raised on the test's thread, so
//! that a test shows the core reached the function it pins.

use std::cell::Cell as Counted;
use std::num::NonZeroU64;
use std::thread::LocalKey;

use reify_eval_core::{
    Answer, BesideBody, Builder, ClaimFailure, Cx, Declaration, Erased, Event, Failure, Hash128,
    Input, InputKey, Kind, KindId, Limit, Outcome, OutsideFailure, Path, Produced, Rederived, Ref,
    Step, Turn,
};

use crate::toy::{self, Contented, Members};

thread_local! {
    /// How many times `ContentPanics::content` panicked on this thread.
    static CONTENT_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times `SizePanics::size` panicked on this thread.
    static SIZE_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many runs of `NumberedRerun` have ended on this thread.
    static RERUN_RUNS: Counted<i64> = const { Counted::new(0) };
    /// How many times `NumberedRerun::content` panicked on this thread.
    static RERUN_CONTENT_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times `DeclaresPanics::declares` panicked on this thread.
    static DECLARES_PANICS: Counted<u64> = const { Counted::new(0) };
    /// Whether `SwitchedDeclares::declares` panics on this thread.
    static SWITCHED_ON: Counted<bool> = const { Counted::new(false) };
    /// How many times `SwitchedDeclares::declares` panicked on this
    /// thread.
    static SWITCHED_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times `LateDeclares::declares` was called on this thread.
    static LATE_CALLS: Counted<u64> = const { Counted::new(0) };
    /// How many times `LateDeclares::declares` panicked on this thread.
    static LATE_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times `StepsPanicsAtOnce::steps` panicked on this thread.
    static STEPS_AT_ONCE_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times the steps of a `StepsPanicsMidway` value panicked on
    /// this thread.
    static STEPS_MIDWAY_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times an iterator `PanicsOnDrop` panicked in its drop on
    /// this thread.
    static STEPS_DROP_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times an iterator `PanicsOnDrop` panicked before its drop,
    /// as it was asked for a step, on this thread.
    static STEPS_BEFORE_DROP_PANICS: Counted<u64> = const { Counted::new(0) };
    /// Whether the last iterator `PanicsOnDrop` dropped on this thread had
    /// given all its steps; `None` before any was dropped.
    static STEPS_DROPPED_AT_THE_END: Counted<Option<bool>> = const { Counted::new(None) };
    /// How many times `LateSteps::steps` was called on this thread.
    static LATE_STEPS_CALLS: Counted<u64> = const { Counted::new(0) };
    /// How many times `LateSteps::steps` panicked on this thread.
    static LATE_STEPS_PANICS: Counted<u64> = const { Counted::new(0) };
}

/// Counts a panic in `panics`, then raises it with `message`.
fn counted_panic(panics: &'static LocalKey<Counted<u64>>, message: &str) -> ! {
    panics.with(|panics| panics.set(panics.get() + 1));
    panic!("{message}")
}

/// How many panics `panics` has counted on this thread.
fn panicked(panics: &'static LocalKey<Counted<u64>>) -> u64 {
    panics.with(Counted::get)
}

/// Asserts that `failure` is a panic in `function` whose message holds
/// `message`.
fn assert_function_panicked(failure: OutsideFailure, function: BesideBody, message: &str) {
    match failure {
        OutsideFailure::FunctionPanicked {
            function: named,
            message: told,
        } => {
            assert_eq!(named, function, "the failure names the function");
            assert!(told.contains(message), "{told}");
        }
        other => panic!("expected a panic in {function:?}, got {other:?}"),
    }
}

/// Asserts that `answer` is final with the failure a panic in `function`
/// gives where the result it ran on is already stored, its message holding
/// `message`.
fn assert_failed_naming(answer: Answer<Erased>, function: BesideBody, message: &str) {
    match answer {
        Answer::Final(Outcome::Failure(Failure::FunctionPanicked {
            function: named,
            message: told,
        })) => {
            assert_eq!(named, function, "the failure names the function");
            assert!(told.contains(message), "{told}");
        }
        other => panic!("expected the failure of a panic in {function:?}, got {other:?}"),
    }
}

/// Asserts that `events` hold exactly one disagreement, at `at`, where
/// re-deriving the answer told met a panic in `function`.
fn assert_one_disagreement_naming(events: &[Event], at: &Path, function: BesideBody) {
    match toy::disagreements(events).as_slice() {
        [
            Event::Disagreed {
                path,
                rederived:
                    Rederived::Outcome(Outcome::Failure(Failure::FunctionPanicked {
                        function: named,
                        ..
                    })),
                ..
            },
        ] => {
            assert_eq!(path, at, "the disagreement is at the path told");
            assert_eq!(*named, function, "the re-derivation met the function");
        }
        other => panic!("expected one disagreement naming {function:?}, got {other:?}"),
    }
}

/// `inputs` and the input "unrelated", which nothing reads: a snapshot of
/// them, made by the core rather than by an edit, has an index of its own
/// even while one of `inputs` alone is live, since a snapshot is its
/// inputs' content, so it works out afresh every path it is asked for that
/// is answered in an index only, and finds what the store holds.
fn elsewhere(inputs: impl IntoIterator<Item = (InputKey, Input)>) -> Vec<(InputKey, Input)> {
    let mut inputs: Vec<_> = inputs.into_iter().collect();
    inputs.push(toy::named("unrelated", 1_i64));
    inputs
}

/// Reads the i64 at "x" and answers it, claimed deterministic; its
/// `content` panics on every value, breaking O17 on purpose.
struct ContentPanics;

impl Kind for ContentPanics {
    type Out = i64;
    const ID: KindId = KindId("test.content_panics");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        toy::produced_int(toy::read_int(cx, "x").await)
    }

    fn content(_out: &i64) -> Option<Hash128> {
        counted_panic(&CONTENT_PANICS, "toy content broke")
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "x" and answers it, claimed deterministic and hashed
/// by value; its `size` panics on every value, breaking O17 on purpose.
struct SizePanics;

impl Kind for SizePanics {
    type Out = i64;
    const ID: KindId = KindId("test.size_panics");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        toy::produced_int(toy::read_int(cx, "x").await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        counted_panic(&SIZE_PANICS, "toy size broke")
    }
}

/// Roots "broken", a `K` over the input a = 2, and "total", a cell over a.
fn broken_beside_a_cell<K: Kind>() -> Vec<(InputKey, Input)> {
    vec![
        toy::named("a", 2_i64),
        toy::root("broken", Declaration::new(K::ID).bind("x", toy::input("a"))),
        toy::root("total", toy::cell(&["a"])),
    ]
}

/// The model of a body panic (bodies.rs), with the panic in `function` of
/// `K` on the value its run just produced instead: root "broken" is pending
/// naming `function` with `message`, the next turn returns, the cell beside
/// it answers, and nothing was filed for "broken", so a later request runs
/// its body again and the core holds no last final result there. `panics`
/// counts the panics `K` raised.
fn a_finished_run_meets_a_panic_in<K: Kind>(
    function: BesideBody,
    message: &str,
    panics: &'static LocalKey<Counted<u64>>,
) {
    let mut core = toy::with_cell()
        .kind::<K>()
        .expect("distinct kinds")
        .build();
    let snapshot = core.snapshot(broken_beside_a_cell::<K>());
    let (broken, total) = (toy::at("broken"), toy::at("total"));

    let answer = toy::answer_alone(&mut core, &snapshot, &broken);
    assert_function_panicked(toy::pending(answer), function, message);
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert_eq!(panicked(panics), 1, "the function met the run's value once");

    let answer = toy::answer_alone(&mut core, &snapshot, &total);
    assert_eq!(answer.downcast::<i64>(), Answer::Final(Outcome::of(2)));

    let answer = toy::answer_alone(&mut core, &snapshot, &broken);
    assert_function_panicked(toy::pending(answer), function, message);
    assert_eq!(
        core.counters().body_runs(K::ID),
        2,
        "nothing was filed for the first run, so the body runs again"
    );
    assert_eq!(
        panicked(panics),
        2,
        "and its value meets the function again"
    );
    assert!(
        core.last_final(&broken).is_none(),
        "no final answer was given at the path"
    );
}

#[test]
fn a_content_that_panics_on_a_finished_run_s_value_is_pending_naming_content_and_the_next_turn_returns()
 {
    CONTENT_PANICS.with(|panics| panics.set(0));
    a_finished_run_meets_a_panic_in::<ContentPanics>(
        BesideBody::Content,
        "toy content broke",
        &CONTENT_PANICS,
    );
}

#[test]
fn a_size_that_panics_on_a_finished_run_s_value_is_pending_naming_size_and_nothing_is_filed() {
    SIZE_PANICS.with(|panics| panics.set(0));
    a_finished_run_meets_a_panic_in::<SizePanics>(BesideBody::Size, "toy size broke", &SIZE_PANICS);
}

/// Reads the i64 at "x", which only this kind reads, so that its result is
/// filed at a key of its own; then answers the number of its run on this
/// thread, claiming determinism falsely (O1, O8), as debug_mode.rs's
/// `Growing` does. Its `content` panics on 2, the value of the debug
/// mode's re-run, breaking O17 on purpose.
struct NumberedRerun;

impl Kind for NumberedRerun {
    type Out = i64;
    const ID: KindId = KindId("test.numbered_rerun");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        if let Err(failure) = toy::read_int(cx, "x").await {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        let run = RERUN_RUNS.with(|runs| {
            runs.set(runs.get() + 1);
            runs.get()
        });
        Produced::Deterministic(Outcome::of(run))
    }

    fn content(out: &i64) -> Option<Hash128> {
        if *out == 2 {
            counted_panic(&RERUN_CONTENT_PANICS, "toy content broke on the re-run");
        }
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Each false claim of determinism told among `events`: where, of which
/// kind, and how it was found false.
fn claims_failed(events: &[Event]) -> Vec<(Path, KindId, ClaimFailure)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::ClaimFailed {
                path,
                kind,
                failure,
                ..
            } => Some((path.clone(), *kind, failure.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_re_run_whose_value_s_content_panics_reports_the_claim_ended_outside() {
    RERUN_RUNS.with(|runs| runs.set(0));
    RERUN_CONTENT_PANICS.with(|panics| panics.set(0));
    let mut core = Builder::new()
        .rerun_claims(NonZeroU64::MIN)
        .kind::<NumberedRerun>()
        .expect("one kind")
        .build();
    let snapshot = core.snapshot([
        toy::named("d0", 0_i64),
        toy::root(
            "d",
            Declaration::new(NumberedRerun::ID).bind("x", toy::input("d0")),
        ),
    ]);
    let d = toy::at("d");

    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&d]);
    assert_eq!(
        toy::the_answer(&events, &request, &d).downcast::<i64>(),
        Answer::Final(Outcome::of(1)),
        "the first run's answer is told"
    );
    assert_eq!(
        panicked(&RERUN_CONTENT_PANICS),
        1,
        "the re-run's value met content"
    );
    let failed = claims_failed(&events);
    match failed.as_slice() {
        [
            (
                path,
                kind,
                ClaimFailure::EndedOutside(OutsideFailure::FunctionPanicked { function, message }),
            ),
        ] => {
            assert_eq!((path, *kind), (&d, NumberedRerun::ID));
            assert_eq!(*function, BesideBody::Content);
            assert!(
                message.contains("toy content broke on the re-run"),
                "{message}"
            );
        }
        other => panic!("expected the claim ended outside by content, got {other:?}"),
    }
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
}

/// Members good, a cell over the constant 1, and bad, a cell over the
/// constant 2.
fn good_and_bad() -> Members {
    toy::members([
        ("good", toy::cell_over([toy::constant(1)])),
        ("bad", toy::cell_over([toy::constant(2)])),
    ])
}

/// Answers `good_and_bad`, reading nothing, and declares those members by
/// its value, as a scope does; its `declares` panics at bad, breaking O17
/// on purpose.
struct DeclaresPanics;

impl Kind for DeclaresPanics {
    type Out = Members;
    const ID: KindId = KindId("test.declares_panics");
    const VERSION: u32 = 1;

    async fn run(_: &Cx) -> Produced<Members> {
        Produced::Deterministic(Outcome::of(good_and_bad()))
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        if *step == Step::named("bad") {
            counted_panic(&DECLARES_PANICS, "toy declares broke");
        }
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A panic in `declares` while the path below a stored result is worked
/// out gives that path a failure naming the function, in the snapshot's
/// index only, and whatever read it answers that it is blocked by it and is
/// filed; the result itself stays answered and stored. The function is not
/// called again for that path in that snapshot. A snapshot with an index of
/// its own (`elsewhere`) works the path out afresh and meets the panic
/// again, since the failure was never stored, while the reader's filed
/// result is found.
#[test]
fn a_declares_that_panics_at_a_step_gives_the_path_below_a_failure_naming_declares_and_its_parent_stays_answered()
 {
    DECLARES_PANICS.with(|panics| panics.set(0));
    let mut core = toy::with_scope()
        .kind::<DeclaresPanics>()
        .expect("distinct kinds")
        .build();
    let inputs = || {
        toy::root_scope(
            "root",
            toy::members([
                ("p", Declaration::new(DeclaresPanics::ID)),
                ("r", toy::cell_over([toy::sibling(&["p", "bad"])])),
            ]),
        )
    };
    let snapshot = core.snapshot(inputs());
    let (p, r) = (toy::member("p"), toy::member("r"));
    let good = toy::below("root", &["p", "good"]);
    let bad = toy::below("root", &["p", "bad"]);
    let blocked = Failure::BlockedBy {
        at: Ref::binding("0"),
    };

    let answers = toy::answers_to(&mut core, &snapshot, &[&p, &good, &bad, &r]);
    assert_eq!(
        toy::value_of::<Members>(answers[0].clone()),
        good_and_bad(),
        "p is final with its members"
    );
    assert_eq!(
        answers[1].clone().downcast::<i64>(),
        Answer::Final(Outcome::of(1)),
        "p/good is final"
    );
    assert_failed_naming(
        answers[2].clone(),
        BesideBody::Declares,
        "toy declares broke",
    );
    assert_eq!(
        toy::failed(answers[3].clone()),
        blocked,
        "r, which reads p/bad, is blocked by it"
    );
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert_eq!(core.counters().body_runs(DeclaresPanics::ID), 1);
    let first = panicked(&DECLARES_PANICS);
    assert!(first >= 1, "declares met step bad");

    let answer = toy::answer_alone(&mut core, &snapshot, &bad);
    assert_failed_naming(answer, BesideBody::Declares, "toy declares broke");
    assert_eq!(
        panicked(&DECLARES_PANICS),
        first,
        "declares is not called again for the path in that snapshot"
    );

    let cells = core.counters().body_runs(toy::Cell::ID);
    let again = core.snapshot(elsewhere(inputs()));
    let answers = toy::answers_to(&mut core, &again, &[&bad, &r]);
    assert_failed_naming(
        answers[0].clone(),
        BesideBody::Declares,
        "toy declares broke",
    );
    assert!(
        panicked(&DECLARES_PANICS) > first,
        "the failure was never stored, so a snapshot with an index of its own works the path out afresh"
    );
    assert_eq!(toy::failed(answers[1].clone()), blocked);
    assert_eq!(
        core.counters().body_runs(toy::Cell::ID),
        cells,
        "r's result was filed, so no cell runs again"
    );
    assert_eq!(
        core.counters().body_runs(DeclaresPanics::ID),
        1,
        "the stored parent stays, and is not run again"
    );
}

/// The members a scope-like kind reads at binding "members", as its
/// answer.
async fn members_read(cx: &Cx) -> Produced<Members> {
    Produced::Deterministic(cx.read::<Members>(&Ref::binding("members")).await)
}

/// Answers the members it reads at binding "members" and declares them by
/// its value, as a scope does; its `declares` panics while `SWITCHED_ON`
/// is set on this thread, breaking O15 and O17 on purpose.
struct SwitchedDeclares;

impl Kind for SwitchedDeclares {
    type Out = Members;
    const ID: KindId = KindId("test.switched_declares");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        if SWITCHED_ON.with(Counted::get) {
            counted_panic(&SWITCHED_PANICS, "toy declares broke once switched on");
        }
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Root scope "root" whose member p, of kind `declarer`, declares by its
/// value the member c, a cell over the input u = 1.
fn c_declared_by_p(declarer: KindId) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("u", 1_i64),
        toy::named("p.members", toy::members([("c", toy::cell(&["u"]))])),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([(
            "p",
            Declaration::new(declarer).bind("members", toy::input("p.members")),
        )]),
    ));
    inputs
}

/// An inherited child whose re-check re-reads its own declaration, after
/// its declarer's `declares` has started panicking, is answered again,
/// meets the panic and answers the failure naming `declares`.
#[test]
fn an_inherited_child_re_checked_after_its_declarer_s_declares_starts_panicking_answers_the_failure()
 {
    SWITCHED_ON.with(|on| on.set(false));
    SWITCHED_PANICS.with(|panics| panics.set(0));
    let mut core = toy::with_scope()
        .kind::<SwitchedDeclares>()
        .expect("distinct kinds")
        .build();
    let before = core.snapshot(c_declared_by_p(SwitchedDeclares::ID));
    let c = toy::below("root", &["p", "c"]);
    let (_live, answer) = toy::live_i64(&mut core, &before, &c);
    assert_eq!(answer, Answer::Final(Outcome::of(1)));

    SWITCHED_ON.with(|on| on.set(true));
    let after = toy::edited(&before, [toy::named("u", 5_i64)]);
    let answer = toy::answer_alone(&mut core, &after, &c);
    assert_failed_naming(
        answer,
        BesideBody::Declares,
        "toy declares broke once switched on",
    );
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert!(
        panicked(&SWITCHED_PANICS) >= 1,
        "re-reading c's declaration met the panic"
    );
}

/// Answers the members it reads at binding "members" and declares them by
/// its value, as a scope does; its `declares` panics from its second call
/// on this thread on, breaking O15 and O17 on purpose.
struct LateDeclares;

impl Kind for LateDeclares {
    type Out = Members;
    const ID: KindId = KindId("test.late_declares");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        let calls = LATE_CALLS.with(|calls| {
            calls.set(calls.get() + 1);
            calls.get()
        });
        if calls >= 2 {
            counted_panic(&LATE_PANICS, "toy declares broke on its second call");
        }
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The debug mode's re-derivation of a told answer meets a panic in its
/// declarer's `declares`, which gives the path the failure naming
/// `declares`: that differs from the answer told, because `LateDeclares`
/// breaks O15, so the debug mode reports a disagreement.
#[test]
fn the_debug_mode_reports_a_disagreement_where_re_deriving_an_answer_meets_a_panic_in_its_declarer_s_declares()
 {
    LATE_CALLS.with(|calls| calls.set(0));
    LATE_PANICS.with(|panics| panics.set(0));
    let mut core = toy::with_scope()
        .kind::<LateDeclares>()
        .expect("distinct kinds")
        .debug_mode()
        .build();
    let snapshot = core.snapshot(c_declared_by_p(LateDeclares::ID));
    let c = toy::below("root", &["p", "c"]);

    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&c]);
    assert_eq!(
        toy::the_answer(&events, &request, &c).downcast::<i64>(),
        Answer::Final(Outcome::of(1)),
        "c is told final"
    );
    assert_one_disagreement_naming(&events, &c, BesideBody::Declares);
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert_eq!(
        panicked(&LATE_PANICS),
        1,
        "the re-derivation's call of declares panicked"
    );
}

/// The children setting the tests of `steps` set: more than the two
/// members their nodes declare, so that a count that does not panic finds
/// the node within it.
const CHILDREN: u64 = 5;

/// Root "node", of kind `kind`, over the members a and b, cells over
/// constants, which it reads at binding "members"; with the children
/// setting `CHILDREN` where `limited`.
fn node_over_members(kind: KindId, limited: bool) -> Vec<(InputKey, Input)> {
    let members = toy::members([
        ("a", toy::cell_over([toy::constant(1)])),
        ("b", toy::cell_over([toy::constant(2)])),
    ]);
    let mut inputs = vec![
        toy::named("node.members", members),
        toy::root(
            "node",
            Declaration::new(kind).bind("members", toy::input("node.members")),
        ),
    ];
    if limited {
        inputs.push(toy::limit(Limit::ChildrenPerNode, CHILDREN));
    }
    inputs
}

/// Answers the members it reads and declares them by its value, as a
/// scope does; its `steps` panics before it gives an iterator, on every
/// value with members, breaking O17 on purpose.
struct StepsPanicsAtOnce;

impl Kind for StepsPanicsAtOnce {
    type Out = Members;
    const ID: KindId = KindId("test.steps_panics_at_once");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        if !out.0.is_empty() {
            counted_panic(&STEPS_AT_ONCE_PANICS, "toy steps broke");
        }
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `StepsPanicsAtOnce`, but its `steps` gives an iterator that yields the
/// first step and panics when asked for the second, breaking O17 on
/// purpose.
struct StepsPanicsMidway;

impl Kind for StepsPanicsMidway {
    type Out = Members;
    const ID: KindId = KindId("test.steps_panics_midway");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned().enumerate().map(|(at, step)| {
            if at == 1 {
                counted_panic(&STEPS_MIDWAY_PANICS, "toy steps broke midway");
            }
            step
        })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A panic in `K`'s `steps`, with `message`, counted in `panics`, while
/// the node's children are counted against the children setting: the node
/// answers the failure naming `steps` in that snapshot, and the next turn
/// returns; asked again in that snapshot it answers the same and `steps`
/// is not called again; a snapshot of the same inputs without the setting
/// answers the stored value, which no run made again; and a snapshot with
/// the setting and an index of its own (`elsewhere`) works the node out
/// afresh and meets the panic again.
fn a_count_of_children_meets_a_panic_in_steps_of<K: Kind>(
    message: &str,
    panics: &'static LocalKey<Counted<u64>>,
) {
    let mut core = toy::with_cell()
        .kind::<K>()
        .expect("distinct kinds")
        .build();
    let limited = core.snapshot(node_over_members(K::ID, true));
    let node = toy::at("node");

    let answer = toy::answer_alone(&mut core, &limited, &node);
    assert_failed_naming(answer, BesideBody::Steps, message);
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    let first = panicked(panics);
    assert!(first >= 1, "the count met the panic");

    let answer = toy::answer_alone(&mut core, &limited, &node);
    assert_failed_naming(answer, BesideBody::Steps, message);
    assert_eq!(
        panicked(panics),
        first,
        "steps is not called again for the node in that snapshot"
    );

    let unlimited = core.snapshot(node_over_members(K::ID, false));
    let answer = toy::answer_alone(&mut core, &unlimited, &node);
    assert_eq!(
        toy::value_of::<Members>(answer).0.len(),
        2,
        "without the setting, the node answers its members"
    );
    assert_eq!(
        core.counters().body_runs(K::ID),
        1,
        "the value the run produced stayed stored"
    );

    let again = core.snapshot(elsewhere(node_over_members(K::ID, true)));
    let answer = toy::answer_alone(&mut core, &again, &node);
    assert_failed_naming(answer, BesideBody::Steps, message);
    assert!(
        panicked(panics) > first,
        "a snapshot with an index of its own works the node out afresh"
    );
    assert_eq!(core.counters().body_runs(K::ID), 1);
}

#[test]
fn a_steps_that_panics_under_a_children_setting_gives_the_node_a_failure_naming_steps_and_its_stored_value_stays()
 {
    STEPS_AT_ONCE_PANICS.with(|panics| panics.set(0));
    STEPS_MIDWAY_PANICS.with(|panics| panics.set(0));
    a_count_of_children_meets_a_panic_in_steps_of::<StepsPanicsAtOnce>(
        "toy steps broke",
        &STEPS_AT_ONCE_PANICS,
    );
    a_count_of_children_meets_a_panic_in_steps_of::<StepsPanicsMidway>(
        "toy steps broke midway",
        &STEPS_MIDWAY_PANICS,
    );
}

/// The steps of a value of `Members`, given one by one; asked for the
/// step after `panics_at` steps, it panics. Its drop panics, breaking O17
/// on purpose, after noting in `STEPS_DROPPED_AT_THE_END` whether it had
/// given all its steps.
struct PanicsOnDrop {
    steps: std::vec::IntoIter<Step>,
    given: usize,
    panics_at: Option<usize>,
    at_the_end: bool,
}

impl PanicsOnDrop {
    fn over(out: &Members, panics_at: Option<usize>) -> Self {
        Self {
            steps: out.0.keys().cloned().collect::<Vec<_>>().into_iter(),
            given: 0,
            panics_at,
            at_the_end: false,
        }
    }
}

impl Iterator for PanicsOnDrop {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        if self.panics_at == Some(self.given) {
            counted_panic(
                &STEPS_BEFORE_DROP_PANICS,
                "toy steps broke before it was dropped",
            );
        }
        let step = self.steps.next();
        self.given += usize::from(step.is_some());
        self.at_the_end = step.is_none();
        step
    }
}

impl Drop for PanicsOnDrop {
    fn drop(&mut self) {
        STEPS_DROPPED_AT_THE_END.with(|at_the_end| at_the_end.set(Some(self.at_the_end)));
        counted_panic(&STEPS_DROP_PANICS, "toy steps broke as it was dropped");
    }
}

/// `StepsPanicsAtOnce`, but its `steps` gives an iterator that gives every
/// step and panics when it is dropped (`PanicsOnDrop`).
struct StepsPanicsOnDrop;

impl Kind for StepsPanicsOnDrop {
    type Out = Members;
    const ID: KindId = KindId("test.steps_panics_on_drop");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        PanicsOnDrop::over(out, None)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `StepsPanicsOnDrop`, but its iterator also panics when asked for the
/// second step, before it is dropped (`PanicsOnDrop`).
struct StepsPanicsBeforeAndOnDrop;

impl Kind for StepsPanicsBeforeAndOnDrop {
    type Out = Members;
    const ID: KindId = KindId("test.steps_panics_before_and_on_drop");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        PanicsOnDrop::over(out, Some(1))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A children setting of one, below the node's two members: the count
/// stops at the second step, the node declaring more than the setting
/// allows, and drops the kind's iterator before its steps run out. Its drop
/// panics, so the node answers the failure naming `steps`, not the failure
/// of too many children, and the next turn returns.
#[test]
fn a_count_that_stops_early_and_meets_a_panic_as_the_steps_are_dropped_gives_the_node_a_failure_naming_steps()
 {
    STEPS_DROP_PANICS.with(|panics| panics.set(0));
    STEPS_DROPPED_AT_THE_END.with(|at_the_end| at_the_end.set(None));
    let mut core = toy::with_cell()
        .kind::<StepsPanicsOnDrop>()
        .expect("distinct kinds")
        .build();
    let mut inputs = node_over_members(StepsPanicsOnDrop::ID, false);
    inputs.push(toy::limit(Limit::ChildrenPerNode, 1));
    let snapshot = core.snapshot(inputs);
    let node = toy::at("node");

    let answer = toy::answer_alone(&mut core, &snapshot, &node);
    assert_failed_naming(
        answer,
        BesideBody::Steps,
        "toy steps broke as it was dropped",
    );
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert!(panicked(&STEPS_DROP_PANICS) >= 1, "the drop panicked");
    assert_eq!(
        STEPS_DROPPED_AT_THE_END.with(Counted::get),
        Some(false),
        "the count stopped before the steps ran out"
    );
}

/// The children setting `CHILDREN`, above the node's two members: the
/// count runs to the end of the steps, and the kind's iterator, dropped
/// then, panics; the node answers the failure naming `steps`, as where
/// `steps` itself panics (`a_count_of_children_meets_a_panic_in_steps_of`).
#[test]
fn a_count_that_runs_to_the_end_and_meets_a_panic_as_the_steps_are_dropped_gives_the_node_a_failure_naming_steps()
 {
    STEPS_DROP_PANICS.with(|panics| panics.set(0));
    STEPS_DROPPED_AT_THE_END.with(|at_the_end| at_the_end.set(None));
    a_count_of_children_meets_a_panic_in_steps_of::<StepsPanicsOnDrop>(
        "toy steps broke as it was dropped",
        &STEPS_DROP_PANICS,
    );
    assert_eq!(
        STEPS_DROPPED_AT_THE_END.with(Counted::get),
        Some(true),
        "the count ran to the end of the steps"
    );
}

/// The kind's iterator panics as it is asked for the second step, and then
/// again as it is dropped: the node answers the failure naming `steps`
/// with the first panic's message, and the second panic does not leave
/// the core either.
#[test]
fn a_count_whose_steps_panic_and_then_panic_again_as_they_are_dropped_gives_the_node_the_first_panic()
 {
    STEPS_BEFORE_DROP_PANICS.with(|panics| panics.set(0));
    STEPS_DROP_PANICS.with(|panics| panics.set(0));
    STEPS_DROPPED_AT_THE_END.with(|at_the_end| at_the_end.set(None));
    a_count_of_children_meets_a_panic_in_steps_of::<StepsPanicsBeforeAndOnDrop>(
        "toy steps broke before it was dropped",
        &STEPS_BEFORE_DROP_PANICS,
    );
    assert_eq!(
        panicked(&STEPS_DROP_PANICS),
        panicked(&STEPS_BEFORE_DROP_PANICS),
        "each iterator that panicked was dropped, and panicked again"
    );
    assert_eq!(
        STEPS_DROPPED_AT_THE_END.with(Counted::get),
        Some(false),
        "the iterator was dropped before its steps ran out"
    );
}

/// A children setting set on an edit, with the node answered in the
/// snapshot edited and its request left live: the node, inherited, may
/// come out otherwise under the new setting, and its count meets the panic
/// in `steps`, so it answers the failure naming `steps`. The setting
/// removed on a further edit, the node, which answered that failure for its
/// count, is answered afresh: it answers its members, from the value
/// stored.
#[test]
fn a_children_setting_set_and_then_removed_on_edits_gives_a_node_whose_steps_panics_the_failure_and_then_its_value()
 {
    STEPS_AT_ONCE_PANICS.with(|panics| panics.set(0));
    let mut core = toy::with_cell()
        .kind::<StepsPanicsAtOnce>()
        .expect("distinct kinds")
        .build();
    let before = core.snapshot(node_over_members(StepsPanicsAtOnce::ID, false));
    let node = toy::at("node");
    let (before_live, events) = toy::evaluate_to_idle(&mut core, &before, &[&node]);
    assert_eq!(
        toy::the_value::<Members>(&events, &before_live, &node)
            .0
            .len(),
        2,
        "without the setting, the node answers its members"
    );
    assert_eq!(panicked(&STEPS_AT_ONCE_PANICS), 0, "nothing counted them");

    let after = toy::edited(&before, [toy::limit(Limit::ChildrenPerNode, CHILDREN)]);
    let (after_live, events) = toy::evaluate_to_idle(&mut core, &after, &[&node]);
    assert_failed_naming(
        toy::the_answer(&events, &after_live, &node),
        BesideBody::Steps,
        "toy steps broke",
    );
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert!(panicked(&STEPS_AT_ONCE_PANICS) >= 1);

    let back = after.edit([(InputKey::Limit(Limit::ChildrenPerNode), None)]);
    let answer = toy::answer_alone(&mut core, &back, &node);
    assert_eq!(
        toy::value_of::<Members>(answer).0.len(),
        2,
        "the setting removed, the node answers its members again"
    );
    assert_eq!(
        core.counters().body_runs(StepsPanicsAtOnce::ID),
        1,
        "from the value stored"
    );
}

/// Answers the members it reads and declares them by its value, as a
/// scope does; its `steps` panics from its second call on this thread on,
/// breaking O15 and O17 on purpose.
struct LateSteps;

impl Kind for LateSteps {
    type Out = Members;
    const ID: KindId = KindId("test.late_steps");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        members_read(cx).await
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        let calls = LATE_STEPS_CALLS.with(|calls| {
            calls.set(calls.get() + 1);
            calls.get()
        });
        if calls >= 2 {
            counted_panic(&LATE_STEPS_PANICS, "toy steps broke on its second call");
        }
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The debug mode's re-derivation of a told answer counts its children
/// against the setting again, and meets a panic in `steps`, which gives
/// the node the failure naming `steps`: that differs from the answer told,
/// because `LateSteps` breaks O15, so the debug mode reports a
/// disagreement.
#[test]
fn the_debug_mode_reports_a_disagreement_where_re_counting_a_node_s_children_meets_a_panic_in_steps()
 {
    LATE_STEPS_CALLS.with(|calls| calls.set(0));
    LATE_STEPS_PANICS.with(|panics| panics.set(0));
    let mut core = toy::with_cell()
        .kind::<LateSteps>()
        .expect("distinct kinds")
        .debug_mode()
        .build();
    let snapshot = core.snapshot(node_over_members(LateSteps::ID, true));
    let node = toy::at("node");

    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&node]);
    assert_eq!(
        toy::the_value::<Members>(&events, &request, &node).0.len(),
        2,
        "the node is told final with its members"
    );
    assert_one_disagreement_naming(&events, &node, BesideBody::Steps);
    assert_eq!(core.turn(), Turn::Idle, "the next turn returns");
    assert_eq!(
        panicked(&LATE_STEPS_PANICS),
        1,
        "the re-derivation's call of steps panicked"
    );
}

thread_local! {
    /// How many times `DeclaresPanicsOver::declares` panicked on this
    /// thread.
    static DECLARES_OVER_PANICS: Counted<u64> = const { Counted::new(0) };
}

/// Reads the i64 at binding "k", then answers `good_and_bad`, declaring
/// those members by its value, as a scope does; its `declares` panics at
/// bad, as `DeclaresPanics`'s does, breaking O17 on purpose. Over a
/// solve's unknown it depends on each trial's substitution.
struct DeclaresPanicsOver;

impl Kind for DeclaresPanicsOver {
    type Out = Members;
    const ID: KindId = KindId("test.declares_panics_over");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        if let Err(failure) = toy::read_int(cx, "k").await {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        Produced::Deterministic(Outcome::of(good_and_bad()))
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        if *step == Step::named("bad") {
            counted_panic(&DECLARES_OVER_PANICS, "toy declares broke over k");
        }
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A solve over k whose one constraint c0 reads p/bad, where p reads k and
/// its `declares` panics at bad: under each trial p depended on k, and the
/// path p/bad answers the failure naming `declares`, given in the trial's
/// index only. A run among whose nodes that depended one answered such a
/// failure is filed nowhere, as one that met a limit failure is
/// (rested_on_not_filed.rs), so after an unrelated edit the solve runs
/// again.
#[test]
fn a_solve_under_whose_trials_a_path_below_a_node_that_depended_meets_a_panic_in_declares_runs_again_after_an_unrelated_edit()
 {
    DECLARES_OVER_PANICS.with(|panics| panics.set(0));
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", toy::solve_over(&["k"], &[&["c0"]])),
            ("k", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "p",
                Declaration::new(DeclaresPanicsOver::ID).bind("k", toy::sibling(&["k"])),
            ),
            ("c0", toy::cell_over([toy::sibling(&["p", "bad"])])),
        ]),
    ));
    inputs.push(toy::named("problem", toy::ints(1..=2, 1)));
    let builder = toy::with_every_kind()
        .kind::<DeclaresPanicsOver>()
        .expect("distinct kinds");

    let (work, told) = toy::after_an_unrelated_edit(
        builder,
        inputs,
        &[toy::Solve::ID],
        &[toy::member("solve")],
        false,
    );
    assert_eq!(
        told.into_iter().map(toy::failed).collect::<Vec<_>>(),
        [Failure::OfKind {
            kind: toy::Solve::ID,
            code: toy::NO_CANDIDATE_HOLDS,
        }],
        "no candidate holds: c0 is blocked under each trial"
    );
    assert_eq!(
        work.runs_of(toy::Solve::ID),
        1,
        "a run among whose nodes that depended one answered a failure given in the index only is filed nowhere"
    );
    assert!(
        panicked(&DECLARES_OVER_PANICS) >= 1,
        "declares met step bad under a trial"
    );
}
