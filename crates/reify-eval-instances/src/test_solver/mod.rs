//! The solver of decision D8 (docs/prds/instances-on-the-core.md 5.6),
//! compiled for tests only: under `cfg(test)` and under the `test-solver`
//! feature, which only this crate's own dev-dependency turns on so that the
//! corpus runner can load its entries with it.
//!
//! It is the kind of every instance's `/solves` in a table of member kinds
//! filled `with_test_solver`, and tries the values an entry lists for each
//! unknown ([`TestCandidates`]), a snapshot input. Its kinds import layers 1
//! to 3 only; the host registers them, and nothing here imports the host.

mod candidates;
mod nodes;
mod solve;
mod trial;

pub use candidates::{CandidatesRefusal, TestCandidates};
pub(crate) use nodes::{CandidatesKind, DecisionKind};
pub(crate) use solve::TestSolveKind;
