//! The bindings a purpose instance's subjects are read through (design
//! decision 6). A purpose's units are compiled once, at its declaration, but
//! each application binds its subjects to places of its own, so a unit reads
//! a subject through a binding and never through a place it carries. Each
//! subject is its own binding, named here and nowhere else; the prefix keeps
//! the name apart from [`crate::declarations::SUBJECT`], the member a
//! `constrained` node is about.

use reify_core::PathName;

/// The binding the subject `subject` of a purpose instance is read through.
pub(crate) fn binding(subject: &PathName) -> String {
    format!("purpose_subject.{}", subject.as_str())
}
