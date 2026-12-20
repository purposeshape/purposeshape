//! What a constraint answers (PRD 5.4): satisfied, violated, or
//! undetermined with why, and the refs it is about, the core refs it read,
//! relative to its own bindings. No measured value and no diagnostics: a
//! constraint's measure is a child of its node (`crate::measure`), which
//! a verdict holds only the subjects it passes on to.

use reify_eval_core::{Hash128, Ref};
use reify_ir::Value;

use crate::cause::Undefined;
use crate::content::content_of;
use crate::subject_bindings::SubjectNames;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Verdict {
    pub(crate) state: VerdictState,
    pub(crate) about: Vec<Ref>,
    /// The subjects a constraint in a purpose instance passes on to its
    /// measure, which reads its names as the constraint does; none
    /// elsewhere, and none for the verdict on arguments.
    pub(crate) subjects: SubjectNames,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum VerdictState {
    Satisfied,
    Violated,
    Undetermined(Undefined),
}

impl Verdict {
    /// The verdict of a Bool unit that evaluated to `value`, undefined as
    /// `undefined` says, having read `about`, passing `subjects` on to its
    /// measure. The second output gives a
    /// constraint a unit only when its expression is typed Bool
    /// (`reify_eval_source`'s `unit.rs::own_unit`), so any other defined
    /// value is an earlier stage's defect: it panics, which the core answers
    /// as a fault.
    pub(crate) fn of(
        value: &Value,
        undefined: Option<Undefined>,
        about: Vec<Ref>,
        subjects: SubjectNames,
    ) -> Self {
        let state = match value {
            Value::Bool(true) => VerdictState::Satisfied,
            Value::Bool(false) => VerdictState::Violated,
            Value::Undef => VerdictState::Undetermined(
                undefined.expect("the rounds give why a value is undefined"),
            ),
            other => panic!("a constraint's unit is typed Bool, but it evaluated to {other:?}"),
        };
        Self {
            state,
            about,
            subjects,
        }
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}
