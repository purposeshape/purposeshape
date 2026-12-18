//! What a request may spend, given by the host with the request (contract
//! 7.6): a machine or session budget, never part of a snapshot.

use crate::fingerprint::{Canon, Described, Fingerprinted};

/// How much work the core may do for one request, and how much memory the
/// store may hold while it is live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    paths: Option<u64>,
    store_memory: Option<u64>,
}

impl Budget {
    /// No bound on the work done for the request.
    pub fn unlimited() -> Self {
        Self {
            paths: None,
            store_memory: None,
        }
    }

    /// At most `paths` paths resolved for the request.
    pub fn paths(paths: u64) -> Self {
        Self {
            paths: Some(paths),
            ..Self::unlimited()
        }
    }

    /// This budget, with the whole store held to at most `bytes` while the
    /// request is live (contract 5.5, 7.6): what the store's results cost
    /// it, as `Core::store_size` reports it, whichever request filed them.
    pub fn with_store_memory(self, bytes: u64) -> Self {
        Self {
            store_memory: Some(bytes),
            ..self
        }
    }
}

/// What a live request has spent of its budget.
pub(crate) struct Allowance {
    budget: Budget,
    paths_resolved: u64,
}

impl Allowance {
    pub fn new(budget: Budget) -> Self {
        Self {
            budget,
            paths_resolved: 0,
        }
    }

    /// Whether the budget bounds the paths resolved.
    pub fn bounds_paths(&self) -> bool {
        self.budget.paths.is_some()
    }

    /// The bytes the store may hold while the request is live, if bounded.
    pub fn store_memory(&self) -> Option<u64> {
        self.budget.store_memory
    }

    /// Spends one path resolved, or, if the budget allows no more, gives
    /// the budget back: a budget of n allows n resolutions.
    pub fn spend_path(&mut self) -> Result<(), u64> {
        match self.budget.paths {
            Some(budget) if self.paths_resolved >= budget => Err(budget),
            _ => {
                self.paths_resolved += 1;
                Ok(())
            }
        }
    }
}

/// What a request may still spend, and the budget an end by it names.
impl Fingerprinted for Allowance {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Allowance {
            budget: Budget {
                paths,
                store_memory,
            },
            paths_resolved,
        } = self;
        bound(canon, *paths);
        bound(canon, *store_memory);
        canon.number(*paths_resolved);
        Ok(())
    }
}

fn bound(canon: &mut Canon, bound: Option<u64>) {
    match bound {
        Some(bound) => canon.tag("bounded").number(bound),
        None => canon.tag("unbounded"),
    };
}
