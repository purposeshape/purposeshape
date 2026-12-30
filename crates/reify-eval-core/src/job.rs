//! What the core sends a resource's thread, and what every resource thread
//! reports back on the one channel they share.

use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use crate::failure::ResourceDeath;
use crate::outcome::Erased;

/// What a section returned, erased on its way back to the body.
pub(crate) type Product = Box<dyn Any + Send>;

/// A note of progress a body or its section sent, as the host is given it
/// (contract 9, 2.4).
pub(crate) type Note = Arc<dyn Any + Send + Sync>;

pub(crate) type SectionRun = Box<dyn FnOnce(&mut dyn Any) -> Product + Send>;

pub(crate) type ReleaseRun = Box<dyn FnOnce(&mut dyn Any) + Send>;

/// A job for a resource thread. `Stop` says the core is gone; the thread
/// drops its acknowledgement once every job queued before it has run, so
/// every section's product has been sent by then.
pub(crate) enum Job {
    Section { serial: u64, run: SectionRun },
    Release(ReleaseRun),
    Stop(Sender<()>),
}

pub(crate) enum Report {
    Progress {
        serial: u64,
        note: Note,
    },
    /// A partial result the section published (contract 9).
    Partial {
        serial: u64,
        partial: Arc<Erased>,
    },
    Finished {
        serial: u64,
        product: Result<Product, SectionFault>,
    },
    Released,
    /// A `WakeHandle` was used. It says no more than that whoever waits for
    /// a report is to look whether a wake is owed.
    Woken,
}

/// Why a section gave no product.
pub(crate) enum SectionFault {
    Panicked {
        message: String,
    },
    /// Its resource is dead, so the section did not run.
    Dead(ResourceDeath),
}
