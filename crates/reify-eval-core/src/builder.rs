//! What a core is built with.

use std::num::NonZeroU64;

use crate::executor::Executor;
use crate::host::Core;
use crate::kind::Kind;
use crate::kinds::{DuplicateKind, Kinds};
use crate::rerun::Sampling;
use crate::schedule::Schedule;
use crate::store::Store;

#[derive(Default)]
pub struct Builder {
    kinds: Kinds,
    store: Store,
    debug_mode: bool,
    /// One in how many runs each debug-mode re-run samples.
    sampling: Sampling,
    /// What chooses the ready work each turn takes next, if a test gave it.
    schedule: Option<Box<dyn Schedule>>,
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
    /// the engine the other core's did (contract 5.1, 6).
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
    /// determinism (contract 5.6, 4.4): of the runs that end claiming their
    /// result deterministic, the first and then one in every `one_in` is
    /// run again, given the replies its first run was given, in order.
    /// While this is set, every body records what it asks and is replied,
    /// and a run dropped before it finishes takes no place in the sample.
    /// A re-run that asks otherwise, ends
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
        self.sampling.claims = Some(one_in);
        self
    }

    /// Builds the core in the debug mode, set also to check results
    /// returned again (contract 5.6, 5.7, 4.4): of the runs that return
    /// last time's value again, the first and then one in every `one_in` is
    /// run again cold, handed nothing from last time and given the replies
    /// its run was given, in order, and its kind is asked whether the value
    /// returned again is within its tolerance of the outcome the re-run
    /// gives (`Kind::within_tolerance`). A value its kind judges beyond its
    /// tolerance is told as `Event::ClaimFailed` with
    /// `ClaimFailure::BeyondTolerance`, and the answer told stands. While
    /// this is set, every run handed a value from last time records what it
    /// asks and is replied. A section the re-run asks for as its run did is
    /// run again, as a claim's re-run's is (`rerun_claims`). A re-run judged
    /// either way is counted in `Counters::tolerance_reruns` alone. A re-run
    /// the debug mode cannot judge is also counted in
    /// `Counters::tolerance_reruns_not_judged`: its kind could not say, as a
    /// kind that states no tolerance cannot; or it asked what its run was
    /// not answered, as a request through a view may (O2); or it ended with
    /// a failure outside the inputs. A re-run tells nothing else and files
    /// nothing, and moves no counter but `Counters::tolerance_reruns` and
    /// `Counters::tolerance_reruns_not_judged`. Unset, nothing is re-run.
    pub fn rerun_returned_again(mut self, one_in: NonZeroU64) -> Self {
        self.debug_mode = true;
        self.sampling.returned_again = Some(one_in);
        self
    }

    /// Builds the core to take its ready work in the order `schedule`
    /// chooses, for a test that walks the orders work can be taken in
    /// (contract 10). It decides which ready node a turn steps next and
    /// nothing else: a turn still steps until nothing is ready, and a
    /// finished section is still delivered only by `Core::wait`, `run` or
    /// `drain`. Such a core does not keep what `Core::evaluate` promises of
    /// the order work starts in. Unset, nothing is asked, and the core
    /// takes what is needed at the highest rank first and, at one rank,
    /// what arrived first.
    pub fn schedule(mut self, schedule: impl Schedule) -> Self {
        self.schedule = Some(Box::new(schedule));
        self
    }

    pub fn build(self) -> Core {
        let Builder {
            kinds,
            store,
            debug_mode,
            sampling,
            schedule,
        } = self;
        Core::new(Executor::new(kinds, store, debug_mode, sampling, schedule))
    }
}
