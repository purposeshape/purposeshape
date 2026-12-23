//! What a walk reached, counted, so that a law which passed because its
//! pairs answered nothing of interest is visible.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_instances::{AnswerFailure, HostAnswer, VerdictAnswer};
use reify_ir::Value;

use crate::asked::Asked;

/// One sort of thing a walk can reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// A cell with a value.
    Defined,
    /// A cell whose value is undefined.
    Undefined,
    Absent,
    Present,
    Satisfied,
    Violated,
    Undetermined,
    Cycle,
    Blocked,
    PresenceUndetermined,
    /// A failure of another sort.
    OtherFailure,
    /// A summary that counts something violated.
    SummaryViolated,
    /// A summary that counts something undetermined.
    SummaryUndetermined,
    /// A summary that counts something failed.
    SummaryFailed,
    /// What an instance tells a solve.
    Problem,
    /// A pair one of whose programs ran a solve.
    Solved,
    /// A thing only the right program has that answered violated, or whose
    /// summary counts something violated: what makes a law about an added
    /// thing bite, since a thing that holds would steer nothing even if it
    /// bore.
    AddedViolated,
    /// A path the two programs answer alike only apart from what their law
    /// leaves out.
    LeftOutApplied,
    /// A path no kind declares a node at.
    NotAskable,
    /// An answer of no sort above.
    Other,
}

impl Reach {
    /// What the left program's answer `answer` reaches.
    pub fn of(answer: &Asked) -> Vec<Reach> {
        match answer {
            Err(_) => vec![Reach::NotAskable],
            Ok(HostAnswer::Absent) => vec![Reach::Absent],
            Ok(HostAnswer::Present) => vec![Reach::Present],
            Ok(HostAnswer::Value(Value::Undef)) => vec![Reach::Undefined],
            Ok(HostAnswer::Value(_)) => vec![Reach::Defined],
            Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => vec![Reach::Satisfied],
            Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => vec![Reach::Violated],
            Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))) => vec![Reach::Undetermined],
            Ok(HostAnswer::Summary(summary)) => {
                let totals = summary.totals();
                [
                    (totals.violated, Reach::SummaryViolated),
                    (totals.undetermined, Reach::SummaryUndetermined),
                    (totals.failed, Reach::SummaryFailed),
                ]
                .into_iter()
                .filter(|(count, _)| *count > 0)
                .map(|(_, reach)| reach)
                .collect()
            }
            Ok(HostAnswer::Problem(_)) => vec![Reach::Problem],
            Ok(HostAnswer::Failed(AnswerFailure::Cycle)) => vec![Reach::Cycle],
            Ok(HostAnswer::Failed(AnswerFailure::Blocked)) => vec![Reach::Blocked],
            Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))) => {
                vec![Reach::PresenceUndetermined]
            }
            Ok(HostAnswer::Failed(_)) => vec![Reach::OtherFailure],
            Ok(
                HostAnswer::Pending(_)
                | HostAnswer::Internal(_)
                | HostAnswer::Decision(_)
                | HostAnswer::Planning(_)
                | HostAnswer::Solve(_)
                | HostAnswer::Report(_)
                | HostAnswer::Bodies(_)
                | HostAnswer::DisplayList(_)
                | HostAnswer::ExportSet(_),
            ) => vec![Reach::Other],
        }
    }

    /// What the right program's answer `answer`, at the path a thing only
    /// it has is asked, reaches.
    pub fn of_added(answer: &Asked) -> Option<Reach> {
        match answer {
            Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => Some(Reach::AddedViolated),
            Ok(HostAnswer::Summary(summary)) if summary.totals().violated > 0 => {
                Some(Reach::AddedViolated)
            }
            _ => None,
        }
    }
}

/// How often a walk reached each sort of thing.
#[derive(Debug, Default)]
pub struct Reached {
    counts: BTreeMap<Reach, u64>,
}

impl Reached {
    pub fn note(&mut self, reach: Reach) {
        *self.counts.entry(reach).or_insert(0) += 1;
    }

    pub fn count(&self, reach: Reach) -> u64 {
        self.counts.get(&reach).copied().unwrap_or(0)
    }

    /// Each of `wanted` the walk never reached.
    pub fn missing(&self, wanted: &[Reach]) -> Vec<Reach> {
        wanted
            .iter()
            .copied()
            .filter(|reach| self.count(*reach) == 0)
            .collect()
    }
}

impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts: Vec<String> = self
            .counts
            .iter()
            .map(|(reach, count)| format!("{reach:?} {count}"))
            .collect();
        f.write_str(&counts.join(", "))
    }
}
