//! A panic in a function a kind supplies beside its body (`content`,
//! `declares`, `steps`, `size`) never leaves the core through a host call:
//! the core contains it as it contains a body's, and reports it as a
//! failure outside the inputs naming the function and carrying the panic's
//! message (contract 9, O17; task #12076). Every toy here breaks O17 on
//! purpose; each counts the panics it raised on the test's thread, so that
//! a test shows the core reached the function it pins.

use std::cell::Cell as Counted;
use std::num::NonZeroU64;
use std::thread::LocalKey;

use reify_eval_core::{
    Answer, BesideBody, Builder, ClaimFailure, Cx, Declaration, Event, Hash128, Input, InputKey,
    Kind, KindId, Outcome, OutsideFailure, Path, Produced, Turn,
};

use crate::toy::{self, Contented};

thread_local! {
    /// How many times `ContentPanics::content` panicked on this thread.
    static CONTENT_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many times `SizePanics::size` panicked on this thread.
    static SIZE_PANICS: Counted<u64> = const { Counted::new(0) };
    /// How many runs of `NumberedRerun` have ended on this thread.
    static RERUN_RUNS: Counted<i64> = const { Counted::new(0) };
    /// How many times `NumberedRerun::content` panicked on this thread.
    static RERUN_CONTENT_PANICS: Counted<u64> = const { Counted::new(0) };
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
