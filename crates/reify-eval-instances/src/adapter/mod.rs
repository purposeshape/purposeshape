//! The evaluator adapter (PRD 5.5): a unit evaluated in rounds over the
//! answers its reads have so far, and driven to its end on the core.

pub(crate) mod drive;
mod call;
mod make;
pub(crate) mod open;
mod reader;
mod rounds;
mod state_tests;
#[cfg(test)]
mod round_reads;
mod unbuilt;

pub(crate) use reader::walked;
