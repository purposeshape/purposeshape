//! Facade over runtime values: the `Value` type with its comparison and rendering impls,
//! and the value-level vocabulary beside it (selectors, geometry descriptions, sampled fields,
//! number formatting, evaluation status, keyed members).

mod compare;
mod display;
mod display_number;
mod eval_status;
mod geometry_description;
mod keyed_member;
mod sampled_field;
mod selector;
mod set_members;
mod stdlib_result;
#[cfg(test)]
mod test_fixtures;
mod value_type;

pub use display_number::*;
pub use eval_status::*;
pub use geometry_description::*;
pub use keyed_member::*;
pub use sampled_field::*;
pub use selector::*;
pub use set_members::*;
pub use value_type::*;
