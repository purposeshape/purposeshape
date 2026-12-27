//! The bench: every adverse design of
//! docs/prds/evaluation-core-one-cheap-look.designs.md in the merge gate,
//! before any rule changes (PRD decision D11). Each design is written from
//! its row of that file and run at three sizes a factor of ten apart.
//! Every test first asserts that each answer told to the edited snapshot's
//! request is a fresh core's, at every size; then it asserts the row's
//! bound, or, where main does not meet it, the growth main shows, pinned
//! with the task that owns it. A later leaf flips a pinned figure to the
//! bound it meets; it deletes no test.
//!
//! Layout: bench.rs is the one harness every group uses (a design, how
//! its core is built, what the edited snapshot costs, and the expectation
//! of each count); kinds.rs holds the toy kinds only the bench uses, which
//! the bench's own core registers; branch.rs holds the branch and its
//! picker that groups B and D both build on; narrowed.rs holds the
//! narrowed-demand designs of task #12070, built in narrowed_designs.rs
//! beside S3 of group A, which the timing harness shares; each
//! other module holds the designs of one group of the designs file. The
//! boundary scenarios of `cheap_look` build on bench.rs, kinds.rs and
//! branch.rs too, none of which holds a test.

pub(crate) mod bench;
mod beside_a_wait;
mod bookkeeping;
pub(crate) mod branch;
mod branch_left;
mod costly_waits;
mod from_review;
pub(crate) mod kinds;
mod narrowed;
pub(crate) mod narrowed_designs;
mod nothing_costly;
