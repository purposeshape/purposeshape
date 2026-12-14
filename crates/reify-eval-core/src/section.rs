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

    /// Tells `note` to every live request whose demand needs this section's
    /// node, while the section still runs (contract 2.3, 9): the requests
    /// that want the node or a node waiting on it, directly or through
    /// other waits. It is never recorded or stored.
    pub fn progress(&self, note: impl Any + Send + Sync) {
        let report = Report::Progress {
            serial: self.parts.serial,
            note: Arc::new(note),
        };
        let _ = self.parts.reports.send(report);
    }

    /// Publishes `partial` as the result so far of this section's node, as
    /// `Cx::emit` does, while the section still runs.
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
