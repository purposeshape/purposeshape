//! The bindings a purpose instance's subjects are read through (design
//! decision 6). A purpose's units are compiled once, at its declaration, but
//! each application binds its subjects to places of its own, so a unit reads
//! a subject through a binding and never through a place it carries. Each
//! subject is its own binding, named here and nowhere else; the prefix keeps
//! the name apart from [`crate::declarations::SUBJECT`], the member a
//! `constrained` node is about.
//!
//! A purpose instance also holds the names of its subjects, a constant
//! ([`SUBJECT_NAMES`]), so every node it declares that runs a unit is
//! passed each subject's binding on, and those names with them, which a
//! forall block reads to pass them on to its constraints in turn
//! ([`pass_on`]). Every other instance holds none and passes nothing.

use reify_core::PathName;
use reify_eval_core::{Binding, Declaration, Hash128, Input, Ref};

use crate::content::content_of;

/// The names of a purpose instance's subjects, a constant its declaration
/// holds.
pub(crate) const SUBJECT_NAMES: &str = "purpose_subjects";

/// The names of the subjects a node is passed, in the order the purpose
/// declares them; none outside a purpose instance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct SubjectNames(Vec<PathName>);

impl SubjectNames {
    /// No subject: what every node outside a purpose instance is passed.
    #[cfg(test)]
    pub(crate) const NONE: &'static SubjectNames = &SubjectNames(Vec::new());

    pub(crate) fn new(names: Vec<PathName>) -> Self {
        Self(names)
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// The binding the subject `subject` of a purpose instance is read through.
pub(crate) fn binding(subject: &PathName) -> String {
    format!("purpose_subject.{}", subject.as_str())
}

/// `declaration`, of a node that runs a unit, passed on each of the
/// subjects `names` names, and those names; unchanged where there is none.
pub(crate) fn pass_on(declaration: Declaration, names: &SubjectNames) -> Declaration {
    if names.0.is_empty() {
        return declaration;
    }
    names.0.iter().fold(
        declaration.bind(SUBJECT_NAMES, Binding::Passed(Ref::binding(SUBJECT_NAMES))),
        |declaration, name| {
            let binding = binding(name);
            declaration.bind(binding.clone(), Binding::Passed(Ref::binding(binding)))
        },
    )
}

/// The names `names` as the constant a purpose instance's declaration
/// holds.
pub(crate) fn names_constant(names: &SubjectNames) -> Binding {
    Binding::Constant(Input::of(names.clone(), names.content()))
}
