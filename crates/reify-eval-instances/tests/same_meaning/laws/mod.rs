//! The list of the rewrites: each law is one way of writing a design
//! otherwise that the rulings say changes no answer. A law's module says
//! what the two ways are, how the paths of one map to the paths of the
//! other, what the law leaves out, and what its pairs vary.
//!
//! | Entry | Law | Module |
//! |---|---|---|
//! | I1 | naming a structure value | `naming_a_value` |
//! | I2 | naming an unknown; a sub's call form and its braces form | `naming_an_unknown` |
//! | I3 | a function call, or its body written out | `function_call` |
//! | I4 | a subexpression extracted into a `let` | `extracted_let` |
//! | I6 | a constraint in a sub's braces, or in a copy of the definition | `braces_constraint` |
//! | I7 | operand order | `operand_order` |
//! | I8 | a guard, however it is spelled | `guard_spelling` |
//! | I9 | member order, definition order and renaming | `member_order` |
//! | I10 | a quantifier, or its unrolled form | `quantifier` |
//! | I11 | a recursion, or its levels written out | `recursion` |
//! | I12 | nothing outside an instance steers it | `outside_an_instance` |
//! | I13 | a purpose changes no value | `added_purpose` |
//! | I14 | a member under a false guard changes nothing outside itself | `false_guard` |
//! | I15 | adding a member nobody reads changes nothing | `unread_member` |
//! | I16 | a constraint that does not bear leaves the rest stable | `added_constraint` |
//! | C2 | a value of equal content made another way | `equal_content` |
//!
//! I5, one instance in any role, compares places of one program and counts
//! body runs, so it is not a pair of programs: `crate::places` walks it.

pub mod added_constraint;
pub mod added_purpose;
pub mod braces_constraint;
pub mod equal_content;
pub mod extracted_let;
pub mod false_guard;
pub mod function_call;
pub mod guard_spelling;
pub mod member_order;
pub mod naming_a_value;
pub mod naming_an_unknown;
pub mod operand_order;
pub mod outside_an_instance;
pub mod quantifier;
pub mod recursion;
pub mod unread_member;

use crate::pair::Pair;
use crate::reached::Reach;

pub struct Law {
    /// The catalogue's entry.
    pub entry: &'static str,
    pub name: &'static str,
    /// Every pair the law is walked over.
    pub pairs: fn() -> Vec<Pair>,
    /// What its pairs must reach, or a pass says nothing.
    pub must_reach: &'static [Reach],
}
