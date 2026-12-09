//! Random sequences of host events over toy designs, checked against a
//! reference interpreter (PRD 5.5, leaf γ): the design model, the
//! interpreter, the cases and the session that runs one on a core.

mod case;
mod charge;
mod child_draws;
mod dependence;
pub(crate) mod design;
mod dropped_shapes;
mod edited_snapshot;
mod edited_trials;
pub(crate) mod expected;
mod faulty;
mod faulty_probe;
mod flag_shapes;
mod fresh;
mod g0;
mod generator;
mod inherited_shapes;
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
mod rng;
pub mod seen;
mod session;
mod shrink;
mod single_view_reads;
mod solve_draws;
mod trials_rested_on;
mod under_r;
mod unfinished_shapes;
