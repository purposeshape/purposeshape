//! The check that a trial is the truth about the supposed design
//! (statement T3), a bounded exhaustive walk over small designs: for every
//! filling of a few templates, every substitution over a small domain and
//! every path read through a view-opener that logs its reads, on several
//! routes of host calls and with its views held one at a time or together,
//! each read gives what a fresh core with no view answers on the snapshot
//! edited to hold what the trial supposed (K1); a read flagged "did not
//! depend" gives the surrounding state's answer (K2); and the flag says
//! "depended" exactly where the reference's trace finds the read depended,
//! by the rule of contract 6, "What "depended" means" (K3, K4). Where the
//! opener is a solve whose parts take its decision, the decision is the
//! one the edited snapshots give (K6), and
//! once it decides, the real design holds its constraints (K7) and is what
//! the accepted trial supposed and saw (K8, K9); where it is a probe, the
//! trials leave no trace in the real design. Beside the templates, a few
//! fixed designs: an opener whose unknown names no place of its own, a
//! solve reached again under its own view, and a view supposing absent or
//! a failure.
//!
//! The gate walks each family at the gate's extent; `trial_truth_wider`
//! walks the templates further, in the offline deep-test lane and by hand.
//! What it covers, its bounds and how to read a failure:
//! .claude/skills/eval-core-trial-truth/SKILL.md.

pub(crate) mod extents;
pub(crate) mod families;
mod fixed;
pub(crate) mod gate;
pub(crate) mod gate_walk;
mod judge;
mod mismatch;
mod openers;
mod oracle;
mod problem;
pub(crate) mod reached;
mod reading;
mod route;
mod shown_to_fail;
mod solve_judge;
pub(crate) mod template;
mod walk;
