//! Every exclusive resource, each alone on a thread of its own that runs
//! one job at a time, and the one channel their reports come back on.

use std::any::{TypeId, type_name};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use crate::cancel::Cancel;
use crate::core_id::CoreId;
use crate::engine::{Engines, OutsideEngine};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::failure::{ResourceDeath, panic_message};
use crate::held::{ReleaseHome, ThingsMade};
use crate::job::{Job, Report, SectionFault, SectionRun};
use crate::mailbox::SectionJob;
use crate::past_core::WaitingPastCore;
use crate::reach::{ResourceMark, ResourceReach};
use crate::section::SectionParts;
use crate::wake::WakeHandle;

struct ResourceThread {
    jobs: Sender<Job>,
    thread: JoinHandle<()>,
    mark: ResourceMark,
    made: Arc<ThingsMade>,
}

impl ResourceThread {
    /// After `Stop`: waits for the thread to end if nothing it made is
    /// still held, since every release is then queued. Otherwise a holder
    /// outside the core keeps a thing, perhaps on this very thread, so the
    /// thread runs on detached, to end after the last release.
    fn join_unless_held(self) {
        if !self.made.any_held() {
            let _ = self.thread.join();
        }
    }
}

/// Why a section could not be queued.
pub(crate) enum Unstarted {
    NoResource,
    Dead(ResourceDeath),
}

pub(crate) struct Resources {
    core: CoreId,
    threads: BTreeMap<TypeId, ResourceThread>,
    dead: BTreeMap<TypeId, ResourceDeath>,
    /// The outside engine each resource made states, by its type.
    engines: Engines,
    reports_in: Sender<Report>,
    reports: Receiver<Report>,
    pending_releases: Arc<AtomicUsize>,
    /// Whether a wake is owed to the host's next `wait`, shared with every
    /// handle given out.
    wake_owed: Arc<AtomicBool>,
    serial: u64,
}

impl Resources {
    pub fn new(core: CoreId) -> Self {
        let (reports_in, reports) = channel();
        Self {
            core,
            threads: BTreeMap::new(),
            dead: BTreeMap::new(),
            engines: Engines::default(),
            reports_in,
            reports,
            pending_releases: Arc::default(),
            wake_owed: Arc::default(),
            serial: 0,
        }
    }

    /// Starts resource `R`'s thread, which makes it, so `R` need not be
    /// `Send`. One thread serves `R` for the core's whole life, and on past
    /// it until every thing made in `R` is released, so whatever a section
    /// made in `R` goes back to the thread that made it. The
    /// thread is marked with this core and `reach`, and so is each thing a
    /// section holds in `R`, so that a held thing read on a resource of
    /// type `R` outside `reach` is refused there. The thread is named with
    /// its core and `R`'s type name. `make` returns the resource with the
    /// outside engine it states; this returns once `make` has, keeping that
    /// engine. A make that panics leaves the resource dead, stating none.
    ///
    /// # Panics
    ///
    /// If the core already has a resource of type `R`.
    pub fn add<R: 'static>(
        &mut self,
        reach: &ResourceReach,
        make: impl FnOnce() -> (R, OutsideEngine) + Send + 'static,
    ) {
        let Entry::Vacant(slot) = self.threads.entry(TypeId::of::<R>()) else {
            panic!(
                "the core already has a resource of type {}",
                type_name::<R>()
            );
        };
        let (jobs, queued) = channel();
        let (stated, engine) = channel();
        let reports = self.reports_in.clone();
        let mark = ResourceMark::new(self.core, *reach);
        let made = Arc::<ThingsMade>::default();
        let thread = thread::Builder::new()
            .name(format!("{} {}", self.core, type_name::<R>()))
            .spawn({
                let made = Arc::clone(&made);
                move || serve(mark, make, stated, queued, reports, &made)
            })
            .expect("failed to spawn thread");
        slot.insert(ResourceThread {
            jobs,
            thread,
            mark,
            made,
        });
        if let Ok(Some(engine)) = engine.recv() {
            self.engines.insert(TypeId::of::<R>(), engine);
        }
    }

    /// The outside engine each resource made states.
    pub fn engines(&self) -> &Engines {
        &self.engines
    }

    /// Queues a section on its resource's thread.
    pub fn start(
        &mut self,
        resource: TypeId,
        cancel: Cancel,
        job: SectionJob,
    ) -> Result<u64, Unstarted> {
        if let Some(death) = self.dead.get(&resource) {
            return Err(Unstarted::Dead(death.clone()));
        }
        let thread = self.threads.get(&resource).ok_or(Unstarted::NoResource)?;
        self.serial += 1;
        let serial = self.serial;
        let parts = SectionParts {
            serial,
            cancel,
            reports: self.reports_in.clone(),
            home: ReleaseHome::new(
                thread.jobs.clone(),
                Arc::clone(&self.pending_releases),
                Arc::clone(&thread.made),
            ),
            made_in: thread.mark,
        };
        let run: SectionRun = Box::new(move |resource| job(resource, parts));
        thread
            .jobs
            .send(Job::Section { serial, run })
            .expect("a resource thread runs until the core stops it");
        Ok(serial)
    }

    /// Marks `resource` dead once the core has delivered a section's report
    /// that it died, so later sections for it fail without being queued.
    pub fn mark_dead(&mut self, resource: TypeId, death: ResourceDeath) {
        self.dead.entry(resource).or_insert(death);
    }

    /// Blocks until a resource thread reports.
    pub fn receive(&self) -> Report {
        self.reports
            .recv()
            .expect("the core keeps a sender of its own")
    }

    /// A report already sent, if there is one.
    pub fn try_receive(&self) -> Option<Report> {
        self.reports.try_recv().ok()
    }

    pub fn wake_handle(&self) -> WakeHandle {
        WakeHandle::new(Arc::clone(&self.wake_owed), self.reports_in.clone())
    }

    /// Takes the wake owed, if one is; whether one was.
    pub fn take_wake(&self) -> bool {
        self.wake_owed.swap(false, Ordering::SeqCst)
    }

    pub fn acknowledge_release(&self) {
        self.pending_releases.fetch_sub(1, Ordering::SeqCst);
    }

    /// Releases sent to a resource thread and not yet reported done.
    pub fn pending_releases(&self) -> usize {
        self.pending_releases.load(Ordering::SeqCst)
    }
}

impl Drop for Resources {
    /// Stops every thread and waits until each has run every job queued
    /// before `Stop`, so no section's product is still on its way. Then
    /// drops the products nobody took, so what they hold is queued for
    /// release. Then waits for each thread whose every thing is let go, so
    /// a core nobody outside holds a thing of is released and torn down
    /// before this returns; a thread a holder outside the core still holds
    /// a thing of runs on detached, since waiting on that holder, perhaps
    /// this very thread, could deadlock.
    ///
    /// A holder outside the core may be a resource. A thing a resource
    /// keeps of its own making, or that resources keep of one another's in
    /// a ring, is let go only when the resource keeping it is dropped,
    /// which waits until the thing is released, so it is never let go: the
    /// threads, the resources and the things stay until the process exits,
    /// still counted among the resources waiting past their core
    /// (`resources_waiting_past_their_core`). O11 says a resource keeps no
    /// held thing, and the core cannot tell such a ring from a host that
    /// keeps an answer (contract 5.5, O11).
    fn drop(&mut self) {
        let (acknowledge, acknowledged) = channel::<()>();
        for thread in self.threads.values() {
            let _ = thread.jobs.send(Job::Stop(acknowledge.clone()));
        }
        drop(acknowledge);
        let _ = acknowledged.recv();
        while self.reports.try_recv().is_ok() {}
        for (_, thread) in mem::take(&mut self.threads) {
            thread.join_unless_held();
        }
    }
}

/// A resource thread's resource. A dead one is never touched again; what
/// is left of it is dropped when the thread stops.
enum State<R> {
    Alive(R),
    Dead {
        death: ResourceDeath,
        _remains: Option<R>,
    },
}

impl<R> State<R> {
    /// The resource `make` made, with the outside engine it states; dead,
    /// stating none, where `make` panicked.
    fn made(make: impl FnOnce() -> (R, OutsideEngine)) -> (Self, Option<OutsideEngine>) {
        match guarded(make) {
            Ok((resource, engine)) => (State::Alive(resource), Some(engine)),
            Err(message) => {
                let death = ResourceDeath::MakePanicked { message };
                let dead = State::Dead {
                    death,
                    _remains: None,
                };
                (dead, None)
            }
        }
    }

    fn killed(self, death: ResourceDeath) -> Self {
        match self {
            State::Alive(resource) => State::Dead {
                death,
                _remains: Some(resource),
            },
            dead => dead,
        }
    }
}

/// A resource thread. It makes the resource and sends back on `stated` the
/// outside engine the make states, or none where it panicked. Once making
/// the resource, a section on it or a release in it panics, the resource
/// is dead: the thread answers each
/// later section `Dead` with what killed it and each release `Released`,
/// running neither. Every job is answered, so the core never waits on a
/// report that will not come. After `Stop` it serves on while anything it
/// made is unreleased, counted among the resources waiting past their core
/// until its last release, and then drops its resource, or what is left of
/// a dead one; it stops being counted before it drops it.
fn serve<R: 'static>(
    mark: ResourceMark,
    make: impl FnOnce() -> (R, OutsideEngine),
    stated: Sender<Option<OutsideEngine>>,
    jobs: Receiver<Job>,
    reports: Sender<Report>,
    made: &ThingsMade,
) {
    mark.serve_here::<R>();
    let (mut state, engine) = State::made(make);
    let _ = stated.send(engine);
    let mut past_core: Option<WaitingPastCore> = None;
    while !(past_core.is_some() && made.all_released()) {
        let Ok(job) = jobs.recv() else {
            break;
        };
        match job {
            Job::Section { serial, run } => {
                let product = match &mut state {
                    State::Alive(resource) => guarded(|| run(resource))
                        .map_err(|message| SectionFault::Panicked { message }),
                    State::Dead { death, .. } => {
                        let _ = guarded(move || drop(run));
                        Err(SectionFault::Dead(death.clone()))
                    }
                };
                if let Err(SectionFault::Panicked { message }) = &product {
                    let message = message.clone();
                    state = state.killed(ResourceDeath::SectionPanicked { message });
                }
                let _ = reports.send(Report::Finished { serial, product });
            }
            Job::Release(release) => {
                let failed = match &mut state {
                    State::Alive(resource) => guarded(|| release(resource)).err(),
                    State::Dead { .. } => {
                        let _ = guarded(move || drop(release));
                        None
                    }
                };
                if let Some(message) = failed {
                    state = state.killed(ResourceDeath::ReleasePanicked { message });
                }
                made.released_one();
                let _ = reports.send(Report::Released);
            }
            Job::Stop(acknowledge) => {
                past_core = Some(WaitingPastCore::begin());
                drop(acknowledge);
            }
        }
    }
    drop(past_core);
    let _ = guarded(move || drop(state));
}

/// Runs `work`, turning a panic into its message.
fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|payload| panic_message(&*payload))
}

/// The resources the core has, by type, those dead, with how each died,
/// the outside engine each states, and whether a wake is owed: the report
/// sent with a wake only ends a block, so it says nothing the flag does
/// not. A resource's reach is fixed when it is added, and what its thread
/// has made, released, finished or sent as a section's partial or note is
/// its own progress. A turn takes the reports in without blocking, so two
/// cores with one fingerprint differ there only as one core differs from
/// itself.
impl Fingerprinted for Resources {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Resources {
            core: _,
            threads,
            dead,
            engines,
            reports_in: _,
            reports: _,
            pending_releases: _,
            wake_owed,
            serial: _,
        } = self;
        canon.flag(wake_owed.load(Ordering::SeqCst));
        canon.sequence(threads.keys(), |canon, resource| {
            canon.type_id(*resource);
            Ok(())
        })?;
        canon.sequence(dead.iter(), |canon, (resource, death)| {
            canon.type_id(*resource).item(death)
        })?;
        canon.item(engines)
    }
}
