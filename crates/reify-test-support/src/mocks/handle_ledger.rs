//! Which handle ids are live in a mock geometry kernel.

use std::collections::HashSet;

use reify_ir::{GeometryError, GeometryHandleId};

/// What makes an unreleased handle id live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Liveness {
    /// Every unreleased id is live, whether or not the ledger minted it.
    Lenient,
    /// Only an unreleased id the ledger minted or a test seeded is live.
    Strict,
}

/// The liveness record of a mock kernel's handle ids: it mints ids, records
/// the ids a test seeded results for, and records released ids.
///
/// Under the lenient policy (the default) every id that has not been
/// released is live, so a test may name an id the kernel never minted.
/// Under the strict policy an id is live only if the ledger minted it or a
/// test seeded it, and it has not been released. [`HandleLedger::check`] is
/// the one liveness rule, and it refuses a dead id with
/// `GeometryError::InvalidReference`.
pub(super) struct HandleLedger {
    next_id: u64,
    seeded: HashSet<GeometryHandleId>,
    released: HashSet<GeometryHandleId>,
    liveness: Liveness,
}

impl HandleLedger {
    /// A lenient ledger whose first minted id is 1.
    pub(super) fn new() -> Self {
        Self {
            next_id: 1,
            seeded: HashSet::new(),
            released: HashSet::new(),
            liveness: Liveness::Lenient,
        }
    }

    /// The next id, in sequence from 1.
    pub(super) fn mint(&mut self) -> GeometryHandleId {
        let id = GeometryHandleId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Record ids a test seeded results for, so they are live under the
    /// strict policy too.
    pub(super) fn seed(&mut self, ids: impl IntoIterator<Item = GeometryHandleId>) {
        self.seeded.extend(ids);
    }

    /// Switch to the strict policy.
    pub(super) fn make_strict(&mut self) {
        self.liveness = Liveness::Strict;
    }

    /// `Ok` when `id` is live under the current policy, otherwise
    /// `Err(GeometryError::InvalidReference(id))`.
    pub(super) fn check(&self, id: GeometryHandleId) -> Result<(), GeometryError> {
        let known = match self.liveness {
            Liveness::Lenient => true,
            Liveness::Strict => self.was_minted(id) || self.seeded.contains(&id),
        };
        if known && !self.released.contains(&id) {
            Ok(())
        } else {
            Err(GeometryError::InvalidReference(id))
        }
    }

    /// Release a live `id`; a dead one, a released one included, is refused
    /// as [`HandleLedger::check`] refuses it.
    pub(super) fn release(&mut self, id: GeometryHandleId) -> Result<(), GeometryError> {
        self.check(id)?;
        self.released.insert(id);
        Ok(())
    }

    fn was_minted(&self, id: GeometryHandleId) -> bool {
        (1..self.next_id).contains(&id.0)
    }
}
