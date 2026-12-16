//! A record of what happens to the things one world's resources make: an
//! append-only list of events, each with the thread it happened on, whose
//! place in the list is its place in the order. The record keeps the
//! resources' own state under its one lock, so a change of that state and
//! the event that notes it are one step of the order. A thing made is
//! handed out `Witnessed`, so the drop of its last owner notes "let go".

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use reify_eval_core::{Held, Release};

/// A thing a resource made, by the number its world gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Thing(pub u32);

impl fmt::Display for Thing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "thing {}", self.0)
    }
}

/// What happened, to a thing or to a resource. A resource is named by its
/// home, the thread it was made on; a thing made has a `side` if it has a
/// size, as a box has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    Made { thing: Thing, side: Option<i64> },
    LetGo { thing: Thing },
    Released { thing: Thing },
    Used { thing: Thing },
    TornDown { home: ThreadId },
    Died { home: ThreadId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub happened: Happened,
    pub on: ThreadId,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.happened {
            Happened::Made { thing, side: None } => write!(f, "{thing} made"),
            Happened::Made {
                thing,
                side: Some(side),
            } => write!(f, "{thing} made, side {side}"),
            Happened::LetGo { thing } => write!(f, "{thing} let go"),
            Happened::Released { thing } => write!(f, "{thing} released"),
            Happened::Used { thing } => write!(f, "{thing} used"),
            Happened::TornDown { home } => write!(f, "the resource of {home:?} torn down"),
            Happened::Died { home } => write!(f, "the resource of {home:?} died"),
        }?;
        write!(f, ", on {:?}", self.on)
    }
}

/// Where an event is in the order, and the thread it happened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub at: usize,
    pub on: ThreadId,
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "on {:?} at event {}", self.on, self.at)
    }
}

/// The record of one world, with the state `S` its resources keep under
/// the record's lock. Clones share it.
pub struct Record<S> {
    shared: Arc<Shared<S>>,
}

struct Shared<S> {
    inside: Mutex<Inside<S>>,
    changed: Condvar,
}

struct Inside<S> {
    events: Vec<Event>,
    state: S,
}

impl<S> Clone for Record<S> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<S: Default> Default for Record<S> {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                inside: Mutex::new(Inside {
                    events: Vec::new(),
                    state: S::default(),
                }),
                changed: Condvar::new(),
            }),
        }
    }
}

impl<S> Record<S> {
    /// The resources' state, locked, through which they note what they do.
    pub fn lock(&self) -> Locked<'_, S> {
        Locked {
            inside: self.shared.lock(),
            shared: &self.shared,
        }
    }

    pub fn reading(&self) -> Reading {
        Reading::of(&self.shared.lock().events)
    }

    /// Blocks until a reading satisfies `done`, and returns that reading.
    pub fn wait_until(&self, done: impl Fn(&Reading) -> bool) -> Reading {
        let inside = self
            .shared
            .changed
            .wait_while(self.shared.lock(), |inside| {
                !done(&Reading::of(&inside.events))
            })
            .unwrap_or_else(PoisonError::into_inner);
        Reading::of(&inside.events)
    }
}

impl<S> Shared<S> {
    /// The lock, whether or not a holder panicked: no code panics while it
    /// holds it, and the record must outlive a test that does.
    fn lock(&self) -> MutexGuard<'_, Inside<S>> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn append(&self, events: &mut Vec<Event>, happened: Happened) {
        events.push(Event {
            happened,
            on: thread::current().id(),
        });
        self.changed.notify_all();
    }
}

/// The record locked: the resources' state, and the notes of what they do
/// to it, made on the calling thread.
pub struct Locked<'r, S> {
    inside: MutexGuard<'r, Inside<S>>,
    shared: &'r Arc<Shared<S>>,
}

impl<S: Send + 'static> Locked<'_, S> {
    /// Notes `thing` made, and hands out `held` witnessed, so that its last
    /// owner's drop notes it let go.
    pub fn note_made<R: 'static, P: Release<R>>(
        &mut self,
        thing: Thing,
        side: Option<i64>,
        held: Held<R, P>,
    ) -> Witnessed<R, P> {
        self.note(Happened::Made { thing, side });
        let record: Arc<dyn Witnessing> = Arc::clone(self.shared) as Arc<dyn Witnessing>;
        Witnessed {
            _witness: Witness { thing, record },
            held,
        }
    }
}

impl<S> Locked<'_, S> {
    pub fn note_released(&mut self, thing: Thing) {
        self.note(Happened::Released { thing });
    }

    pub fn note_used(&mut self, thing: Thing) {
        self.note(Happened::Used { thing });
    }

    pub fn note_torn_down(&mut self, home: ThreadId) {
        self.note(Happened::TornDown { home });
    }

    pub fn note_died(&mut self, home: ThreadId) {
        self.note(Happened::Died { home });
    }

    fn note(&mut self, happened: Happened) {
        self.shared.append(&mut self.inside.events, happened);
    }
}

impl<S> Deref for Locked<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.inside.state
    }
}

impl<S> DerefMut for Locked<'_, S> {
    fn deref_mut(&mut self) -> &mut S {
        &mut self.inside.state
    }
}

/// A held thing with the witness that notes it let go. The witness comes
/// first, so it is dropped first: "let go" is noted, on the dropping
/// thread, before the `Held` sends the release.
pub struct Witnessed<R: 'static, P: Release<R>> {
    _witness: Witness,
    held: Held<R, P>,
}

/// Reads through the `Held`, so the core's reach check runs on every read.
impl<R: 'static, P: Release<R>> Deref for Witnessed<R, P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.held
    }
}

impl<R: 'static, P: Release<R> + fmt::Debug> fmt::Debug for Witnessed<R, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.held, f)
    }
}

struct Witness {
    thing: Thing,
    record: Arc<dyn Witnessing>,
}

impl Drop for Witness {
    fn drop(&mut self) {
        self.record.let_go(self.thing);
    }
}

/// A record whose state type the witness does not name.
trait Witnessing: Send + Sync {
    fn let_go(&self, thing: Thing);
}

impl<S: Send> Witnessing for Shared<S> {
    fn let_go(&self, thing: Thing) {
        let mut inside = self.lock();
        self.append(&mut inside.events, Happened::LetGo { thing });
    }
}

/// The record at one instant: a copy of its events, which keeps nothing
/// alive.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    events: Vec<Event>,
}

impl FromIterator<Event> for Reading {
    fn from_iter<I: IntoIterator<Item = Event>>(events: I) -> Self {
        Self {
            events: events.into_iter().collect(),
        }
    }
}

/// What happened to one thing, in order. A world numbers each thing once
/// and a witness is dropped once, so `made` and `let_go` are the first of
/// their kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Life {
    pub thing: Thing,
    pub made: Option<Moment>,
    pub side: Option<i64>,
    pub let_go: Option<Moment>,
    pub released: Vec<Moment>,
    pub used: Vec<Moment>,
}

impl Life {
    fn of(thing: Thing) -> Self {
        Self {
            thing,
            made: None,
            side: None,
            let_go: None,
            released: Vec::new(),
            used: Vec::new(),
        }
    }

    fn add(&mut self, happened: Happened, moment: Moment) {
        match happened {
            Happened::Made { side, .. } if self.made.is_none() => {
                self.made = Some(moment);
                self.side = side;
            }
            Happened::LetGo { .. } if self.let_go.is_none() => self.let_go = Some(moment),
            Happened::Released { .. } => self.released.push(moment),
            Happened::Used { .. } => self.used.push(moment),
            _ => {}
        }
    }

    /// Made, and not let go.
    pub fn held(&self) -> bool {
        self.made.is_some() && self.let_go.is_none()
    }

    /// Made, and never released.
    pub fn unreleased(&self) -> bool {
        self.made.is_some() && self.released.is_empty()
    }
}

/// What happened to one resource, by its home.
#[derive(Clone, Debug, PartialEq)]
pub struct ResourceLife {
    pub home: ThreadId,
    pub died: Option<Moment>,
    pub torn_down: Option<Moment>,
}

impl Reading {
    fn of(events: &[Event]) -> Self {
        Self {
            events: events.to_vec(),
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The life of every thing an event names, by number.
    pub fn lives(&self) -> Vec<Life> {
        let mut lives: Vec<Life> = Vec::new();
        for (at, event) in self.events.iter().enumerate() {
            let moment = Moment { at, on: event.on };
            let thing = match event.happened {
                Happened::Made { thing, .. }
                | Happened::LetGo { thing }
                | Happened::Released { thing }
                | Happened::Used { thing } => thing,
                Happened::TornDown { .. } | Happened::Died { .. } => continue,
            };
            let index = match lives.binary_search_by_key(&thing, |life| life.thing) {
                Ok(index) => index,
                Err(index) => {
                    lives.insert(index, Life::of(thing));
                    index
                }
            };
            lives[index].add(event.happened, moment);
        }
        lives
    }

    /// The things made and not let go.
    pub fn held(&self) -> Vec<Thing> {
        self.things_where(Life::held)
    }

    /// The things made and not released.
    pub fn unreleased(&self) -> Vec<Thing> {
        self.things_where(Life::unreleased)
    }

    /// Every resource an event names as a thing's maker or by its home, in
    /// the order of its first event.
    pub fn resources(&self) -> Vec<ResourceLife> {
        let mut resources: Vec<ResourceLife> = Vec::new();
        for (at, event) in self.events.iter().enumerate() {
            let moment = Moment { at, on: event.on };
            let home = match event.happened {
                Happened::Made { .. } => event.on,
                Happened::TornDown { home } | Happened::Died { home } => home,
                _ => continue,
            };
            let index = match resources.iter().position(|resource| resource.home == home) {
                Some(index) => index,
                None => {
                    resources.push(ResourceLife {
                        home,
                        died: None,
                        torn_down: None,
                    });
                    resources.len() - 1
                }
            };
            let resource = &mut resources[index];
            match event.happened {
                Happened::Died { .. } => resource.died = resource.died.or(Some(moment)),
                Happened::TornDown { .. } => {
                    resource.torn_down = resource.torn_down.or(Some(moment));
                }
                _ => {}
            }
        }
        resources
    }

    /// Whether every resource whose home is among `homes` is torn down.
    pub fn torn_down(&self, homes: &[ThreadId]) -> bool {
        let resources = self.resources();
        homes.iter().all(|home| {
            resources
                .iter()
                .any(|resource| resource.home == *home && resource.torn_down.is_some())
        })
    }

    fn things_where(&self, keep: fn(&Life) -> bool) -> Vec<Thing> {
        self.lives()
            .into_iter()
            .filter(keep)
            .map(|life| life.thing)
            .collect()
    }
}

/// One event a line, with its place in the order.
impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, event) in self.events.iter().enumerate() {
            writeln!(f, "{at:>3}. {event}")?;
        }
        Ok(())
    }
}

#[test]
fn a_record_is_read_and_noted_after_a_holder_of_its_lock_panicked() {
    let record = Record::<()>::default();
    let panicking = record.clone();
    let panicked = thread::spawn(move || {
        let _locked = panicking.lock();
        panic!("a holder of the record's lock panics");
    })
    .join();
    assert!(panicked.is_err());

    record.lock().note_used(Thing(1));

    let here = thread::current().id();
    let used = Event {
        happened: Happened::Used { thing: Thing(1) },
        on: here,
    };
    assert_eq!(record.reading(), Reading::from_iter([used]));
}

#[test]
fn a_wait_returns_once_a_reading_satisfies_it() {
    let record = Record::<()>::default();
    let noting = record.clone();
    let noter = thread::spawn(move || {
        noting.lock().note_used(Thing(1));
        noting.lock().note_used(Thing(2));
        thread::current().id()
    });

    let reading = record.wait_until(|reading| reading.events().len() == 2);

    let on = noter.join().expect("the noter does not panic");
    let used = |thing| Event {
        happened: Happened::Used { thing },
        on,
    };
    assert_eq!(
        reading,
        Reading::from_iter([used(Thing(1)), used(Thing(2))])
    );
}
