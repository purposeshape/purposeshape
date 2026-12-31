//! A session's numeric factor, kept for the next evaluation together with the
//! symbolic analysis it stands on and the keys of the systems it serves. PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C14.

use std::sync::Arc;

use faer::sparse::SparseColMat;
use reify_core::ContentHash;

use super::direct::{DirectTier, Symbolic};
use super::outcome::FactorReuse;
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
    pattern: ContentHash,
    symbolic: Arc<Symbolic>,
    values: Arc<Vec<f64>>,
}

/// The part of a [`CachedFactor`] that serves a system.
pub(crate) enum Served {
    /// The factor itself: it is the one a fresh session would build.
    Factor,
    /// The symbolic analysis: the system stores the same positions.
    Analysis,
    Nothing,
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
            pattern: system.pattern_hash(),
            symbolic,
            values,
        }
    }

    /// What the symbolic analysis predicted of this factor.
    pub fn estimate(&self) -> FactorEstimate {
        self.symbolic.estimate()
    }

    /// What of this serves `system` under `choice`. An iterative session needs
    /// neither part.
    pub(crate) fn serves(&self, system: &SpdSystem, choice: LinearSolverChoice) -> Served {
        if choice == LinearSolverChoice::Iterative {
            Served::Nothing
        } else if (self.content, self.choice) == (system.content_hash(), choice) {
            Served::Factor
        } else if self.pattern == system.pattern_hash() {
            Served::Analysis
        } else {
            Served::Nothing
        }
    }

    /// A Direct tier on this factor.
    pub(crate) fn factored_tier(&self) -> DirectTier {
        DirectTier::factored(Arc::clone(&self.symbolic), Arc::clone(&self.values))
    }

    /// A Direct tier that will factor `csc` on this symbolic analysis.
    pub(crate) fn analysed_tier(&self, csc: SparseColMat<usize, f64>) -> DirectTier {
        DirectTier::analysed(
            Arc::clone(&self.symbolic),
            csc,
            FactorReuse::SymbolicAcrossEvaluations,
        )
    }
}
