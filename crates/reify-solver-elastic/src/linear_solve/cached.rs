//! A session's numeric factor, kept for the next evaluation together with the
//! symbolic analysis it stands on and the keys of the systems it serves. PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C14.

use std::sync::Arc;

use reify_core::ContentHash;

use super::direct::{DirectTier, Symbolic};
use super::policy::{FactorEstimate, LinearSolverChoice};
use super::system::SpdSystem;

/// A factor taken from one session ([`SpdSolver::into_cached`]) for a later
/// one ([`SpdSolver::prepare_from_cache`]). It does not hold the `K` it
/// factors.
///
/// [`SpdSolver::into_cached`]: super::SpdSolver::into_cached
/// [`SpdSolver::prepare_from_cache`]: super::SpdSolver::prepare_from_cache
pub struct CachedFactor {
    content: ContentHash,
    choice: LinearSolverChoice,
    symbolic: Arc<Symbolic>,
    values: Arc<Vec<f64>>,
}

impl CachedFactor {
    /// The factor of `system` that a session prepared under `choice` built.
    pub(crate) fn new(
        system: &SpdSystem,
        choice: LinearSolverChoice,
        (symbolic, values): (Arc<Symbolic>, Arc<Vec<f64>>),
    ) -> Self {
        Self {
            content: system.content_hash(),
            choice,
            symbolic,
            values,
        }
    }

    /// What the symbolic analysis predicted of this factor.
    pub fn estimate(&self) -> FactorEstimate {
        self.symbolic.estimate()
    }

    /// Whether this is the factor a fresh session under `choice` would build
    /// for `system`.
    pub(crate) fn is_factor_of(&self, system: &SpdSystem, choice: LinearSolverChoice) -> bool {
        (self.content, self.choice) == (system.content_hash(), choice)
    }

    /// A Direct tier on this factor.
    pub(crate) fn factored_tier(&self) -> DirectTier {
        DirectTier::factored(Arc::clone(&self.symbolic), Arc::clone(&self.values))
    }
}
