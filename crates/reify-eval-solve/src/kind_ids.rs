//! The ids of this crate's kinds, public so that a reader names a kind by
//! its id rather than by its text: the corpus runner's two-places check
//! and scenario I2 count body runs by them.

use reify_eval_core::KindId;

/// The planning node at an instance's `solves`: its groups.
pub const PLANNING: KindId = KindId("solve.planning");
/// A group's solve, below the planning node.
pub const SOLVE: KindId = KindId("solve.solve");
/// An unknown's decision node, below the planning node: its solve's
/// decision for it.
pub const DECISION: KindId = KindId("solve.decision");
/// A group's report node, below the planning node: its solve's report.
pub const REPORT: KindId = KindId("solve.report");
