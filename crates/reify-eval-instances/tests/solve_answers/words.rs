//! What a host's answer says, in the short words a broken duty's message
//! and a case's line print.

use reify_eval_instances::{DecisionAnswer, HostAnswer, ReasonAnswer};

use crate::solver::Answered;

pub fn answered(answer: &Answered) -> String {
    match answer {
        Ok(HostAnswer::Decision(decided)) => decision(decided),
        Ok(HostAnswer::Value(value)) => format!("the value {value}"),
        Ok(HostAnswer::Summary(summary)) => format!("the summary {:?}", summary.totals()),
        Ok(HostAnswer::Failed(failure)) => format!("the failure {failure:?}"),
        other => format!("{other:?}"),
    }
}

pub fn decision(answer: &DecisionAnswer) -> String {
    match answer {
        DecisionAnswer::Decided { value, .. } => format!("decided {value}"),
        DecisionAnswer::NotDecided(reason) => reason_words(reason),
    }
}

fn reason_words(reason: &ReasonAnswer) -> String {
    match reason {
        ReasonAnswer::NoValueFits { .. } => "no value fits".to_owned(),
        ReasonAnswer::NotUnique { shown } => {
            let [first, second] = shown.as_ref();
            format!("not unique, shown {first} and {second}")
        }
        ReasonAnswer::NoneFound { stopped_by, .. } => format!("none found ({stopped_by:?})"),
        ReasonAnswer::PresenceUndetermined { guard, .. } => {
            format!("presence undetermined (guard {guard:?})")
        }
        ReasonAnswer::ObjectivesConflict { rank, .. } => {
            format!("objectives conflict, rank {rank}")
        }
        ReasonAnswer::ObjectiveUndetermined { rank, .. } => {
            format!("objective undetermined, rank {rank}")
        }
    }
}
