//! What an elastic-static solve leaves for the next evaluation of its compute
//! node: its displacement and, after a direct solve, its factor. Contract:
//! PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C13 and C14.

use std::sync::Arc;

use reify_ir::OpaqueState;
use reify_solver_elastic::CgWarmState;
use reify_solver_elastic::linear_solve::CachedFactor;

pub(super) struct StaticWarmState {
    iterate: CgWarmState,
    factor: Option<CachedFactor>,
}

impl StaticWarmState {
    pub(super) fn new(u: Arc<Vec<f64>>, factor: Option<CachedFactor>) -> Self {
        Self {
            iterate: CgWarmState::from_arc(u),
            factor,
        }
    }

    /// The displacement, three per node.
    pub(super) fn iterate(&self) -> &[f64] {
        &self.iterate.u
    }

    pub(super) fn factor(&self) -> Option<&CachedFactor> {
        self.factor.as_ref()
    }

    /// The work this state saves the next solve, per byte it holds: the flops
    /// of its factorisation, or 1 for a displacement alone. The warm-state
    /// pool evicts the lowest first. `None` for an empty state.
    pub(super) fn cost_per_byte(&self) -> Option<f64> {
        let saved = match &self.factor {
            Some(factor) => factor.estimate().predicted_flops,
            None => 1.0,
        };
        let bytes = self.estimated_size_bytes();
        (bytes > 0).then(|| saved / bytes as f64)
    }

    pub(super) fn into_opaque_state(self) -> OpaqueState {
        let bytes = self.estimated_size_bytes();
        OpaqueState::new(self, bytes)
    }

    fn estimated_size_bytes(&self) -> usize {
        let factor_bytes = match &self.factor {
            Some(factor) => usize::try_from(factor.estimate().factor_bytes).unwrap_or(usize::MAX),
            None => 0,
        };
        self.iterate
            .estimated_size_bytes()
            .saturating_add(factor_bytes)
    }
}
