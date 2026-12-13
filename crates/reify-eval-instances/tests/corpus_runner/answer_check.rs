//! Whether one host answer meets one row's form, in the runner's own types
//! (docs/prds/instances-on-the-core.md section 5.8, step 3). A form whose
//! answer no kind gives yet is a mismatch, never a skip. A value row is
//! compared in SI by the value matcher; `no-kind-supplied` is met by either
//! of this crate's failures under that code, and `type-argument-unresolved`
//! by the failure of that code. A verdict row is met by the
//! verdict's state, `undetermined` by either class; a `presence =
//! "undetermined"` row by a member whose presence is undetermined, of
//! either class; an `undetermined_because` row by an undetermined verdict
//! of that class, or by a member whose presence is undetermined of that
//! class; a summary row by a summary whose three counts, summed over its
//! groups, are the row's.
//!
//! A form of docs/prds/solve-on-the-core.md is a mismatch naming the leaf
//! that writes its comparison (section 12.1 rule 9) until that leaf does:
//! the leaf that builds an answer compares it.

use reify_eval_instances::{
    AnswerFailure, Class, HostAnswer, InstanceFailure, Totals, VerdictAnswer,
};

use crate::expectation::{FailureCode, Form, Presence, UndeterminedClass, Verdict};
use crate::value_match::value_mismatch;

/// How `answer` misses `form`, as text; none where it meets it. An `open`
/// row is never missed: its answer is not pinned.
pub fn mismatch(form: &Form, answer: &HostAnswer) -> Option<String> {
    if let Some(comparer) = form.comparer() {
        return Some(format!(
            "expected {form:?}, answered {answer:?}: leaf {} compares this form, and has not \
             written its comparison yet",
            comparer.leaf
        ));
    }
    let met = match form {
        Form::Presence(Presence::Present) => matches!(answer, HostAnswer::Present),
        Form::Presence(Presence::Absent) => matches!(answer, HostAnswer::Absent),
        Form::Failure(failure) => failure_met(failure.code, answer),
        Form::Open { .. } => true,
        Form::Value(expected) => match answer {
            HostAnswer::Value(answered) => return value_mismatch(expected, answered),
            _ => false,
        },
        Form::Verdict(expected) => match answer {
            HostAnswer::Verdict(answered) => verdict_met(*expected, *answered),
            _ => false,
        },
        Form::UndeterminedBecause(class) => {
            let class = host_class(*class);
            *answer == HostAnswer::Verdict(VerdictAnswer::Undetermined(class))
                || *answer == HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class))
        }
        Form::Summary(expected) => match answer {
            HostAnswer::Summary(answered) => {
                answered.totals()
                    == Totals {
                        violated: expected.violated,
                        undetermined: expected.undetermined,
                        failed: expected.failed,
                    }
            }
            _ => false,
        },
        Form::Presence(Presence::Undetermined) => matches!(
            answer,
            HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))
        ),
        Form::SameAs(_) | Form::Roots(_) | Form::Compile | Form::CompileError { .. } => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: the runner compares it elsewhere"
            ));
        }
        Form::Decision(_)
        | Form::Counts(_)
        | Form::Ties(_)
        | Form::Gap(_)
        | Form::AffectedBy(_)
        | Form::Groups(_)
        | Form::Measure(_)
        | Form::CountsFailure(_)
        | Form::Report(_)
        | Form::Check(_)
        | Form::DiffersFrom(_)
        | Form::NearPath(_)
        | Form::NotFailed
        | Form::Duty(_) => {
            unreachable!("a form of the solve plan has a comparer, checked above")
        }
    };
    (!met).then(|| format!("expected {form:?}, answered {answer:?}"))
}

fn failure_met(code: FailureCode, answer: &HostAnswer) -> bool {
    let HostAnswer::Failed(failure) = answer else {
        return false;
    };
    match code {
        FailureCode::NoKindSupplied => matches!(
            failure,
            AnswerFailure::Instance(
                InstanceFailure::NoKindSupplied { .. } | InstanceFailure::NotBuilt(_)
            )
        ),
        FailureCode::Cycle => matches!(failure, AnswerFailure::Cycle),
        FailureCode::Blocked => matches!(failure, AnswerFailure::Blocked),
        FailureCode::Limit => matches!(failure, AnswerFailure::Limit),
        FailureCode::TypeArgumentUnresolved => matches!(
            failure,
            AnswerFailure::Instance(InstanceFailure::TypeArgumentUnresolved(_))
        ),
        FailureCode::AmbiguousDeclaration => {
            matches!(failure, AnswerFailure::AmbiguousDeclaration { .. })
        }
        FailureCode::NotBuiltYet => false,
    }
}

fn verdict_met(expected: Verdict, answered: VerdictAnswer) -> bool {
    match expected {
        Verdict::Satisfied => answered == VerdictAnswer::Satisfied,
        Verdict::Violated => answered == VerdictAnswer::Violated,
        Verdict::Undetermined => matches!(answered, VerdictAnswer::Undetermined(_)),
    }
}

fn host_class(class: UndeterminedClass) -> Class {
    match class {
        UndeterminedClass::Partial => Class::Partial,
        UndeterminedClass::Other => Class::Other,
    }
}
