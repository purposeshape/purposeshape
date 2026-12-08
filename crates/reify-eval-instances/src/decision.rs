//! What a solve decided for one unknown (PRD 5.6, the `solves` seam): a
//! value, or no value with the solve's own reason, a description of a type
//! the solve design chooses (#10610), so this crate enumerates no reason.
//! A solve answers one at `<owner>/solves/<unknown step>`, and an unknown's
//! cell reads it there.
//!
//! What a reader of the unknown sees is mapped here, once
//! ([`Decision::cell_result`]), so the unknown's cell and a parameter given
//! an argument under a guard that is false read a decision alike without
//! one kind importing the other.
//!
//! Only a solve makes a decision, and the one solve built is the test
//! solver, so outside tests no decision and no reason is constructed.

use std::any::{Any, type_name};

use reify_eval_core::{Description, Hash128};
use reify_ir::Value;

use crate::cause::Undefined;
use crate::cell_result::CellResult;
use crate::content::content_of;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    not(any(test, feature = "test-solver")),
    expect(dead_code, reason = "only a solve makes a decision")
)] // debt: task 10610
pub(crate) enum Decision {
    Decided(Value),
    NotDecided(Reason),
}

/// Why a solve decided no value: its own description, and that
/// description's content and type, which the core keeps to itself.
#[derive(Debug, Clone)]
pub(crate) struct Reason {
    description: Description,
    of_type: &'static str,
    content: Hash128,
}

impl Reason {
    /// `reason`, of content `content` as its solve gives it.
    #[cfg_attr(
        not(any(test, feature = "test-solver")),
        expect(dead_code, reason = "only a solve gives a reason")
    )] // debt: task 10610
    pub(crate) fn of<T: Any + Send + Sync>(reason: T, content: Hash128) -> Self {
        Self {
            description: Description::of(reason, content),
            of_type: type_name::<T>(),
            content,
        }
    }
}

/// Two reasons are equal where their descriptions are: of one type, with
/// equal content.
impl PartialEq for Reason {
    fn eq(&self, other: &Self) -> bool {
        self.description == other.description
    }
}

impl Eq for Reason {}

impl Decision {
    /// What a reader of the unknown reads: the decided value, or undefined
    /// because the solve found nothing, of class other.
    pub(crate) fn cell_result(&self) -> CellResult {
        match self {
            Decision::Decided(value) => CellResult::new(value.clone(), None, &[]),
            Decision::NotDecided(_) => {
                CellResult::new(Value::Undef, Some(Undefined::solve_found_nothing()), &[])
            }
        }
    }

    #[cfg_attr(
        not(any(test, feature = "test-solver")),
        expect(dead_code, reason = "only a solve's decision kind stores a decision")
    )] // debt: task 10610
    pub(crate) fn content(&self) -> Hash128 {
        match self {
            Decision::Decided(value) => content_of(&("decided", value.content_hash())),
            Decision::NotDecided(reason) => {
                content_of(&("not-decided", reason.of_type, reason.content))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::Value;

    use super::{Decision, Reason};
    use crate::cause::{Cause, Class};
    use crate::content::content_of;

    fn not_decided(why: &'static str) -> Decision {
        Decision::NotDecided(Reason::of(why, content_of(&why)))
    }

    #[test]
    fn a_decided_value_is_read_as_that_value() {
        let decided = Decision::Decided(Value::Int(3));
        let read = decided.cell_result();
        assert_eq!(read.value, Value::Int(3));
        assert_eq!(read.undefined, None);
    }

    #[test]
    fn no_decision_is_read_as_undefined_because_the_solve_found_nothing() {
        let read = not_decided("no candidate held").cell_result();
        assert!(read.value.is_undef());
        let undefined = read.undefined.expect("an undefined value has a cause");
        assert_eq!(*undefined.cause(), Cause::SolveFoundNothing);
        assert_eq!(undefined.class(), Class::Other);
    }

    #[test]
    fn a_decision_s_content_covers_its_value_and_its_reason() {
        let three = Decision::Decided(Value::Int(3));
        assert_eq!(three.content(), Decision::Decided(Value::Int(3)).content());
        assert_ne!(three.content(), Decision::Decided(Value::Int(4)).content());
        let held = not_decided("no candidate held");
        assert_eq!(held.content(), not_decided("no candidate held").content());
        assert_ne!(held.content(), not_decided("undetermined").content());
        assert_ne!(held.content(), three.content());
    }
}
