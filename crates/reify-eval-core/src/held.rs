//! Things that live inside a resource, and how they get back to it: when
//! the last holder drops one, anywhere, it is released on the resource's
//! own thread. That holds after the resource's core is gone too: the
//! thread serves on until every thing it made is released, and only then
//! tears its resource down, so a late release still runs there, once.

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

use crate::job::{Job, ReleaseRun};
use crate::reach::ResourceMark;

/// How a thing that lives inside resource `R` is given back to it.
pub trait Release<R>: Send + 'static {
    fn release(self, resource: &mut R);
}

/// The things one resource thread made. `held` counts those no holder has
/// let go of yet; the core reads it when it is dropped, to tell whether a
/// holder outside it keeps the thread serving. `unreleased` counts those
/// whose release the thread has not yet run or, its resource dead,
/// dropped; the thread reads it to tell when it may end. A thing is made
/// only in a section, on the thread, and released only there, so only the
/// thread changes `unreleased`.
#[derive(Default)]
pub(crate) struct ThingsMade {
    held: AtomicUsize,
    unreleased: AtomicUsize,
}

impl ThingsMade {
    fn held_one(&self) {
        self.held.fetch_add(1, Ordering::SeqCst);
        self.unreleased.fetch_add(1, Ordering::SeqCst);
    }

    fn let_go(&self) {
        let held = self.held.fetch_sub(1, Ordering::SeqCst);
        debug_assert!(
            held > 0,
            "a thing let go of is one Held::new counted held, and only its Held lets go, once"
        );
    }

    /// The thread has run, or dropped, one thing's release.
    pub fn released_one(&self) {
        let unreleased = self.unreleased.fetch_sub(1, Ordering::SeqCst);
        debug_assert!(
            unreleased > 0,
            "a release the thread ran or dropped is for a thing Held::new counted unreleased, \
             and each thing sends its release once"
        );
    }

    pub fn any_held(&self) -> bool {
        self.held.load(Ordering::SeqCst) > 0
    }

    pub fn all_released(&self) -> bool {
        self.unreleased.load(Ordering::SeqCst) == 0
    }
}

/// The thread a held thing goes back to. A release is counted pending when
/// it is sent, and the core counts it done when the thread reports it, so
/// a count above zero always has a report on its way. The thread serves
/// on past its core while anything it made is unreleased, so a thing whose
/// last holder lets go after the core is gone still goes back there.
#[derive(Clone)]
pub(crate) struct ReleaseHome {
    jobs: Sender<Job>,
    pending: Arc<AtomicUsize>,
    made: Arc<ThingsMade>,
}

impl ReleaseHome {
    pub fn new(jobs: Sender<Job>, pending: Arc<AtomicUsize>, made: Arc<ThingsMade>) -> Self {
        Self {
            jobs,
            pending,
            made,
        }
    }

    /// Queues `release`, and only then lets the thing go, so that once
    /// nothing the thread made is held, every release is already queued.
    fn send(&self, release: ReleaseRun) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        if self.jobs.send(Job::Release(release)).is_err() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
        self.made.let_go();
    }
}

/// A thing that lives inside resource `R`. It names the core and the reach
/// of the resource that made it (`ResourceReach`): a section that reads it
/// on a resource of type `R` outside that reach panics, naming both cores.
/// Only a read through the `Held` inside a section is checked, so a kind
/// reads the thing through it there, not through a copy taken outside
/// (contract 5.5).
pub struct Held<R: 'static, P: Release<R>> {
    thing: Option<P>,
    home: ReleaseHome,
    made_in: ResourceMark,
    resource: PhantomData<fn(&mut R)>,
}

impl<R: 'static, P: Release<R>> Held<R, P> {
    pub(crate) fn new(thing: P, home: ReleaseHome, made_in: ResourceMark) -> Self {
        home.made.held_one();
        Self {
            thing: Some(thing),
            home,
            made_in,
            resource: PhantomData,
        }
    }
}

impl<R: 'static, P: Release<R>> Deref for Held<R, P> {
    type Target = P;

    fn deref(&self) -> &P {
        self.made_in.refuse_unreached::<R>();
        self.thing
            .as_ref()
            .expect("a held thing is taken only when it is dropped")
    }
}

impl<R: 'static, P: Release<R>> Drop for Held<R, P> {
    fn drop(&mut self) {
        let Some(thing) = self.thing.take() else {
            return;
        };
        self.home.send(Box::new(move |resource: &mut dyn Any| {
            let resource = resource.downcast_mut::<R>();
            thing.release(resource.expect("a resource thread holds the type it was added under"));
        }));
    }
}

impl<R: 'static, P: Release<R> + fmt::Debug> fmt::Debug for Held<R, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Held").field(&**self).finish()
    }
}

impl<R: 'static, P: Release<R> + PartialEq> PartialEq for Held<R, P> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
