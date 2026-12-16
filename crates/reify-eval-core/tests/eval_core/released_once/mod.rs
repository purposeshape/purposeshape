//! The check that what a result holds inside a resource is released once,
//! on that resource's thread, after its last holder lets go, and is never
//! used after (statement T10), judged from a world's record of what
//! happens to the things its resources make (`held_record`).
//!
//! `rules` holds the rules of a reading; `holders` walks every order in
//! which the named holders of one box let go, judged also by Q7 against
//! the model `held_by`; `in_flight` walks the host's moves while a node of
//! `carries` holds its boxes in flight, guarded by the walk's own model
//! `flight`; `past_core` drops the core with holders left outside it;
//! `dead` kills the kernel; `reach` hands a box to another core inside and
//! outside its reach, and holds finding F1 in place; `two_resources` puts a
//! second resource type beside the toy kernel; `gate` runs each walk and
//! fails on a breach or on a count it must reach left at zero;
//! `bookkeeping` walks the executor's own bookkeeping (B1 to B4) with the
//! kinds of `stamped`, guarded by its ledger `ledger` and judged by
//! `run_rules`; `choices` enumerates every sequence of a walk's moves;
//! `shown_to_fail` shows the rules failing inside the test binary.
//!
//! What each rule says is in `rules::Rule::says` and
//! `run_rules::RunRule::says`.
//! What the check covers, its bounds, finding F1 and how to read a failure:
//! .claude/skills/eval-core-released-once/SKILL.md.

mod bookkeeping;
mod breached;
mod carries;
mod choices;
mod dead;
mod flight;
mod gate;
mod held_as_named;
mod held_by;
mod holders;
mod in_flight;
mod ledger;
mod past_core;
mod reach;
mod reached;
pub mod rules;
mod run_rules;
mod shown_to_fail;
mod stamped;
mod two_resources;
