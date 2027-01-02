//! What the second output tells a solve from source alone
//! (docs/prds/instances-on-the-core.md section 5.6), seen through its one
//! entry, `compile_entry`: one module per module of the crate it tests.

#[path = "../common/argument_texts.rs"]
mod argument_texts;
#[path = "../common/mod.rs"]
mod common;
#[path = "../common/members.rs"]
mod members;

mod auto_placement;
mod can_read;
mod decided_below;
mod derived_sub;
mod free_auto_value;
mod inert_objective;
mod instance_making;
mod objective_reports;
mod path_arguments;
mod repeated_assignments;
mod sub_placement;
mod tradeoff_objective;
mod unit;
mod unknowns;
