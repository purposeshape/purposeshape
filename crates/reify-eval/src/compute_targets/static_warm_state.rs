//! What an elastic-static solve leaves for the next evaluation of its compute
//! node: its displacement and, after a direct solve, its factor. Contract:
//! PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C13 and C14.

use std::sync::Arc;

use reify_ir::OpaqueState;
use reify_solver_elastic::CgWarmState;
use reify_solver_elastic::linear_solve::CachedFactor;

/// The rate that prices a factorisation's predicted flops in seconds: what
/// one thread reaches once a factor is large (measured in C14). A constant
/// and not a timing, so equal systems always rank alike.
pub(super) const NOMINAL_FLOPS_PER_SEC: f64 = 1e10;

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

    /// The seconds this state saves the next solve, per byte it holds, which
    /// is the scale the warm-state pool ranks every target's state on; it
    /// evicts the lowest first. A factor saves its factorisation at
    /// [`NOMINAL_FLOPS_PER_SEC`]; a displacement alone counts as one second, as
    /// modal and trajectory states do. `None` for an empty state.
    pub(super) fn cost_per_byte(&self) -> Option<f64> {
        let saved_secs = match &self.factor {
            Some(factor) => factor.estimate().predicted_flops / NOMINAL_FLOPS_PER_SEC,
            None => 1.0,
        };
        let bytes = self.estimated_size_bytes();
        (bytes > 0).then(|| saved_secs / bytes as f64)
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::StaticWarmState;

    fn iterate_alone(n_dofs: usize) -> StaticWarmState {
        StaticWarmState::new(Arc::new(vec![0.5; n_dofs]), None)
    }

    #[test]
    fn an_iterate_alone_weighs_its_entries_and_costs_one_over_that() {
        let state = iterate_alone(6);
        assert_eq!(state.cost_per_byte(), Some(1.0 / 48.0));
        assert_eq!(state.into_opaque_state().estimated_size_bytes(), 48);
    }

    #[test]
    fn an_empty_iterate_has_no_cost() {
        let state = iterate_alone(0);
        assert_eq!(state.cost_per_byte(), None);
        assert_eq!(state.into_opaque_state().estimated_size_bytes(), 0);
    }
}
