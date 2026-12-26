//! The check shown able to fail inside the test binary: each test runs a
//! real walk, or the real rules on a real core, with a wrong kind, a wrong
//! kernel or a wrong model, and asserts which rule broke and how.
//!
//! Q1, Q2 and Q3 are shown failing on records fed by hand, by the unit
//! tests of `rules` (`rules::fed`), each asserting the exact breach. Two
//! rules are not shown failing here: Q4, since a release that never runs
//! is the core's doing, not a kind's (the core runs the release a thing's
//! last holder sends), and B2, since a wrong wrapper that polls a body is
//! not a wrong core. Both are left to broken copies of the core.

use std::thread::{self, ThreadId};

use reify_eval_core::{
    Budget, Builder, Cx, Declaration, Kind, KindId, Outcome, OutsideEngine, Produced, Release,
};

use crate::held_record::{Record, Thing, Witnessed};
use crate::logged::Ordinal;
use crate::toy::{self, ToyKernel, Watch, World};

use super::bookkeeping::{self, Bed};
use super::breached::{Broken, When};
use super::held_by::{HeldBy, Holder, Move, Snap};
use super::holders;
use super::ledger::{Asking, Move as Step};
use super::rules::{self, Breach, Fault, Rule};
use super::run_rules::{RunFault, RunRule};
use super::stamped::{Stamps, Which};

/// Q7 fails where the model leaves out the store the host took, at the
/// first trim after every other holder has let go: the model says the
/// trim removes the box's result, and the record shows the box still held.
#[test]
fn q7_fails_after_the_trim_a_model_without_the_taken_store_says_lets_the_box_go() {
    let session = [
        Move::End(Snap::A),
        Move::DropValue(Snap::A),
        Move::End(Snap::B),
        Move::DropValue(Snap::B),
        Move::DropKeptAnswer,
        Move::TakeEvents,
        Move::Trim,
        Move::DropTakenStore,
        Move::Trim,
    ];
    let wrong = HeldBy::at_rest().without(Holder::TakenStore);

    let breached = holders::walk(&[session.to_vec()], wrong)
        .expect_err("Q7 fails against a model without the taken store");

    println!("{breached}");
    assert_eq!(breached.when, When::AfterMove(7), "after the first trim");
    let [Broken::HeldOtherwise(held)] = &breached.broken[..] else {
        panic!("only Q7 breaks: {breached}");
    };
    assert!(held.let_go.is_none(), "the box is still held: {breached}");
    assert_eq!(held.named, [], "the wrong model names no holder of it");
    assert!(
        breached
            .to_string()
            .contains("the model names no holder of it"),
        "the breach says so in words: {breached}"
    );
}

/// A wrong kind: it makes a box, keeps its number and lets the box go in
/// its first section, then measures by the number in a second. It was the
/// box's only holder, so the box is released before the use.
struct MeasuresByNumber;

impl Kind for MeasuresByNumber {
    type Out = i64;
    const ID: KindId = KindId("released_once.measures_by_number");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let number = cx
            .exclusive(|kernel: &mut ToyKernel, section| {
                let (shape, _) = kernel.make_box(2, section);
                shape.0
            })
            .await;
        let volume = cx
            .exclusive(move |kernel: &mut ToyKernel, _| kernel.measure(number))
            .await;
        Produced::Deterministic(Outcome::of(volume))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Q5 fails on the wrong kind: its second section uses the box after the
/// release its first section's letting go queued ahead of it.
#[test]
fn q5_fails_where_a_kind_measures_a_box_by_its_number_after_letting_it_go() {
    let (watch, world) = (Watch::default(), World::default());
    let kinds = toy::with_toys().kind::<MeasuresByNumber>();
    let mut core = toy::ungated_in(kinds.expect("its id is its own"), &watch, &world);
    let snapshot = core.snapshot([toy::root("m", Declaration::new(MeasuresByNumber::ID))]);
    let request = core.evaluate(&snapshot, toy::roots(&["m"]), Budget::unlimited());
    core.run();
    core.end(request);
    core.drain();

    let record = world.record();
    let kernel: Vec<ThreadId> = watch.home().into_iter().collect();
    let breaches = rules::after_a_drain(&record, &kernel, thread::current().id());

    println!("{record}");
    let [Breach { rule, fault }] = &breaches[..] else {
        panic!("only Q5 breaks: {breaches:?}\n{record}");
    };
    assert_eq!(*rule, Rule::NeverUsedAfter);
    let Fault::UsedAfterRelease {
        thing,
        released,
        used,
    } = fault
    else {
        panic!("a use after the release: {fault}");
    };
    assert_eq!(*thing, Thing(1));
    assert!(released.at < used.at, "{record}");
}

/// What `Hoard` keeps under its record's lock: nothing.
#[derive(Default)]
struct Nothing;

/// A wrong kernel: it keeps the thing it made, which a resource may not
/// (obligation O11), so its thing is never let go.
struct Hoard {
    record: Record<Nothing>,
    kept: Vec<Witnessed<Hoard, Piece>>,
    home: ThreadId,
}

impl Drop for Hoard {
    fn drop(&mut self) {
        self.record.lock().note_torn_down(self.home);
    }
}

#[derive(Debug)]
struct Piece;

impl Release<Hoard> for Piece {
    fn release(self, hoard: &mut Hoard) {
        hoard.record.lock().note_released(Thing(1));
    }
}

/// Makes a piece on the hoard, which keeps it.
struct HoardsOne;

impl Kind for HoardsOne {
    type Out = i64;
    const ID: KindId = KindId("released_once.hoards_one");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        cx.exclusive(|hoard: &mut Hoard, section| {
            let held = section.hold(Piece);
            let piece = hoard.record.lock().note_made(Thing(1), None, held);
            hoard.kept.push(piece);
        })
        .await;
        Produced::Deterministic(Outcome::of(1))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Q6 and Q11 fail on the wrong kernel: once the host let go of
/// everything, trimmed and drained, its thing is still held; once the
/// core's drop returned, it is not released and the kernel is not torn
/// down. Its thread is left serving the thing it keeps, as the core leaves
/// a resource that keeps a thing of its own.
#[test]
fn q6_and_q11_fail_where_a_kernel_keeps_a_thing_it_made() {
    let record = Record::<Nothing>::default();
    let mut core = Builder::new()
        .kind::<HoardsOne>()
        .expect("one kind")
        .build();
    let kept = record.clone();
    core.add_resource(move || {
        let hoard = Hoard {
            record: kept,
            kept: Vec::new(),
            home: thread::current().id(),
        };
        (hoard, OutsideEngine::none())
    });
    let snapshot = core.snapshot([toy::root("h", Declaration::new(HoardsOne::ID))]);
    let request = core.evaluate(&snapshot, toy::roots(&["h"]), Budget::unlimited());
    core.run();
    core.end(request);
    drop(snapshot);
    drop(core.take_events());
    core.drain();
    core.trim();
    core.drain();

    let in_the_end = record.reading();
    let made = in_the_end.lives()[0]
        .made
        .expect("the hoard made its piece");
    let hoard = [made.on];
    let at_the_end = rules::in_the_end(&in_the_end, &hoard);
    drop(core);
    let dropped = record.reading();
    let at_the_drop = rules::when_the_drop_returned(&dropped, &hoard);

    let still_held = Fault::StillHeld {
        thing: Thing(1),
        made,
    };
    assert_eq!(
        at_the_end,
        [Breach {
            rule: Rule::EverythingLetGoInTheEnd,
            fault: still_held
        }],
        "{in_the_end}"
    );
    let unreleased = Fault::Unreleased {
        thing: Thing(1),
        made,
    };
    let standing = Fault::NotTornDown { home: made.on };
    let rule = Rule::CleanWhenTheDropReturns;
    assert_eq!(
        at_the_drop,
        [
            Breach {
                rule,
                fault: unreleased
            },
            Breach {
                rule,
                fault: standing
            }
        ],
        "{dropped}"
    );
}

/// A wrong `Stamped`: it stamps its second section's product with the
/// ordinal of the run before its own.
struct RunBefore;

impl Stamps for RunBefore {
    fn second(run: Ordinal) -> Ordinal {
        Ordinal(run.0 - 1)
    }
}

/// B1 fails on the wrong `Stamped`, in the bookkeeping walk's own session:
/// once its first run is given its second section's product, which carries
/// the ordinal of a run before it.
#[test]
fn b1_fails_where_a_kind_stamps_its_second_product_with_another_run() {
    let wrong = Bed {
        kinds: bookkeeping::kinds::<RunBefore>,
        reruns: false,
    };
    let moves = [
        Step::Open(Asking::Stamped),
        Step::Turn,
        Step::LetOn,
        Step::LetOn,
        Step::Wait,
        Step::LetOn,
        Step::Wait,
    ];

    let breached = bookkeeping::session(wrong, &moves).expect_err("B1 fails");

    println!("{breached}");
    assert_eq!(
        breached.when,
        When::AfterMoveUndrained(7),
        "after the last wait"
    );
    let [Broken::Run(breach)] = &breached.broken[..] else {
        panic!("only B1 breaks: {breached}");
    };
    assert_eq!(breach.rule, RunRule::ReachesOnlyItsRun);
    let foreign = RunFault::GivenForeign {
        run: Ordinal(1),
        which: Which::Second,
        stamp: Ordinal(0),
    };
    assert_eq!(breach.fault, foreign);
}
