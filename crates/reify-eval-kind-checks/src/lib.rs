//! The two checks every node kind of the evaluation core must pass, offered
//! to each crate that writes kinds: the two-places test of
//! docs/evaluation-core-contract.md 5.4 (O3: a result does not depend on
//! where the node sits) and the order check of 2.2 O6 (an answer does not
//! depend on the order of requests).
//!
//! This crate names only public items of reify-eval-core.

mod coverage;
mod fresh;
mod second_place;

pub use coverage::{Coverage, every_kind_has_one_entry};
pub use fresh::{Answered, FreshMismatch, Order, fresh_check, order_check};
pub use second_place::{Placed, SecondPlaceMismatch, fresh_evaluation, same_evaluation};
