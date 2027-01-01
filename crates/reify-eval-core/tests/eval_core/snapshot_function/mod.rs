//! Answers are a function of the snapshot, and of nothing else, walked
//! exhaustively over small designs: every sequence of a host's moves up to
//! a bound (requests opened, left unfinished, ended and replaced, under
//! budgets or none; turns, waits and runs; edits in a row; snapshot values
//! dropped), on the real core, each answer it tells compared with the
//! reference interpreter of `sequences`, which shares no code with it.
//! What it covers, its bounds and how to read a failure:
//! .claude/skills/eval-core-snapshot-function/SKILL.md.

mod account;
mod driver;
mod families;
mod family;
mod fresh;
pub(crate) mod gate;
pub(crate) mod gate_runs;
mod gate_runs_tests;
mod gate_tests;
mod gate_walk;
mod id_order;
mod judge;
mod meaning;
pub(crate) mod merging;
pub(crate) mod moves;
mod reached;
mod released;
mod runs;
mod session;
mod sessions;
mod started_again;
mod work;
