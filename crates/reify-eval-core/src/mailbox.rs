//! The one slot through which a body and the core talk: a body posts one
//! ask and is suspended; the core puts the reply in the same slot. So a
//! body makes one request at a time (O2) by construction.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::future::Future;
use std::mem;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::job::{Note, Product};
use crate::outcome::{Erased, Outcome};
use crate::previous::{Given, KeptState};
use crate::reference::Ref;
use crate::section::SectionParts;
use crate::step::Step;
use crate::substitution::Substitution;
use crate::wanted::Wanted;

pub(crate) type SectionJob = Box<dyn FnOnce(&mut dyn Any, SectionParts) -> Product + Send>;

/// A section a body asks to run on resource `resource`.
pub(crate) struct SectionAsk {
    pub resource: TypeId,
    pub resource_name: &'static str,
    pub job: SectionJob,
}

pub(crate) enum Ask {
    /// The outcome of each item, in order, in one reply.
    Read(Vec<Wanted>),
    /// The outcome of each item under the run's view `ordinal`, which
    /// supposes `substitution`, in order, in one reply.
    ViewRead {
        ordinal: u32,
        substitution: Substitution,
        wanted: Arc<[Wanted]>,
    },
    Exclusive(SectionAsk),
}

pub(crate) enum Reply {
    Outcomes(Vec<Outcome<Erased>>),
    /// What each item read through a view gave.
    Viewed(Vec<Viewed<Erased>>),
    Product(Product),
}

/// What a read through a view gave. Defined with the replies, which carry
/// it, and named by `view`, which reads it.
#[derive(Debug, PartialEq)]
pub struct Viewed<T: ?Sized> {
    pub outcome: Outcome<T>,
    /// Whether the answer depended on the substitution: it is supposed, or
    /// what it was worked out from read a supposed answer.
    pub depended: bool,
}

impl<T: ?Sized> Clone for Viewed<T> {
    fn clone(&self) -> Self {
        Self {
            outcome: self.outcome.clone(),
            depended: self.depended,
        }
    }
}

pub(crate) enum Posted {
    Ask(Ask),
    Nothing,
    TwoRequestsAtOnce,
}

enum Slot {
    Empty,
    Ask(Ask),
    TwoRequestsAtOnce,
    Reply(Reply),
}

pub(crate) struct Mailbox {
    slot: Mutex<Slot>,
    /// How many views the run has opened: a note the body leaves, which
    /// asks nothing of the core.
    views: AtomicU32,
    /// The ordinals of the views whose handles the body has dropped since
    /// the core last took them: notes, like `views`.
    dropped_views: Mutex<Vec<u32>>,
    /// What the run was given from last time when it started (contract
    /// 5.7): asking it is no request.
    given: Option<Given>,
    /// Whether the body asked for `given` and was given something: a note.
    used_previous: AtomicBool,
    /// Whether the body asked for last time at all, through `previous` or
    /// `changed`, whether or not it was given anything: a note.
    asked_last_time: AtomicBool,
    /// The state the body last kept beside its result: a note, which asks
    /// nothing of the core.
    kept: Mutex<Option<KeptState>>,
    /// Whether each read the run made in its own state of an item that
    /// named a place found there a content other than last time's answer
    /// read: notes the core leaves with its replies, a later read of the
    /// same item replacing an earlier note.
    changed: Mutex<BTreeMap<Asked, bool>>,
    /// The notes of progress the body made since the core last took them,
    /// in order: notes, which ask nothing of the core.
    progress: Mutex<Vec<Note>>,
    /// The partial result the body last published since the core last
    /// took one: a note, a later one replacing an earlier one.
    partial: Mutex<Option<Arc<Erased>>>,
}

/// An item a body read, as a note of what changed is filed under: a ref,
/// or the step of a child, which within a run names one child.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Asked {
    Ref(Ref),
    Child(Step),
}

impl Asked {
    fn of(wanted: &Wanted) -> Self {
        match wanted {
            Wanted::Ref(r) => Asked::Ref(r.clone()),
            Wanted::Child(step, _) => Asked::Child(step.clone()),
        }
    }
}

impl Mailbox {
    /// The mailbox of a run given `given` from last time.
    pub fn new(given: Option<Given>) -> Self {
        Self {
            slot: Mutex::new(Slot::Empty),
            views: AtomicU32::new(0),
            dropped_views: Mutex::new(Vec::new()),
            given,
            used_previous: AtomicBool::new(false),
            asked_last_time: AtomicBool::new(false),
            kept: Mutex::new(None),
            changed: Mutex::new(BTreeMap::new()),
            progress: Mutex::new(Vec::new()),
            partial: Mutex::new(None),
        }
    }

    /// What the run was given from last time, noting that the body asked
    /// for last time, and that it used what it was given where it was
    /// given something.
    pub fn previous(&self) -> Option<&Given> {
        self.asked_last_time.store(true, Ordering::Relaxed);
        if self.given.is_some() {
            self.used_previous.store(true, Ordering::Relaxed);
        }
        self.given.as_ref()
    }

    /// Notes whether the run's read of `wanted` found a content other than
    /// last time's answer read at the place it named.
    pub fn note_changed(&self, wanted: &Wanted, changed: bool) {
        lock(&self.changed).insert(Asked::of(wanted), changed);
    }

    /// Whether the run's last read of `wanted` found a content other than
    /// last time's answer read there, noting that the body asked for last
    /// time, and that it used what it was given from last time where that
    /// is known; none where no such read was noted.
    pub fn changed(&self, wanted: &Wanted) -> Option<bool> {
        self.asked_last_time.store(true, Ordering::Relaxed);
        let changed = lock(&self.changed).get(&Asked::of(wanted)).copied();
        if changed.is_some() {
            self.used_previous.store(true, Ordering::Relaxed);
        }
        changed
    }

    /// Whether the body asked what it was given from last time and was
    /// given something.
    pub fn used_previous(&self) -> bool {
        self.used_previous.load(Ordering::Relaxed)
    }

    /// Whether the body asked for last time, through `previous` or
    /// `changed`, given something or not.
    pub fn asked_last_time(&self) -> bool {
        self.asked_last_time.load(Ordering::Relaxed)
    }

    /// Notes `state` as what the body keeps beside its result, in place of
    /// what it kept before.
    pub fn keep(&self, state: KeptState) {
        *lock(&self.kept) = Some(state);
    }

    /// The state the body last kept, if any.
    pub fn take_kept(&self) -> Option<KeptState> {
        lock(&self.kept).take()
    }

    /// Notes `note` as the body's next note of progress.
    pub fn note_progress(&self, note: Note) {
        lock(&self.progress).push(note);
    }

    /// The notes of progress the body made since this was last asked, in
    /// order.
    pub fn take_progress(&self) -> Vec<Note> {
        mem::take(&mut *lock(&self.progress))
    }

    /// Notes `partial` as the partial result the body publishes, in place
    /// of one it published since the core last took one.
    pub fn emit(&self, partial: Arc<Erased>) {
        *lock(&self.partial) = Some(partial);
    }

    /// The partial result the body last published since this was last
    /// asked, if any.
    pub fn take_partial(&self) -> Option<Arc<Erased>> {
        lock(&self.partial).take()
    }

    /// Notes that the body dropped the handle of its view `ordinal`, so
    /// that nothing reads through it any more.
    pub fn drop_view(&self, ordinal: u32) {
        lock(&self.dropped_views).push(ordinal);
    }

    /// The ordinals of the views dropped since this was last asked.
    pub fn take_dropped_views(&self) -> Vec<u32> {
        mem::take(&mut *lock(&self.dropped_views))
    }

    /// Notes that the run opens a view, returning its ordinal: the number
    /// of views the run opened before it.
    pub fn open_view(&self) -> u32 {
        self.views.fetch_add(1, Ordering::Relaxed)
    }

    /// Whether the run has opened a view.
    pub fn has_opened_view(&self) -> bool {
        self.views.load(Ordering::Relaxed) > 0
    }

    pub fn take_posted(&self) -> Posted {
        let mut slot = self.slot();
        match mem::replace(&mut *slot, Slot::Empty) {
            Slot::Ask(ask) => Posted::Ask(ask),
            Slot::TwoRequestsAtOnce => Posted::TwoRequestsAtOnce,
            other => {
                *slot = other;
                Posted::Nothing
            }
        }
    }

    pub fn reply(&self, reply: Reply) {
        *self.slot() = Slot::Reply(reply);
    }

    pub fn exchange(&self, ask: Ask) -> Exchange<'_> {
        Exchange {
            mailbox: self,
            ask: Some(ask),
        }
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        lock(&self.slot)
    }
}

/// Locks `mutex`, whatever a panicking body left in it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An ask in flight: posts on its first poll, then waits for the reply.
pub(crate) struct Exchange<'a> {
    mailbox: &'a Mailbox,
    ask: Option<Ask>,
}

impl Future for Exchange<'_> {
    type Output = Reply;

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Reply> {
        let ask = self.ask.take();
        let mut slot = self.mailbox.slot();
        if let Some(ask) = ask {
            *slot = match *slot {
                Slot::Empty => Slot::Ask(ask),
                _ => Slot::TwoRequestsAtOnce,
            };
            return Poll::Pending;
        }
        match mem::replace(&mut *slot, Slot::Empty) {
            Slot::Reply(reply) => Poll::Ready(reply),
            other => {
                *slot = other;
                Poll::Pending
            }
        }
    }
}

/// An item read, as the notes of what changed name it.
impl Fingerprinted for Asked {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Asked::Ref(r) => r.encode(canon.tag("ref").encoder()),
            Asked::Child(step) => step.encode(canon.tag("child").encoder()),
        }
        Ok(())
    }
}

/// A body's mailbox, empty between the core's steps for a body the
/// fingerprint describes: an ask is taken, and a reply is taken at the
/// poll owed, before a turn ends; so are the notes of progress and the
/// partial result, at the step that polled the body. A run that opened a
/// view, or that holds state it kept, is never described. What the run
/// was given from last time is its task's `last`, described there.
impl Fingerprinted for Mailbox {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Mailbox {
            slot,
            views,
            dropped_views,
            given: _,
            used_previous,
            asked_last_time,
            kept,
            changed,
            progress,
            partial,
        } = self;
        let empty = matches!(*lock(slot), Slot::Empty);
        let no_view = views.load(Ordering::SeqCst) == 0 && lock(dropped_views).is_empty();
        let no_notes = lock(kept).is_none() && lock(progress).is_empty() && lock(partial).is_none();
        canon.quiet(empty && no_view && no_notes)?;
        canon
            .flag(used_previous.load(Ordering::SeqCst))
            .flag(asked_last_time.load(Ordering::SeqCst));
        let changed = lock(changed);
        canon.sequence(changed.iter(), |canon, (asked, changed)| {
            canon.item(asked)?;
            canon.flag(*changed);
            Ok(())
        })
    }
}
