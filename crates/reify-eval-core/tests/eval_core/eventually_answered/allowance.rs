//! What a request of a walk may spend, and how the core may end it.

use std::fmt;

use reify_eval_core::{Budget, RequestError};

use crate::ticking::{Ticking, lasting};

/// More than any run spends of a budget of either sort.
pub const ENDLESS: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allowance {
    Unlimited,
    /// So many ticks of a clock of its own, each reading of which is one
    /// tick after the last. The core reads it before each step.
    Ticks(u32),
    /// So many paths worked out while it waits for them.
    Paths(u32),
}

impl Allowance {
    pub fn budget(self) -> Budget {
        match self {
            Allowance::Unlimited => Budget::unlimited(),
            Allowance::Ticks(ticks) => Ticking::per_reading().budget(ticks),
            Allowance::Paths(paths) => Budget::paths(paths.into()),
        }
    }

    /// The one error the core may end the request with; none where its
    /// budget never runs out.
    pub fn ending(self) -> Option<RequestError> {
        match self {
            Allowance::Unlimited | Allowance::Ticks(ENDLESS) | Allowance::Paths(ENDLESS) => None,
            Allowance::Ticks(ticks) => Some(RequestError::TimeBudgetExhausted {
                budget: lasting(ticks),
            }),
            Allowance::Paths(paths) => Some(RequestError::PathsBudgetExhausted {
                budget: paths.into(),
            }),
        }
    }

    /// Whether it lets the core begin work for the request.
    pub fn lets_work_begin(self) -> bool {
        !matches!(self, Allowance::Ticks(0) | Allowance::Paths(0))
    }
}

impl fmt::Display for Allowance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Allowance::Unlimited => f.write_str("no budget"),
            Allowance::Ticks(ENDLESS) => f.write_str("a time budget that never runs out"),
            Allowance::Ticks(ticks) => write!(f, "a time budget of {ticks} ticks"),
            Allowance::Paths(ENDLESS) => f.write_str("a paths budget that never runs out"),
            Allowance::Paths(paths) => write!(f, "a budget of {paths} paths"),
        }
    }
}
