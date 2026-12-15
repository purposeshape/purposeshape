//! What a running section may ask of the core. Nothing here waits.

use std::any::Any;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use crate::cancel::Cancel;
use crate::held::{Held, Release, ReleaseHome};
use crate::job::Report;
use crate::outcome::Value;
use crate::reach::ResourceMark;

pub(crate) struct SectionParts {
    pub serial: u64,
    pub cancel: Cancel,
    pub reports: Sender<Report>,
    pub home: ReleaseHome,
    pub made_in: ResourceMark,
}

pub struct Section<R> {
    parts: SectionParts,
    resource: PhantomData<fn(&mut R)>,
}

impl<R: 'static> Section<R> {
    pub(crate) fn new(parts: SectionParts) -> Self {
        Self {
            parts,
            resource: PhantomData,
        }
    }

    /// Whether nobody wants the node this section works for any more.
    pub fn cancelled(&self) -> bool {
        self.parts.cancel.is_set()
    }

    /// Tells `note` for this section's node, while the section still runs,
    /// as `Cx::progress` does (contract 2.3, 9): for the node and each
    /// lookup joined to its run, each at its own path, where that node is
    /// in a snapshot's own state, to every live request that wants that
    /// node or a node waiting on it, directly or through other waits, a
    /// joined lookup's wait on its run not being such a wait. It is never
    /// recorded or stored.
    pub fn progress(&self, note: impl Any + Send + Sync) {
        let report = Report::Progress {
            serial: self.parts.serial,
            note: Arc::new(note),
        };
        let _ = self.parts.reports.send(report);
    }

    /// Publishes `partial` as the result so far of this section's node, as
    /// `Cx::emit` does, while the section still runs: it is shown at the
    /// node and at each lookup joined to its run, where that node is in a
    /// snapshot's own state.
    pub fn emit<T: Value>(&self, partial: T) {
        let report = Report::Partial {
            serial: self.parts.serial,
            partial: Arc::new(partial),
        };
        let _ = self.parts.reports.send(report);
    }

    /// Wraps a thing just made inside the resource, so that dropping it,
    /// anywhere, gives it back here. It names this resource's core and
    /// reach, so reading the thing through it in a section on a resource of
    /// type `R` outside that reach panics.
    pub fn hold<P: Release<R>>(&self, thing: P) -> Held<R, P> {
        Held::new(thing, self.parts.home.clone(), self.parts.made_in)
    }
}
