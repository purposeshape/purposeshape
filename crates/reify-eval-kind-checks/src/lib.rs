//! The two checks every node kind of the evaluation core must pass, offered
//! to each crate that writes kinds: the two-places test of
//! docs/evaluation-core-contract.md 5.4 (O3: a result does not depend on
//! where the node sits) and the order check of 2.2 O6 (an answer does not
//! depend on the order of requests).
//!
//! Beside them, [`choices`] and [`orders`] offer the walk of every order the
//! core can take ready work in (contract 10), for a check that every
//! demanded path is answered, and answered the same, whatever that order
//! (statement T4 of the model-checking catalogue).
//!
//! This crate names only public items of reify-eval-core.

pub mod choices;
pub mod orders;

mod coverage;
mod fresh;
mod one_per_request;
mod place;
mod second_place;
mod two_places;

pub use coverage::{Coverage, every_kind_has_one_entry};
pub use fresh::{Answered, FreshMismatch, Order, fresh_check, order_check};
pub use one_per_request::{At, OnePerRequest};
pub use place::{Place, PlaceMembers, place};
pub use second_place::{Placed, SecondPlaceMismatch, fresh_evaluation, same_evaluation};
pub use two_places::{Diverged, Entry, Mismatch, Unrelated, check, same_as};
