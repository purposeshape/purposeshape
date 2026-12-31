//! The evaluator adapter (PRD 5.5): a unit evaluated in rounds over the
//! answers its reads have so far, and driven to its end on the core.

pub(crate) mod drive;
mod call;
mod make;
pub(crate) mod open;
mod progress;
mod reader;
pub(crate) mod roots;
mod rounds;
mod state_tests;
#[cfg(test)]
mod round_reads;
mod unbuilt;

// The walk of a design under every order of ready work holds the rounds its
// longest unit takes (`host::rounds_in_every_order`).
#[cfg(test)]
pub(crate) use progress::take_most_rounds;

// The one map from a unit's reference to the core ref it reads, relative
// to its node's bindings: the flat problem (solve-on-the-core κ₁ #11846)
// places each reference by it, and asks `crate::placed_read` which reads
// are placed with `walked`, as the adapter hands it in itself; the placed
// reads' tests reach a placement the same way. The flat problem also asks
// the census of units the engine does not build, and marks a unit it
// refuses as not plain (#13040).
pub(crate) use reader::{core_ref, walked};
pub(crate) use unbuilt::census;
