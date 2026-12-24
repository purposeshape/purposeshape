//! What a core is built with.

use std::num::NonZeroU64;

use crate::executor::Executor;
use crate::host::Core;
use crate::kind::Kind;
use crate::kinds::{DuplicateKind, Kinds};
use crate::store::Store;

#[derive(Default)]
pub struct Builder {
    kinds: Kinds,
    store: Store,
    debug_mode: bool,
    rerun_claims: Option<NonZeroU64>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn kind<K: Kind>(mut self) -> Result<Self, DuplicateKind> {
        self.kinds.add::<K>()?;
        Ok(self)
    }

    /// The store the core starts with, holding results another core
    /// filed; empty unless given. Nothing is seeded into a core after it is
    /// built. A result that holds a thing inside a resource is good only
    /// where a resource can reach that thing: the thing names the core and
    /// the reach of the resource that made it, so a host that hands such a
    /// store to this core adds this core's resource of that type in the
    /// same reach (`Core::add_resource_in`). A section that reads the thing
    /// through its `Held` on a resource of its type outside that reach
    /// panics, naming both cores, and that resource is dead from then on
    /// (Leo's ruling of esc-10571-3, contract 5.5). A result whose run
    /// asked for a section, or whose view-opener's trials rested on one, is
    /// found only where this core's resource of that section's type states
    /// the engine the other core's did (proposed contract 5.1, 6).
    pub fn on_store(mut self, store: Store) -> Self {
        self.store = store;
        self
    }

    /// Builds the core in the debug mode (contract 4.4, PRD 5.5 check 3):
    /// every final answer it tells is re-derived from its snapshot's index,
    /// by following the store from the node's recipe, and one that does not
    /// agree is told as `Event::Disagreed` after it. Off unless asked for; it
    /// moves no counter but `Counters::answers_rederived`.
    pub fn debug_mode(mut self) -> Self {
        self.debug_mode = true;
        self
    }

    /// Builds the core in the debug mode, set also to check claims of
    /// determinism (contract 5.6, 4.4): of the bodies it starts, the first
    /// and then one in every `one_in` records what it asks and is replied,
    /// and if it ends claiming its result deterministic it is run again,
    /// given those replies in order. A re-run that asks otherwise, ends
    /// sooner, makes another claim, returns another content or ends with a
    /// failure outside the inputs is told as `Event::ClaimFailed`. Of a
    /// value its kind does not hash by value, only the requests are
    /// compared: the core sees no bits of it, and counts such a re-run in
    /// `Counters::reruns_not_compared_by_bits`. A section the re-run asks for
    /// as its first run did is run again on the resource's thread, as any
    /// section is: `Core::turn` counts it as running, `run` and `drain` wait
    /// for it, one that panics kills its resource, and its progress is told
    /// to nobody. A re-run tells nothing and files nothing, and moves no
    /// counter but `Counters::determinism_reruns` and
    /// `Counters::reruns_not_compared_by_bits`. Unset, nothing is re-run.
    pub fn rerun_claims(mut self, one_in: NonZeroU64) -> Self {
        self.debug_mode = true;
        self.rerun_claims = Some(one_in);
        self
    }

    pub fn build(self) -> Core {
        let executor = Executor::new(self.kinds, self.store, self.debug_mode, self.rerun_claims);
        Core::new(executor)
    }
}
