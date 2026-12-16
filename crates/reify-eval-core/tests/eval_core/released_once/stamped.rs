//! The kinds of the bookkeeping family (design section 7). `Stamped` makes
//! a box in a first section and measures it in a second, each on the toy
//! kernel, and every product, progress note and partial its sections send
//! carries the ordinal of the run that started them (`logged::Ordinal`).
//! `ReadsBoth` awaits the `Stamped` node and another in one reading. Each
//! run is logged (`logged::Run`), and notes in a diary of the thread that
//! polls it each request it makes of the core and the ordinal each product
//! it is given carries; it never panics on a foreign one.

use std::cell::RefCell;
use std::fmt;
use std::marker::PhantomData;

use reify_eval_core::{
    Binding, Cx, Declaration, InputKey, Kind, KindId, Outcome, Produced, Ref, Wanted,
};

use crate::logged::{Ordinal, Run};
use crate::toy::{HeldBox, ToyKernel};

/// What a run of `Stamped` answers, and publishes as its partial with no
/// volume yet: the run whose result it is.
#[derive(Debug, PartialEq, Eq)]
pub struct Stamping {
    pub run: Ordinal,
    pub volume: Option<i64>,
}

/// The progress note a first section of `Stamped` sends, besides the one
/// the toy kernel sends as it makes the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp(pub Ordinal);

/// The product of a first section: the box it made.
struct Made {
    stamp: Ordinal,
    shape: HeldBox,
}

/// The product of a second section, of another type than the first's.
struct Measured {
    stamp: Ordinal,
    volume: i64,
}

/// Which of a run's two sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    First,
    Second,
}

impl fmt::Display for Which {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Which::First => write!(f, "first section"),
            Which::Second => write!(f, "second section"),
        }
    }
}

/// A request a run made of the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A read of an input or a node, or of two nodes at once.
    Read,
    Section(Which),
}

/// What a run noted in its thread's diary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noted {
    Asked {
        run: Ordinal,
        asked: Asked,
    },
    /// The run was given the product of its section `which`, carrying the
    /// ordinal `stamp`.
    Given {
        run: Ordinal,
        which: Which,
        stamp: Ordinal,
    },
}

thread_local! {
    static DIARY: RefCell<Vec<Noted>> = const { RefCell::new(Vec::new()) };
}

/// What the runs polled on this thread noted since the last call, in order.
pub fn taken_notes() -> Vec<Noted> {
    DIARY.with(|diary| std::mem::take(&mut *diary.borrow_mut()))
}

/// Notes `noted`; nothing once the thread is ending and its diary gone.
fn note(noted: Noted) {
    let _ = DIARY.try_with(|diary| diary.borrow_mut().push(noted));
}

/// How a kind of this family stamps the product of a run's second section:
/// the right way, with the run's own ordinal, or as a wrong kind does.
pub trait Stamps: 'static {
    fn second(run: Ordinal) -> Ordinal;
}

/// Every product with the ordinal of the run that started its section.
pub struct OwnRun;

impl Stamps for OwnRun {
    fn second(run: Ordinal) -> Ordinal {
        run
    }
}

/// Reads the side bound at "side"; makes a box of it in a first section,
/// which then sends a note and a partial stamped with the run's ordinal and
/// passes the gate once more, so that a test knows both are sent; then
/// passes the gate in a second section, measures the box and lets it go.
/// It answers its volume, claimed deterministic and not hashed by value, so
/// that a re-run's answer, of another run, is not taken for another
/// content.
pub struct StampedAs<S>(PhantomData<fn() -> S>);

pub type Stamped = StampedAs<OwnRun>;

impl<S: Stamps> Kind for StampedAs<S> {
    type Out = Stamping;
    const ID: KindId = KindId("released_once.stamped");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Stamping> {
        let run = Run::polled(Self::ID);
        let ordinal = run.ordinal();
        run.counting(stamped::<S>(cx, ordinal)).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

async fn stamped<S: Stamps>(cx: &Cx, run: Ordinal) -> Produced<Stamping> {
    note(Noted::Asked {
        run,
        asked: Asked::Read,
    });
    let side = match cx.read::<i64>(&Ref::binding("side")).await {
        Outcome::Value(side) => *side,
        Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
    };
    let made = asked(
        run,
        Which::First,
        cx.exclusive(move |kernel: &mut ToyKernel, section| {
            let (shape, _) = kernel.make_box(side, section);
            section.progress(Stamp(run));
            section.emit(Stamping { run, volume: None });
            kernel.pass_gate();
            Made { stamp: run, shape }
        }),
    )
    .await;
    given(run, Which::First, made.stamp);
    let stamp = S::second(run);
    let measured = asked(
        run,
        Which::Second,
        cx.exclusive(move |kernel: &mut ToyKernel, _| {
            kernel.pass_gate();
            let volume = kernel.measure(made.shape.0);
            Measured { stamp, volume }
        }),
    )
    .await;
    given(run, Which::Second, measured.stamp);
    Produced::Deterministic(Outcome::of(Stamping {
        run,
        volume: Some(measured.volume),
    }))
}

/// `section`, noted asked by `run` as its section `which`.
fn asked<F: Future>(run: Ordinal, which: Which, section: F) -> F {
    note(Noted::Asked {
        run,
        asked: Asked::Section(which),
    });
    section
}

fn given(run: Ordinal, which: Which, stamp: Ordinal) {
    note(Noted::Given { run, which, stamp });
}

/// A `Stamped` node of the side the host names `side`.
pub fn stamped_of(side: &str) -> Declaration {
    Declaration::new(Stamped::ID).bind("side", Binding::Input(InputKey::named(side)))
}

/// Reads "first" and "second" in one reading, typed as `Stamped`'s answer,
/// and answers how many of the two were values. Its second node is of
/// another kind, so that the reading awaits two nodes, which answer at
/// different times: what it reads there is a failure naming both types,
/// which does not matter here.
pub struct ReadsBoth;

impl Kind for ReadsBoth {
    type Out = i64;
    const ID: KindId = KindId("released_once.reads_both");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let run = Run::polled(Self::ID);
        let ordinal = run.ordinal();
        run.counting(reads_both(cx, ordinal)).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

async fn reads_both(cx: &Cx, run: Ordinal) -> Produced<i64> {
    note(Noted::Asked {
        run,
        asked: Asked::Read,
    });
    let wanted = ["first", "second"].map(|name| Wanted::Ref(Ref::binding(name)));
    let read = cx.read_all::<Stamping>(&wanted).await;
    let values = read
        .iter()
        .filter(|outcome| matches!(outcome, Outcome::Value(_)))
        .count();
    Produced::Deterministic(Outcome::of(i64::try_from(values).expect("two at most")))
}

/// A `ReadsBoth` of the nodes `first` and `second` name.
pub fn reads_both_of(first: Binding, second: Binding) -> Declaration {
    Declaration::new(ReadsBoth::ID)
        .bind("first", first)
        .bind("second", second)
}
