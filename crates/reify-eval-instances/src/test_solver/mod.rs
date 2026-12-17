//! The solver of decision D8 (docs/prds/instances-on-the-core.md 5.6),
//! compiled for tests only: under `cfg(test)` and under the `test-solver`
//! feature, which only this crate's own dev-dependency turns on so that the
//! corpus runner can load its entries with it.
//!
//! It is the kind of every instance's `/solves` in a table of member kinds
//! filled `with_test_solver`, and tries the values an entry lists for each
//! unknown ([`TestCandidates`]), a snapshot input. Its solve reads and
//! walks through the public seam of solve-on-the-core 5.1 alone
//! (`before_trial`, `trial_walk`, `decision`; β, #11835), as a solve of the
//! solve crate does; its two small kinds import layers 1 to 3. The host
//! registers its kinds, and nothing here imports the host.

mod candidates;
mod nodes;
mod solve;
mod trial;

pub use candidates::{CandidatesRefusal, TestCandidates};
pub(crate) use nodes::{CandidatesKind, DecisionKind};
#[cfg(test)]
pub(crate) use solve::Decisions;
pub(crate) use solve::TestSolveKind;
