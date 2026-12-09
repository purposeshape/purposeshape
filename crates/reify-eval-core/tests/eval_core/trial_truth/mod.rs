//! A trial is the truth about the supposed design (statement T3), walked
//! exhaustively over small designs: for every filling of a few templates,
//! every substitution over a small domain and every path read through a
//! logging view-opener, each read gives what a fresh core with no view
//! answers on the snapshot edited to hold what the trial supposed (K1);
//! a read flagged "did not depend" gives the surrounding state's answer
//! (K2); and the flag says "depended" exactly where the trial's
//! working-out reached a supposed place (K3, K4). The gate walks each
//! family at the gate's extent; `trial_truth_wider`, by hand, walks
//! further.
//! What it covers, its bounds and how to read a failure:
//! .claude/skills/eval-core-trial-truth/SKILL.md.

pub(crate) mod families;
pub(crate) mod gate;
mod judge;
mod oracle;
mod problem;
mod reached;
mod reading;
mod route;
pub(crate) mod template;
mod walk;
