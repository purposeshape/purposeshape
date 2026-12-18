//! An answer in words, as a failure prints it.

use reify_eval_instances::{
    AnswerFailure, Class, GroupCounts, HostAnswer, SummaryAnswer, VerdictAnswer,
};
use reify_ir::Value;

use crate::asked::Asked;

/// `answer` as a failure prints it: a value as the language writes it, a
/// verdict by its state and class, a summary by what each group counts.
pub fn said(answer: &Asked) -> String {
    match answer {
        Err(error) => format!("no answer ({error})"),
        Ok(HostAnswer::Absent) => "absent".to_owned(),
        Ok(HostAnswer::Present) => "present".to_owned(),
        Ok(HostAnswer::Value(value)) => value.to_string(),
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => "satisfied".to_owned(),
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => "violated".to_owned(),
        Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(class))) => {
            format!("undetermined, {}", class_name(*class))
        }
        Ok(HostAnswer::Summary(summary)) => summary_said(summary),
        Ok(HostAnswer::Failed(AnswerFailure::Cycle)) => "the failure cycle".to_owned(),
        Ok(HostAnswer::Failed(AnswerFailure::Blocked)) => "the failure blocked".to_owned(),
        Ok(HostAnswer::Failed(AnswerFailure::Limit)) => "the failure limit".to_owned(),
        Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class))) => {
            format!("presence undetermined, {}", class_name(*class))
        }
        Ok(other) => format!("{other:?}"),
    }
}

/// Each of `values` as the language writes it.
pub fn values_said(values: &[Value]) -> String {
    let written: Vec<String> = values.iter().map(ToString::to_string).collect();
    written.join(", ")
}

fn class_name(class: Class) -> &'static str {
    match class {
        Class::Partial => "partial",
        Class::Other => "other",
    }
}

/// `summary` as a failure prints it: what each group counts.
pub fn summary_said(summary: &SummaryAnswer) -> String {
    let groups = [
        ("constraints", &summary.constraints),
        ("purposes", &summary.purposes),
        ("arguments", &summary.arguments),
        ("members", &summary.members),
    ];
    let counted: Vec<String> = groups
        .into_iter()
        .filter_map(|(group, counts)| group_said(counts).map(|counts| format!("{group} {counts}")))
        .collect();
    if counted.is_empty() {
        "a summary counting nothing".to_owned()
    } else {
        format!("a summary counting {}", counted.join("; "))
    }
}

/// What `counts` counts, none where it counts nothing.
fn group_said(counts: &GroupCounts) -> Option<String> {
    let counted: Vec<String> = [
        (counts.violated, "violated"),
        (counts.undetermined_partial, "undetermined partial"),
        (counts.undetermined_other, "undetermined other"),
        (counts.failed, "failed"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("{count} {what}"))
    .collect();
    (!counted.is_empty()).then(|| counted.join(", "))
}
