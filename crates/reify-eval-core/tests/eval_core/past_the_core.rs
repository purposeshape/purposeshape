//! What becomes of a resource and its held things when its core is
//! dropped (contract 5.5): with nothing held, the resource is torn down
//! before the drop returns; a store taken from the core keeps it waiting;
//! and what it made, which a holder lets go of after its core is gone,
//! still goes back to that resource's thread and is released there once
//! (catalogue Q-C16, second half, and D12). The resource is torn down on
//! that thread after the last release. The kernel here and
//! each shape it makes tell the test what happens to them, and on which
//! thread, so the test waits on what they tell and on no clock.

use std::any::type_name;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, ThreadId};

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Erased, Held, Input, InputKey, Kind, KindId,
    Outcome, OutsideEngine, OutsideFailure, Produced, Release, Turn,
};

use crate::toy;

/// What happened to the kernel or to one of its shapes.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Told {
    /// The shape of this number was given back to its kernel.
    Released(u32),
    /// The shape of this number was dropped.
    Dropped(u32),
    /// The kernel was torn down.
    TornDown,
}

/// Where the kernel and its shapes tell what happened, and on which thread.
type Tell = Sender<(Told, ThreadId)>;

/// Tells `what`, on this thread. A test that already failed has dropped
/// the receiver, so a send that fails is ignored, never a panic in a drop.
fn tell(told: &Tell, what: Told) {
    let _ = told.send((what, thread::current().id()));
}

/// A resource that tells when it is torn down. Given a gate, the first
/// shape it makes waits there until the gate opens, that is, until every
/// sender of it is gone.
struct TellingKernel {
    told: Tell,
    gate: Option<Receiver<()>>,
}

impl Drop for TellingKernel {
    fn drop(&mut self) {
        tell(&self.told, Told::TornDown);
    }
}

/// A numbered thing held in a `TellingKernel`. A release that runs tells
/// `Released` and then, as the shape goes, `Dropped`; a release dropped
/// unrun tells `Dropped` alone.
#[derive(Debug)]
struct TellingShape {
    number: u32,
    told: Tell,
}

impl Release<TellingKernel> for TellingShape {
    fn release(self, kernel: &mut TellingKernel) {
        tell(&kernel.told, Told::Released(self.number));
    }
}

impl Drop for TellingShape {
    fn drop(&mut self) {
        tell(&self.told, Told::Dropped(self.number));
    }
}

/// A shape held in the kernel, and the thread it was made on.
#[derive(Debug)]
struct Kept {
    shape: Held<TellingKernel, TellingShape>,
    made_on: ThreadId,
}

/// A resource whose teardown opens a `TellingKernel`'s gate. A core tears
/// a resource down only when the core is dropped, after sending the
/// resource its stop.
struct Gatekeeper {
    _opens: Sender<()>,
}

/// Makes the shape numbered by the i64 at "number" in the kernel, once
/// the kernel's gate, if it has one, opens.
struct MakeShape;

impl Kind for MakeShape {
    type Out = Kept;
    const ID: KindId = KindId("toy.make_telling_shape");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Kept> {
        let number = match toy::read_int(cx, "number").await {
            Ok(Some(number)) => u32::try_from(number).expect("a shape's number fits a u32"),
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let kept = cx
            .exclusive(move |kernel: &mut TellingKernel, section| {
                if let Some(gate) = kernel.gate.take() {
                    let _ = gate.recv();
                }
                Kept {
                    shape: section.hold(TellingShape {
                        number,
                        told: kernel.told.clone(),
                    }),
                    made_on: thread::current().id(),
                }
            })
            .await;
        Produced::Deterministic(Outcome::of(kept))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Runs a section that panics on the kernel, which kills it.
struct Crack;

impl Kind for Crack {
    type Out = i64;
    const ID: KindId = KindId("toy.crack_telling_kernel");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let made = cx
            .exclusive(|_: &mut TellingKernel, _| -> i64 { panic!("the kernel cracked") })
            .await;
        Produced::Deterministic(Outcome::of(made))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core with the telling kernel, and what the kernel and its shapes
/// tell. The only sender goes into the kernel, so the receiver ends once
/// the kernel is torn down and every shape is dropped.
fn telling_core() -> (Core, Receiver<(Told, ThreadId)>) {
    let (mut core, told, heard) = telling_parts();
    core.add_resource(move || (TellingKernel { told, gate: None }, telling_engine()));
    (core, heard)
}

/// The outside engine a telling kernel states.
fn telling_engine() -> OutsideEngine {
    OutsideEngine::new("test.telling_kernel", "1")
}

/// A telling core whose kernel makes its first shape only once the
/// core's `Gatekeeper` is torn down.
fn gated_telling_core() -> (Core, Receiver<(Told, ThreadId)>) {
    let (mut core, told, heard) = telling_parts();
    let (opens, gate) = channel();
    core.add_resource(move || {
        let kernel = TellingKernel {
            told,
            gate: Some(gate),
        };
        (kernel, telling_engine())
    });
    core.add_resource(move || (Gatekeeper { _opens: opens }, OutsideEngine::none()));
    (core, heard)
}

/// A core with the kinds, but no resource yet, and the two ends of where
/// a telling kernel tells.
fn telling_parts() -> (Core, Tell, Receiver<(Told, ThreadId)>) {
    let core = Builder::new()
        .kind::<MakeShape>()
        .and_then(|builder| builder.kind::<Crack>())
        .expect("distinct kinds")
        .build();
    let (told, heard) = channel();
    (core, told, heard)
}

/// Root `name`, the shape numbered `number`.
fn shape_root(name: &str, number: i64) -> (InputKey, Input) {
    toy::root(
        name,
        Declaration::new(MakeShape::ID).bind("number", toy::constant(number)),
    )
}

/// The kept shape a final answer holds.
fn kept(answer: Answer<Erased>) -> Arc<Kept> {
    match answer.downcast::<Kept>() {
        Answer::Final(Outcome::Value(kept)) => kept,
        other => panic!("expected a kept shape, got {other:?}"),
    }
}

/// The kernel's thread is where a shape it made was made, so everything
/// told is told there, in order.
fn on(kernel: ThreadId, told: &[Told]) -> Vec<(Told, ThreadId)> {
    told.iter().map(|what| (*what, kernel)).collect()
}

/// A host keeps a shape, drops the core on that same thread, and only then
/// lets the shape go. Dropping the core does not wait on the shape; the
/// shape is released once, on its kernel's thread, and the kernel is torn
/// down there after it.
#[test]
fn a_shape_a_host_kept_past_its_core_is_released_once_on_its_kernel_s_thread() {
    let (mut core, told) = telling_core();
    let snapshot = core.snapshot([shape_root("shape", 1)]);
    let request = core.evaluate(&snapshot, toy::roots(&["shape"]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let kept: Arc<Kept> = toy::the_value(&events, &request, &toy::at("shape"));
    let kernel = kept.made_on;
    assert_eq!(kept.shape.number, 1);
    assert_ne!(kernel, thread::current().id());

    drop(events);
    drop(core);
    assert_eq!(
        told.try_recv(),
        Err(TryRecvError::Empty),
        "nothing is released or torn down while the host holds the shape"
    );

    drop(kept);
    let told: Vec<_> = told.iter().collect();
    assert_eq!(
        told,
        on(
            kernel,
            &[Told::Released(1), Told::Dropped(1), Told::TornDown]
        )
    );
}

/// The kernel stays while any shape a host kept past the core is held,
/// and each is released on its thread as its holder lets go.
#[test]
fn a_kernel_whose_shapes_a_host_kept_past_its_core_is_torn_down_only_after_the_last_is_released() {
    let (mut core, told) = telling_core();
    let snapshot = core.snapshot([shape_root("one", 1), shape_root("two", 2)]);
    let request = core.evaluate(&snapshot, toy::roots(&["one", "two"]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let one = toy::answer_at(&events, &request, &toy::at("one"));
    let two = toy::answer_at(&events, &request, &toy::at("two"));
    let one = kept(one);
    let two = kept(two);
    let kernel = one.made_on;
    assert_eq!(two.made_on, kernel);

    drop(events);
    drop(core);
    drop(one);
    assert_eq!(told.recv(), Ok((Told::Released(1), kernel)));
    assert_eq!(told.recv(), Ok((Told::Dropped(1), kernel)));
    assert_eq!(
        told.try_recv(),
        Err(TryRecvError::Empty),
        "the kernel stays while shape 2 is held"
    );

    drop(two);
    let told: Vec<_> = told.iter().collect();
    assert_eq!(
        told,
        on(
            kernel,
            &[Told::Released(2), Told::Dropped(2), Told::TornDown]
        )
    );
}

/// A shape a host kept past its core, on a kernel a section killed, is
/// dropped on the kernel's thread without its release running, and what
/// is left of the kernel is torn down there after it.
#[test]
fn a_shape_kept_past_its_core_on_a_dead_kernel_is_dropped_unreleased_on_the_kernel_s_thread() {
    let (mut core, told) = telling_core();
    let snapshot = core.snapshot([
        shape_root("shape", 1),
        toy::root("crack", Declaration::new(Crack::ID)),
    ]);
    let made = core.evaluate(&snapshot, toy::roots(&["shape"]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let kept: Arc<Kept> = toy::the_value(&events, &made, &toy::at("shape"));
    let kernel = kept.made_on;

    let cracked = core.evaluate(&snapshot, toy::roots(&["crack"]), Budget::unlimited());
    core.run();
    let cracking = core.take_events();
    match toy::pending(toy::the_answer(&cracking, &cracked, &toy::at("crack"))) {
        OutsideFailure::SectionPanicked { resource, message } => {
            assert_eq!(resource, type_name::<TellingKernel>());
            assert!(message.contains("the kernel cracked"), "{message}");
        }
        other => panic!("expected a section panic, got {other:?}"),
    }

    drop(events);
    drop(cracking);
    drop(core);
    assert_eq!(
        told.try_recv(),
        Err(TryRecvError::Empty),
        "nothing is dropped or torn down while the host holds the shape"
    );

    drop(kept);
    let told: Vec<_> = told.iter().collect();
    assert_eq!(told, on(kernel, &[Told::Dropped(1), Told::TornDown]));
}

/// A section still running when the core is dropped gives its product to
/// nobody; what the product holds is released, and the kernel torn down,
/// before the drop returns.
///
/// The section makes its shape only once the gatekeeper is torn down,
/// which the core's drop does only after sending every resource its
/// stop, so the product is still on its way when the stops are sent. A
/// drop that took in its untaken reports before sending the stops, not
/// after every resource answered them, would miss the product and not
/// wait for the kernel, which would release the shape on its own thread,
/// unwaited for. The test catches that regression only in some runs,
/// because nothing a host can see orders the detached kernel's late
/// release against the read that follows the drop.
#[test]
fn a_core_dropped_while_a_section_runs_releases_what_the_section_made_before_the_drop_returns() {
    let (mut core, told) = gated_telling_core();
    let snapshot = core.snapshot([shape_root("shape", 1)]);
    let _request = core.evaluate(&snapshot, toy::roots(&["shape"]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));

    drop(core);
    let told: Vec<_> = told.try_iter().collect();
    let (what, threads): (Vec<Told>, Vec<ThreadId>) = told.into_iter().unzip();
    assert_eq!(
        what,
        [Told::Released(1), Told::Dropped(1), Told::TornDown],
        "released and torn down before the drop returned"
    );
    let kernel = threads[0];
    assert!(
        threads.iter().all(|thread| *thread == kernel),
        "{threads:?}"
    );
    assert_ne!(kernel, thread::current().id());
}

/// With nothing held, dropping the core waits for the kernel's thread, so
/// the shape is released and dropped and the kernel torn down, all on that
/// thread, before the drop returns (contract 5.5). This is O11's
/// per-resource test, here for the telling kernel.
#[test]
fn a_core_dropped_once_its_host_let_go_of_every_answer_releases_and_tears_down_its_kernel_before_the_drop_returns()
 {
    let (mut core, told) = telling_core();
    let snapshot = core.snapshot([shape_root("shape", 1)]);
    let request = core.evaluate(&snapshot, toy::roots(&["shape"]), Budget::unlimited());
    core.drain();
    let events = core.take_events();
    let kernel = toy::the_value::<Kept>(&events, &request, &toy::at("shape")).made_on;
    assert_ne!(kernel, thread::current().id());

    drop(events);
    drop(core);
    let heard: Vec<_> = told.try_iter().collect();
    assert_eq!(
        heard,
        on(
            kernel,
            &[Told::Released(1), Told::Dropped(1), Told::TornDown]
        )
    );
    assert_eq!(
        told.try_recv(),
        Err(TryRecvError::Disconnected),
        "the kernel and every shape are gone"
    );
}

/// A store taken from the core holds the shape, so the kernel stays on its
/// thread past the core until the store goes; then the shape is released
/// there and the kernel torn down after it. This pins contract 5.5's
/// "unless a store taken from the core still holds its things".
#[test]
fn a_shape_in_a_store_taken_from_its_core_is_released_on_its_kernel_s_thread_when_the_store_goes() {
    let (mut core, told) = telling_core();
    let snapshot = core.snapshot([shape_root("shape", 1)]);
    let request = core.evaluate(&snapshot, toy::roots(&["shape"]), Budget::unlimited());
    core.drain();
    let events = core.take_events();
    let kernel = toy::the_value::<Kept>(&events, &request, &toy::at("shape")).made_on;
    assert_ne!(kernel, thread::current().id());

    drop(events);
    let store = core.into_store();
    assert_eq!(
        told.try_recv(),
        Err(TryRecvError::Empty),
        "the store holds the shape, so the kernel stays"
    );

    drop(store);
    let heard: Vec<_> = told.iter().collect();
    assert_eq!(
        heard,
        on(
            kernel,
            &[Told::Released(1), Told::Dropped(1), Told::TornDown]
        )
    );
}
