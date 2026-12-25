//! What a running body holds: its own mailbox and cancel flag, and nothing
//! of the core's.

use std::any::{Any, TypeId, type_name};
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::declaration::Declaration;
use crate::mailbox::{Ask, Mailbox, Reply, SectionAsk, SectionJob};
use crate::outcome::{Outcome, Value};
use crate::previous::{KeptState, Previous};
use crate::reference::Ref;
use crate::section::Section;
use crate::step::Step;
use crate::substitution::Substitution;
use crate::view::View;
use crate::wanted::Wanted;

pub struct Cx {
    mailbox: Arc<Mailbox>,
    cancel: Cancel,
}

impl Cx {
    pub(crate) fn new(mailbox: Arc<Mailbox>, cancel: Cancel) -> Self {
        Self { mailbox, cancel }
    }

    /// The outcome at `r`, typed as `T`: a value of another type is a
    /// failure naming both types.
    pub async fn read<T: Value>(&self, r: &Ref) -> Outcome<T> {
        self.read_one(Wanted::Ref(r.clone())).await
    }

    /// Declares the child of this node at `step` as `declaration` says,
    /// and reads it (contract 7.1). Within one run, a step declared again
    /// with an equal declaration names the same child.
    pub async fn child<T: Value>(&self, step: Step, declaration: Declaration) -> Outcome<T> {
        self.read_one(Wanted::child(step, declaration)).await
    }

    /// The outcome of each of `wanted`, in order, typed as `T` as `read`
    /// types one, asked of the core in one request (contract 2.5).
    pub async fn read_all<T: Value>(&self, wanted: &[Wanted]) -> Vec<Outcome<T>> {
        match self.mailbox.exchange(Ask::Read(wanted.to_vec())).await {
            Reply::Outcomes(outcomes) => outcomes.into_iter().map(Outcome::downcast).collect(),
            Reply::Viewed(_) | Reply::Product(_) => {
                unreachable!("the core replies to a read with outcomes")
            }
        }
    }

    async fn read_one<T: Value>(&self, wanted: Wanted) -> Outcome<T> {
        let mut outcomes = self.read_all(std::slice::from_ref(&wanted)).await;
        outcomes.pop().expect("a read gives an outcome per item")
    }

    /// Opens a view of the state the body runs in, which supposes the
    /// outcomes `with` gives (contract 6). Opening it asks nothing of the
    /// core: the first read through it does. Dropping the handle closes
    /// it, and what was worked out under it goes.
    pub fn suppose(&self, with: Substitution) -> View<'_> {
        View::new(&self.mailbox, self.mailbox.open_view(), with)
    }

    /// Runs `section` on the thread of resource `R`, with exclusive use of
    /// it, and waits for what it returns. Other bodies run meanwhile.
    ///
    /// The request is a step of the body's key that holds the outside
    /// engine `R` states (proposed contract 5.1, 5.3), so a result whose
    /// run asked for it is found only on a core whose resource of type `R`
    /// states the same engine. A kind calls an outside engine only inside
    /// such a section (proposed contract O20): an engine called outside one
    /// enters no key.
    pub async fn exclusive<R, T, F>(&self, section: F) -> T
    where
        R: 'static,
        T: Send + 'static,
        F: FnOnce(&mut R, &Section<R>) -> T + Send + 'static,
    {
        let job: SectionJob = Box::new(move |resource, parts| {
            let resource = resource.downcast_mut::<R>();
            let resource = resource.expect("a resource thread holds the type it was added under");
            Box::new(section(resource, &Section::new(parts)))
        });
        let ask = Ask::Exclusive(SectionAsk {
            resource: TypeId::of::<R>(),
            resource_name: type_name::<R>(),
            job,
        });
        match self.mailbox.exchange(ask).await {
            Reply::Product(product) => *product
                .downcast::<T>()
                .expect("a section's product keeps its type"),
            Reply::Outcomes(_) | Reply::Viewed(_) => {
                unreachable!("the core replies to a section with its product")
            }
        }
    }

    /// The last final result at this node's path and the state kept
    /// beside it (contract 2.3, 5.7): the most recent final answer the core
    /// gave at the path in any snapshot of the session, outside any view.
    /// None where there is none, or its result is gone. The outcome is
    /// typed as `read` types one; a state of another type than `S` is none.
    /// The core handed it to the run when the body started, so asking it is
    /// no request: what the body asks of the core cannot depend on asking.
    pub fn previous<T: Value, S: Any + Send + Sync>(&self) -> Option<Previous<T, S>> {
        self.mailbox.previous().map(|given| given.typed())
    }

    /// Whether this run's last read of `wanted` in its own state found a
    /// content other than the one last time's answer read at the same place
    /// (contract 5.7): "what changed", limited to what the body reads
    /// anyway. A place last time's answer did not read counts as changed.
    /// None where this run has made no such read, where `previous` gives
    /// nothing, or where the read named no place (a constant or an unset
    /// binding). A read through a view is not one: last time's answer
    /// records the reads of its own state only. Asking is no request.
    pub fn changed(&self, wanted: &Wanted) -> Option<bool> {
        self.mailbox.changed(wanted)
    }

    /// Keeps `state` beside this run's result (contract 2.3, 5.7): it is
    /// not part of the result's content, and comes back through `previous`.
    /// `bytes` estimates what it holds, on the heap and inside a resource,
    /// which the store charges with the result (contract 7.6): the core
    /// cannot see inside it. A later `keep` in the same run replaces an
    /// earlier one. It asks nothing of the core.
    pub fn keep<S: Any + Send + Sync>(&self, state: S, bytes: u64) {
        self.mailbox.keep(KeptState {
            state: Arc::new(state),
            bytes,
        });
    }

    /// Publishes `partial` as this node's result so far, while the body
    /// still works (contract 2.3, 9). The core shows it, and what is
    /// computed from it, as intermediate, and stores none of it; a body's
    /// read never sees it. It is shown at this node and at each lookup
    /// joined to its run, each at its own path, where that node is in a
    /// snapshot's own state; nothing is shown for a node under a view. A
    /// later `emit` in the same turn of the body replaces an earlier one,
    /// and one made as the body ends is superseded by its result. A partial
    /// of another type than the kind's result ends the run with a failure
    /// naming both types. It asks nothing of the core.
    pub fn emit<T: Value>(&self, partial: T) {
        self.mailbox.emit(Arc::new(partial));
    }

    /// Tells `note`, while the body still works (contract 2.3, 9): an
    /// iteration count, a residual. It is told for this node and for each
    /// lookup joined to its run, each at its own path, where that node is
    /// in a snapshot's own state, and for nothing under a view: a solve
    /// reports its own progress. Told for a node, it goes to every live
    /// request that wants that node or a node waiting on it, directly or
    /// through other waits, a joined lookup's wait on its run not being
    /// such a wait. It is never recorded or stored, so no answer or key
    /// depends on it, and it asks nothing of the core.
    pub fn progress(&self, note: impl Any + Send + Sync) {
        self.mailbox.note_progress(Arc::new(note));
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.is_set()
    }
}
