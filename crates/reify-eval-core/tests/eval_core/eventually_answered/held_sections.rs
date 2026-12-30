//! Two resources whose sections wait until the test lets them finish, and
//! the kinds that run a section on one. The test knows which resource has a
//! section in flight from a ledger the bodies write as they ask, on the
//! thread that drives the core, so nothing here turns on a thread's timing.

use std::any::type_name;
use std::panic::resume_unwind;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use reify_eval_core::{
    Binding, Core, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Outcome, OutsideEngine,
    OutsideFailure, Produced, Ref,
};

use crate::toy::{self, Contented, Got};

/// The input the sectioned kind finds its ledger at.
const LEDGER: &str = "the ledger of sections";

/// A section asked for, told apart from every other of its core.
type Serial = u64;

/// The sections asked for and not yet let through, each with the number of
/// its resource, in the order they were asked for.
#[derive(Default)]
struct Ledger {
    asked: Serial,
    in_flight: Vec<(Serial, usize)>,
}

/// The ledger as the bodies and the test share it.
#[derive(Clone, Default)]
struct SharedLedger(Arc<Mutex<Ledger>>);

impl SharedLedger {
    fn lock(&self) -> MutexGuard<'_, Ledger> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that a body is about to ask for a section on `resource`.
    fn asking(&self, resource: usize) -> Asked {
        let mut ledger = self.lock();
        ledger.asked += 1;
        let serial = ledger.asked;
        ledger.in_flight.push((serial, resource));
        Asked {
            ledger: self.clone(),
            serial,
            begun: false,
        }
    }
}

/// What a section carries to its thread. The core may drop a run as it asks
/// for a section, which then never starts: dropped unbegun, as the core
/// drops it there and then, this takes the section out of the ledger.
struct Asked {
    ledger: SharedLedger,
    serial: Serial,
    begun: bool,
}

impl Asked {
    fn begin(mut self) {
        self.begun = true;
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        if !self.begun {
            let mut ledger = self.ledger.lock();
            ledger
                .in_flight
                .retain(|(serial, _)| *serial != self.serial);
        }
    }
}

/// The resource numbered `N`. Each section on it tells the test that it has
/// begun and waits to be let through. With the test's ends gone, as once a
/// run has failed, it waits for nothing.
struct Holding<const N: usize> {
    begun: Sender<()>,
    let_through: Receiver<()>,
}

/// The test's ends of one resource.
struct Gate {
    begun: Receiver<()>,
    let_through: Sender<()>,
}

/// The resources of one core, as the test holds them.
pub struct HeldSections {
    ledger: SharedLedger,
    gates: [Gate; 2],
    delivered: u64,
}

impl HeldSections {
    /// Adds both resources to `core`, every section on them held.
    pub fn add_to(core: &mut Core) -> Self {
        Self {
            ledger: SharedLedger::default(),
            gates: [add::<0>(core), add::<1>(core)],
            delivered: 0,
        }
    }

    /// The input a snapshot whose nodes run sections needs.
    pub fn input(&self) -> (InputKey, Input) {
        let ledger = Input::of(self.ledger.clone(), Hash128::of_bytes(LEDGER.as_bytes()));
        (InputKey::named(LEDGER), ledger)
    }

    /// # Panics
    ///
    /// If the ledger disagrees with `core`, which says it has `running`
    /// sections in flight, on how many have started or are in flight: the
    /// core then forgot a section, or counts one that never began.
    pub fn assert_in_step_with(&self, core: &Core, running: usize) {
        let ledger = self.ledger.lock();
        let noted = ledger.in_flight.len();
        let started = self.delivered + noted as u64;
        assert_eq!(
            (noted, started),
            (running, core.counters().sections()),
            "the sections in flight and the sections started, as the bodies noted them and as \
             the core counts them"
        );
    }

    /// Each resource with a section in flight, the one whose section
    /// started first first.
    pub fn in_flight(&self) -> Vec<usize> {
        let ledger = self.ledger.lock();
        let mut resources = Vec::new();
        for (_, resource) in &ledger.in_flight {
            if !resources.contains(resource) {
                resources.push(*resource);
            }
        }
        resources
    }

    /// Lets the section that `resource` runs finish, waiting until it has
    /// begun.
    pub fn let_one_through(&mut self, resource: usize) {
        let mut ledger = self.ledger.lock();
        let first = ledger.in_flight.iter().position(|(_, on)| *on == resource);
        ledger
            .in_flight
            .remove(first.expect("a resource with a section in flight"));
        drop(ledger);
        self.delivered += 1;
        let gate = &self.gates[resource];
        gate.begun.recv().expect("the resource's thread lives");
        gate.let_through.send(()).expect("the section waits");
    }
}

fn add<const N: usize>(core: &mut Core) -> Gate {
    let (begun, hears_begun) = channel();
    let (lets_through, let_through) = channel();
    core.add_resource(move || {
        let holding = Holding::<N> { begun, let_through };
        (holding, OutsideEngine::none())
    });
    Gate {
        begun: hears_begun,
        let_through: lets_through,
    }
}

/// Gives back the i64 at "of" from a section on resource `N`; absent and a
/// failure there it answers without one.
pub struct Sectioned<const N: usize>;

impl<const N: usize> Sectioned<N> {
    pub fn of(of: Binding) -> Declaration {
        Declaration::new(Self::ID)
            .bind("of", of)
            .bind("ledger", toy::input(LEDGER))
    }

    /// The kind as the callee of a call, which binds what it gives its
    /// child at "of".
    pub fn callee() -> Declaration {
        Declaration::new(Self::ID).bind("ledger", toy::input(LEDGER))
    }
}

/// The ledger the sectioned kind's body writes in.
async fn ledger(cx: &Cx) -> SharedLedger {
    match cx.read::<SharedLedger>(&Ref::binding("ledger")).await {
        Outcome::Value(ledger) => (*ledger).clone(),
        _ => panic!("the snapshot holds the ledger"),
    }
}

/// Runs `work` in a section on resource `N`, once the test lets the section
/// through.
async fn in_a_held_section<const N: usize>(
    cx: &Cx,
    work: impl FnOnce() -> i64 + Send + 'static,
) -> i64 {
    let asked = ledger(cx).await.asking(N);
    let section = move |holding: &mut Holding<N>, _: &_| {
        asked.begin();
        let _ = holding.begun.send(());
        let _ = holding.let_through.recv();
        work()
    };
    cx.exclusive(section).await
}

impl<const N: usize> Kind for Sectioned<N> {
    type Out = i64;
    const ID: KindId = KindId(["test.sectioned.0", "test.sectioned.1"][N]);
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let value = match toy::read_int(cx, "of").await {
            Ok(Some(value)) => value,
            without_one => return toy::produced_int(without_one),
        };
        toy::produced_int(Ok(Some(in_a_held_section::<N>(cx, move || value).await)))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Gives the hundreds of the i64 at "of" from a section on resource 0, so
/// that an edit can change what it reads and leave what it answers as it
/// was; absent and a failure there it answers without one.
pub struct Hundreds;

impl Hundreds {
    pub fn of(of: Binding) -> Declaration {
        Declaration::new(Self::ID)
            .bind("of", of)
            .bind("ledger", toy::input(LEDGER))
    }
}

impl Kind for Hundreds {
    type Out = i64;
    const ID: KindId = KindId("test.hundreds");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let value = match toy::read_int(cx, "of").await {
            Ok(Some(value)) => value,
            without_one => return toy::produced_int(without_one),
        };
        let hundreds = in_a_held_section::<0>(cx, move || value / 100).await;
        toy::produced_int(Ok(Some(hundreds)))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "of" and then the bool at "panics", and answers the
/// first where the second does not hold. Where it holds, runs a section on
/// resource 1 that panics, which leaves its node without an answer for a
/// failure outside the inputs and the resource dead. In a family that has
/// one, no other node runs a section there, and no walk ends a request part
/// way: a section asked for behind the one that panics never begins, and
/// the test would wait for it.
pub struct PanicsInItsSection;

const ITS_PANIC: &str = "the section of a node that always panics";

impl PanicsInItsSection {
    pub fn of(of: Binding, panics: Binding) -> Declaration {
        Declaration::new(Self::ID)
            .bind("of", of)
            .bind("panics", panics)
            .bind("ledger", toy::input(LEDGER))
    }

    /// What a request is told at a path that a section of the kind leaves
    /// pending.
    pub fn leaves_pending() -> Got {
        Got::Pending(OutsideFailure::SectionPanicked {
            resource: type_name::<Holding<1>>(),
            message: String::from(ITS_PANIC),
        })
    }
}

impl Kind for PanicsInItsSection {
    type Out = i64;
    const ID: KindId = KindId("test.panics_in_its_section");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let value = match toy::read_int(cx, "of").await {
            Ok(Some(value)) => value,
            without_one => return toy::produced_int(without_one),
        };
        match cx.read::<bool>(&Ref::binding("panics")).await {
            Outcome::Value(panics) if *panics => {}
            _ => return toy::produced_int(Ok(Some(value))),
        }
        let panics = || resume_unwind(Box::new(ITS_PANIC));
        toy::produced_int(Ok(Some(in_a_held_section::<1>(cx, panics).await)))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}
