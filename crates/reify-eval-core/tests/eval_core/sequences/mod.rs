//! Random sequences of host events over toy designs, checked against a
//! reference interpreter (PRD 5.5, leaf γ): the design model, the
//! interpreter, the cases and the session that runs one on a core.

pub(crate) mod answer_reads;
mod case;
mod charge;
mod child_draws;
pub(crate) mod dependence;
pub(crate) mod design;
mod dropped_shapes;
pub(crate) mod edited_snapshot;
pub(crate) mod edited_trials;
pub(crate) mod expected;
mod faulty;
mod faulty_probe;
mod flag_shapes;
mod g0;
mod generator;
mod inherited_shapes;
mod kernel_census;
mod limit_chain;
mod limit_shapes;
mod mismatch;
mod nested_draws;
mod nested_shapes;
mod on_trial_draws;
mod order;
mod print;
mod printed_faulty_cell;
mod probe_draws;
mod reach;
mod reduce;
pub(crate) mod reference;
mod released;
mod rng;
pub mod seen;
pub(crate) mod session;
mod shrink;
pub(crate) mod single_view_reads;
mod slow_draws;
mod solve_draws;
mod trials_rested_on;
pub(crate) mod under_r;
mod unfinished_shapes;
mod warm_draws;
mod warm_solve_draws;
mod warm_told;
