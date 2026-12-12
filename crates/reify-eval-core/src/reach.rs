//! Which resources reach which held things, and the mark each resource
//! thread carries so that a thing held in a resource is refused on a
//! resource of its type that does not reach it (contract 5.5).

use std::any::{TypeId, type_name};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::core_id::CoreId;

/// A set of resources that reach one another's held things. Resources
/// added in one reach (`Core::add_resource_in`), each on its own core,
/// may each use a thing another of them made; a resource added by
/// `Core::add_resource` is in a reach of its own. The host decides which
/// resources reach one another's things, and the core holds it to that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceReach(u64);

impl ResourceReach {
    /// A reach no resource is in yet.
    pub fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        Self(MADE.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

impl Default for ResourceReach {
    fn default() -> Self {
        Self::new()
    }
}

/// Which core a resource is on, and which reach it was added in.
#[derive(Clone, Copy)]
pub(crate) struct ResourceMark {
    core: CoreId,
    reach: u64,
}

thread_local! {
    /// The resource this thread serves, by type, if it is a resource
    /// thread. One thread serves one resource for its whole life.
    static SERVED: Cell<Option<(TypeId, ResourceMark)>> = const { Cell::new(None) };
}

impl ResourceMark {
    pub fn new(core: CoreId, reach: &ResourceReach) -> Self {
        Self {
            core,
            reach: reach.0,
        }
    }

    /// Records that this thread serves resource `R`, which this marks.
    pub fn serve_here<R: 'static>(self) {
        SERVED.with(|served| served.set(Some((TypeId::of::<R>(), self))));
    }

    /// Panics if this thread serves a resource of type `R` outside the
    /// reach of the resource this marks, which made a thing about to be
    /// used: there it would name another resource's thing.
    ///
    /// Only a resource of type `R` is compared, since a thing held in `R`
    /// means something only inside an `R`; a section on another resource
    /// has no `R` to use it on, and each resource added alone is in a
    /// reach of its own. A use off a resource thread is not checked: no
    /// resource is there to use the thing on.
    pub fn refuse_unreached<R: 'static>(self) {
        let Some((served, here)) = SERVED.with(Cell::get) else {
            return;
        };
        if served == TypeId::of::<R>() && here.reach != self.reach {
            panic!(
                "{}'s resource {} was given a thing held in {}'s, which it does not reach",
                here.core,
                type_name::<R>(),
                self.core
            );
        }
    }
}
