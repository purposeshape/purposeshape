//! The count of resources still waiting on their threads after their core
//! is gone (contract 5.5). The count is process-wide, so this test has a
//! process of its own: the eval_core binary's tests run at once in one
//! process and would move the count under one another. It waits only on
//! what the kernel tells, never on a clock (PRD docs/prds/evaluation-core.md
//! 12.1 rule 8).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Demand, Event, Held, Input, InputKey, Kind,
    KindId, Outcome, OutsideEngine, Path, Produced, Release, Root, Value,
    resources_waiting_past_their_core,
};

/// A resource that tells when it is torn down.
struct Kernel {
    torn_down: Sender<()>,
}

impl Drop for Kernel {
    fn drop(&mut self) {
        let _ = self.torn_down.send(());
    }
}

/// A thing held in the kernel.
struct Shape;

impl Release<Kernel> for Shape {
    fn release(self, _: &mut Kernel) {}
}

/// Makes a shape in the kernel.
struct MakeShape;

impl Kind for MakeShape {
    type Out = Held<Kernel, Shape>;
    const ID: KindId = KindId("waiting.make_shape");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Held<Kernel, Shape>> {
        let held = cx
            .exclusive(|_: &mut Kernel, section| section.hold(Shape))
            .await;
        Produced::Deterministic(Outcome::of(held))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A resource that keeps the things it makes, which O11 forbids.
#[derive(Default)]
struct Hoarder {
    kept: Vec<Held<Hoarder, Token>>,
}

/// A thing held in the hoarder.
struct Token;

impl Release<Hoarder> for Token {
    fn release(self, _: &mut Hoarder) {}
}

/// Makes a token in the hoarder, which keeps it.
struct Hoard;

impl Kind for Hoard {
    type Out = ();
    const ID: KindId = KindId("waiting.hoard");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<()> {
        cx.exclusive(|hoarder: &mut Hoarder, section| hoarder.kept.push(section.hold(Token)))
            .await;
        Produced::Deterministic(Outcome::of(()))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core with both kinds and no resource yet.
fn core_with_kinds() -> Core {
    Builder::new()
        .kind::<MakeShape>()
        .and_then(|builder| builder.kind::<Hoard>())
        .expect("distinct kinds")
        .build()
}

/// Root `name`, a node of `kind` with no bindings.
fn root(name: &str, kind: KindId) -> (InputKey, Input) {
    let declaration = Declaration::new(kind);
    let content = declaration.content();
    (InputKey::root(name), Input::of(declaration, content))
}

/// Evaluates root `name`, of `kind`, until nothing is left to run, and
/// gives what the core told.
fn evaluated(core: &mut Core, name: &str, kind: KindId) -> Vec<Event> {
    let snapshot = core.snapshot([root(name, kind)]);
    let at = Path::root(Root::named(name));
    let _request = core.evaluate(&snapshot, Demand::of([at]), Budget::unlimited());
    core.drain();
    core.take_events()
}

/// The final value of type `T` answered for root `name`.
fn the_value<T: Value>(events: &[Event], name: &str) -> Arc<T> {
    let at = Path::root(Root::named(name));
    let mut values = events.iter().filter_map(|event| match event {
        Event::Answered { path, answer, .. } if *path == at => {
            match answer.clone().downcast::<T>() {
                Answer::Final(Outcome::Value(value)) => Some(value),
                _ => None,
            }
        }
        _ => None,
    });
    let value = values.next().expect("a final value at the root");
    assert!(values.next().is_none(), "one final value at the root");
    value
}

/// A core with a kernel, and the end the kernel tells its teardown on.
fn kernel_core() -> (Core, Receiver<()>) {
    let mut core = core_with_kinds();
    let (torn_down, heard) = channel();
    core.add_resource(move || (Kernel { torn_down }, OutsideEngine::new("test.kernel", "1")));
    (core, heard)
}

#[test]
fn resources_waiting_past_their_core_are_those_whose_things_are_still_held() {
    let (mut core, torn_down) = kernel_core();
    let events = evaluated(&mut core, "shape", MakeShape::ID);
    drop(events);
    drop(core);
    assert_eq!(
        resources_waiting_past_their_core(),
        0,
        "with nothing held, the core's drop waited for its kernel"
    );
    assert_eq!(torn_down.try_recv(), Ok(()), "the kernel is torn down");

    let (mut core, torn_down) = kernel_core();
    let events = evaluated(&mut core, "shape", MakeShape::ID);
    let shape = the_value::<Held<Kernel, Shape>>(&events, "shape");
    drop(events);
    drop(core);
    assert_eq!(
        resources_waiting_past_their_core(),
        1,
        "the host keeps a shape past its core, so the kernel waits"
    );
    assert_eq!(torn_down.try_recv(), Err(TryRecvError::Empty));
    drop(shape);
    torn_down
        .recv()
        .expect("the kernel is torn down once its shape is released");
    assert_eq!(
        resources_waiting_past_their_core(),
        0,
        "the count falls before the kernel is dropped on its thread"
    );

    let mut core = core_with_kinds();
    core.add_resource(|| (Hoarder::default(), OutsideEngine::none()));
    let events = evaluated(&mut core, "hoard", Hoard::ID);
    drop(events);
    drop(core);
    assert_eq!(
        resources_waiting_past_their_core(),
        1,
        "the hoarder keeps a thing of its own making, a breach of O11, so it is never let go: \
         its thread and the hoarder stay until the process exits"
    );
}
