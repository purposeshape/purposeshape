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

// The placed reads' tests reach a placement as the adapter does; the
// adapter hands `walked` to `crate::placed_read` itself.
#[cfg(test)]
pub(crate) use reader::walked;
