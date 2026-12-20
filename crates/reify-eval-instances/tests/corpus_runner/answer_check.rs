//! Whether one host answer meets one row's form, in the runner's own types
//! (docs/prds/instances-on-the-core.md section 5.8, step 3). A form whose
//! answer no kind gives yet is a mismatch, never a skip. A value row is
//! compared in SI by the value matcher; `no-kind-supplied` is met by either
//! of this crate's failures under that code, `type-argument-unresolved`
//! by the failure of that code, and a bare `not-built-yet` by a solve's
//! failure "not built yet", whatever it names (leaf β, #11835, compares
//! the bare code). A verdict row is met by the
//! verdict's state, `undetermined` by either class; a `presence =
//! "undetermined"` row by a member whose presence is undetermined, of
//! either class; an `undetermined_because` row by an undetermined verdict
//! of that class, or by a member whose presence is undetermined of that
//! class; a summary row by a summary whose three counts, summed over its
//! groups, are the row's.
//!
//! A form of docs/prds/solve-on-the-core.md is a mismatch naming the leaf
//! that compares it (section 12.1 rule 9) until that leaf writes the
//! comparison: the leaf that builds an answer compares it. Each such form
//! has its own arm below, answered by `not_compared_yet`; the leaf replaces
//! its form's arm with the comparison in the change that builds the
//! answer. The words an entry must need for the form are the loader's
//! (expectation.rs, `Form::required_words`), and that leaf leaves them be.
//! A form a leaf compares against more than one answer is not one answer's
//! to meet: `counts` and `ties` rows are compared in `relation_check`
//! (leaf γ₁, #11836), `gap` and `affected_by` rows in `gap_check` (leaf
//! γ₂, #11837), and `measure` rows in `measure_check` (leaf ε₁, #11838).

use reify_eval_instances::{
    AnswerFailure, Class, HostAnswer, InstanceFailure, SolveFailure, Totals, VerdictAnswer,
};

use crate::expectation::{Failure, FailureCode, Form, Presence, UndeterminedClass, Verdict};
use crate::needs::{Need, Owner};
use crate::value_match::value_mismatch;

/// How `answer` misses `form`, as text; none where it meets it. An `open`
/// row is never missed: its answer is not pinned.
pub fn mismatch(form: &Form, answer: &HostAnswer) -> Option<String> {
    let not_yet = |leaf: Owner| not_compared_yet(form, answer, leaf);
    let met = match form {
        Form::Presence(Presence::Present) => matches!(answer, HostAnswer::Present),
        Form::Presence(Presence::Absent) => matches!(answer, HostAnswer::Absent),
        Form::Failure(failure) => match failure_not_compared_by(failure) {
            Some(leaf) => return not_yet(leaf),
            None => failure_met(failure.code, answer),
        },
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
        Form::SameAs(_)
        | Form::Roots(_)
        | Form::Compile
        | Form::CompileError { .. }
        | Form::CompileWarning { .. }
        | Form::CompileClean { .. }
        | Form::NotParsed(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: the runner compares it elsewhere"
            ));
        }
        Form::Decision(decision) if !decision.carried_keys().is_empty() => {
            return not_yet(Need::SolveReport.owner());
        }
        Form::Decision(decision) if !decision.objective_reasons().is_empty() => {
            return not_yet(Need::Objective.owner());
        }
        Form::Decision(_) => return not_yet(Need::Reference.owner()),
        Form::Counts(_) | Form::Ties(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: relation_check compares it against \
                 the relation its owner's `problem` carries"
            ));
        }
        Form::Gap(_) | Form::AffectedBy(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: gap_check compares it against \
                 where the host finds the gap starts, or the relation of the instance holding \
                 its place"
            ));
        }
        Form::Groups(_) => return not_yet(Need::Groups.owner()),
        Form::Measure(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: measure_check compares it against \
                 the measure the host finds beside the constraint's verdict"
            ));
        }
        Form::Report(_) | Form::CountsFailure(_) | Form::Check(_) => {
            return not_yet(Need::SolveReport.owner());
        }
        Form::NotFailed => return not_yet(Need::Objective.owner()),
        Form::Duty(_) => return not_yet(Need::ResultInSolve.owner()),
        Form::Ranks(_) => return not_yet(Need::Objective.owner()),
        Form::Hint(_) => return not_yet(Need::DecidedBelow.owner()),
        Form::Problem(_) => return not_yet(Need::Claim.owner()),
        Form::Identity { .. } => return not_yet(Need::PathArgument.owner()),
    };
    (!met).then(|| format!("expected {form:?}, answered {answer:?}"))
}

/// The mismatch of a row whose form `leaf` compares, until it writes the
/// comparison.
fn not_compared_yet(form: &Form, answer: &HostAnswer, leaf: Owner) -> Option<String> {
    Some(format!(
        "expected {form:?}, answered {answer:?}: leaf {leaf} compares this form, and has not \
         written its comparison yet"
    ))
}

/// The leaf that compares what a failure pins beyond a code compared today,
/// until it writes that comparison: the first of objective, groups and
/// solve-report whose part the row pins. None for a bare code, every one
/// of which is compared today.
fn failure_not_compared_by(failure: &Failure) -> Option<Owner> {
    let parts = [
        (!failure.objectives.is_empty(), Need::Objective),
        (
            failure.task.is_some() || failure.kind.is_some(),
            Need::Groups,
        ),
        (failure.blocked_by.is_some(), Need::SolveReport),
    ];
    parts
        .into_iter()
        .find(|(pinned, _)| *pinned)
        .map(|(_, word)| word.owner())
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
        FailureCode::NotBuiltYet => {
            matches!(
                failure,
                AnswerFailure::Solve(SolveFailure::NotBuiltYet { .. })
            )
        }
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

#[cfg(test)]
mod tests {
    use reify_eval_instances::{
        AnswerFailure, HostAnswer, InstanceFailure, SolveFailure, UnbuiltSolve,
    };
    use reify_eval_source::MemberKind;
    use serde::Deserialize;

    use super::mismatch;
    use crate::expectation::{Expectation, Form};

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    /// The form of one row about `Asm.x`, written `body`.
    fn form(body: &str) -> Form {
        let text = format!("[[expect]]\npath = \"Asm.x\"\n{body}\n");
        toml::from_str::<Rows>(&text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form
    }

    /// The form of one decision row about `Asm.x`.
    fn decision(decision: &str) -> Form {
        form(&format!("decision = {decision}"))
    }

    /// The mismatch of `form` against any answer, which must name `leaf`.
    fn names_leaf(form: &Form, leaf: &str) {
        let message = mismatch(form, &HostAnswer::Present).unwrap_or_else(|| {
            panic!("a row of the solve plan is never met before its leaf compares it")
        });
        assert!(
            message.contains(&format!("leaf {leaf} compares this form")),
            "the mismatch must name leaf {leaf}, got: {message}"
        );
    }

    #[test]
    fn a_bare_decision_word_of_a_written_objective_is_compared_by_zeta() {
        names_leaf(&decision(r#"{ word = "objectives-conflict" }"#), "#11842");
        names_leaf(
            &decision(r#"{ word = "objective-undetermined" }"#),
            "#11842",
        );
    }

    #[test]
    fn what_settled_a_decided_value_is_compared_by_eta() {
        names_leaf(
            &decision(r#"{ word = "decided", settled_by = { by = "pinned" } }"#),
            "#11843",
        );
    }

    #[test]
    fn a_bare_decided_row_is_compared_by_the_reference() {
        names_leaf(
            &decision(r#"{ word = "decided", value = "3 mm" }"#),
            "#11840",
        );
    }

    #[test]
    fn each_form_of_the_objectives_rulings_names_the_leaf_that_compares_it() {
        for (body, leaf) in [
            (
                r#"ranks = { part = ["Asm.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm", line = "minimize self.t", sense = "minimize" }] }] }"#,
                "#11842",
            ),
            (
                r#"hint = [{ unknown = "Asm.a.t", claim_line = "sub a : Wall { t = auto }" }]"#,
                "#12089",
            ),
            ("problem = { unknowns = [] }", "#12087"),
            (r#"identical_to = "Asm.d""#, "#12085"),
            (r#"not_identical_to = "Asm.d""#, "#12085"),
        ] {
            names_leaf(&form(body), leaf);
        }
    }

    /// Leaf γ₂ (#11837) compares a `gap` row against `Host::gap` and an
    /// `affected_by` row against the relation, in `gap_check`, as
    /// `relation_check` compares `counts` and `ties`: neither is one
    /// answer's to meet. Nor is a `measure` row, which leaf ε₁ (#11838)
    /// compares against `Host::measure` in `measure_check`.
    #[test]
    fn a_gap_or_affected_by_row_is_compared_elsewhere_not_by_one_answer() {
        for body in [
            r#"gap = { starts_at = ["Asm.load"] }"#,
            r#"affected_by = ["Asm.t"]"#,
            r#"measure = "none""#,
        ] {
            let message = mismatch(&form(body), &HostAnswer::Present)
                .unwrap_or_else(|| panic!("one answer never meets {body}"));
            assert!(
                message.contains("not one answer's to meet"),
                "{body}: {message}"
            );
            assert!(!message.contains("compares this form"), "{body}: {message}");
        }
    }

    #[test]
    fn a_bare_not_built_yet_row_is_met_by_a_solve_s_not_built_yet() {
        let row = form(r#"failure = "not-built-yet""#);
        let not_built_yet = HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::Solve,
        }));
        assert_eq!(mismatch(&row, &not_built_yet), None);
        for missed in [
            HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKindSupplied {
                member: MemberKind::Constraint,
                under_guard: false,
            })),
            HostAnswer::Failed(AnswerFailure::Blocked),
        ] {
            assert!(
                mismatch(&row, &missed).is_some(),
                "a bare not-built-yet is not met by {missed:?}"
            );
        }
    }

    #[test]
    fn a_failure_row_pinning_more_than_its_code_names_the_leaf_that_compares_it() {
        for (body, leaf) in [
            (
                r#"failure = { code = "not-built-yet", task = 11864, kind = "an unknown whose presence another unknown of its own group can affect" }"#,
                "#11839",
            ),
            (
                r#"failure = { code = "not-built-yet", objectives = ["minimize self.t"] }"#,
                "#11842",
            ),
            (
                r#"failure = { code = "blocked", blocked_by = "Asm.y" }"#,
                "#11843",
            ),
        ] {
            names_leaf(&form(body), leaf);
        }
    }
}
