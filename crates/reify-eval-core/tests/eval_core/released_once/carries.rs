//! `Carries`, the kind of the in-flight walk (design section 5): it reads
//! two shapes in one `read_all`, publishes what it read as a partial, then
//! runs a section of its own that waits at the toy kernel's gate and
//! measures both boxes through their `HeldBox`es. So its boxes are held in
//! turn by its reading while it waits on the other shape, by its
//! intermediate answer, by its body across its section and by its section's
//! closure while queued. Its body notes each phase it reaches in a diary of
//! the thread that polls it, which is the host's.

use std::cell::RefCell;
use std::sync::Arc;

use reify_eval_core::{Binding, Cx, Declaration, Kind, KindId, Outcome, Produced, Ref, Wanted};

use crate::toy::{BoxShape, ToyKernel};

/// What `Carries` answers: the boxes it read, by the very allocations the
/// core holds them in, and their volume as the kernel measured it, which a
/// partial does not have yet.
#[derive(Debug)]
pub struct Carried {
    pub boxes: [Arc<BoxShape>; 2],
    pub volume: Option<i64>,
}

/// Where a run of `Carries` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting on its one reading of both shapes.
    Reading,
    /// Its section started, both boxes held across it.
    AwaitingItsSection,
    BackFromItsSection,
}

/// What a run of `Carries` noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noted {
    Reached(Phase),
    Completed,
    /// Dropped before completing, in this phase.
    Dropped(Phase),
}

thread_local! {
    static DIARY: RefCell<Vec<Noted>> = const { RefCell::new(Vec::new()) };
}

/// What the runs of `Carries` polled on this thread noted since the last
/// call, in order.
pub fn taken_notes() -> Vec<Noted> {
    DIARY.with(|diary| std::mem::take(&mut *diary.borrow_mut()))
}

/// Notes `noted`; nothing once the thread is ending and its diary gone.
fn note(noted: Noted) {
    let _ = DIARY.try_with(|diary| diary.borrow_mut().push(noted));
}

/// A run between its first poll and its end: dropped, where it is dropped
/// before it completes.
struct Run {
    phase: Phase,
    completed: bool,
}

impl Run {
    fn reading() -> Self {
        note(Noted::Reached(Phase::Reading));
        Run {
            phase: Phase::Reading,
            completed: false,
        }
    }

    fn at(&mut self, phase: Phase) {
        self.phase = phase;
        note(Noted::Reached(phase));
    }

    fn completed(mut self) {
        self.completed = true;
        note(Noted::Completed);
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if !self.completed {
            note(Noted::Dropped(self.phase));
        }
    }
}

/// Reads the boxes at "first" and "second" in one reading; a failure or
/// absent read is its answer. Claimed deterministic, not hashed by value,
/// and stated to cost the store 1 byte.
pub struct Carries;

impl Kind for Carries {
    type Out = Carried;
    const ID: KindId = KindId("released_once.carries");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Carried> {
        let mut run = Run::reading();
        let wanted = ["first", "second"].map(|name| Wanted::Ref(Ref::binding(name)));
        let read = cx.read_all::<BoxShape>(&wanted).await;
        let boxes = match read.into_iter().map(a_box).collect::<Result<Vec<_>, _>>() {
            Ok(boxes) => <[Arc<BoxShape>; 2]>::try_from(boxes).expect("two boxes read"),
            Err(outcome) => return Produced::Deterministic(outcome),
        };
        cx.emit(Carried {
            boxes: boxes.clone(),
            volume: None,
        });
        run.at(Phase::AwaitingItsSection);
        let measured = boxes.clone();
        let volume = cx
            .exclusive(move |kernel: &mut ToyKernel, _| {
                kernel.pass_gate();
                measured
                    .iter()
                    .map(|shape| kernel.measure(shape.handle.0))
                    .sum()
            })
            .await;
        run.at(Phase::BackFromItsSection);
        run.completed();
        Produced::Deterministic(Outcome::of(Carried {
            boxes,
            volume: Some(volume),
        }))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The box `read` holds, or what `Carries` answers in its place.
fn a_box(read: Outcome<BoxShape>) -> Result<Arc<BoxShape>, Outcome<Carried>> {
    match read {
        Outcome::Value(shape) => Ok(shape),
        Outcome::Failure(failure) => Err(Outcome::Failure(failure)),
        Outcome::Absent => Err(Outcome::Absent),
    }
}

/// A `Carries` of the boxes `first` and `second` name.
pub fn carries(first: Binding, second: Binding) -> Declaration {
    Declaration::new(Carries::ID)
        .bind("first", first)
        .bind("second", second)
}
