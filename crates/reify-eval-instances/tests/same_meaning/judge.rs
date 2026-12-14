//! Whether two programs' answers are alike in each thing a pair holds of
//! them, apart from what its law leaves out.

use std::collections::BTreeSet;

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    AnswerFailure, BodyRuns, GroupCounts, HostAnswer, SummaryAnswer, VerdictAnswer,
};

use crate::asked::{Asked, Run};
use crate::pair::{Held, LeftOut, Pair};
use crate::said::said;

/// One program of a pair, as one host answered it.
pub struct Side<'r> {
    pub default_roots: &'r [String],
    pub run: &'r Run,
}

/// Each thing `pair` holds that the answers of `left` and `right` break, in
/// words.
///
/// # Panics
///
/// If `pair` holds that both programs run the same bodies while the right
/// is asked for things the left has not.
pub fn broken(pair: &Pair, left: &Side, right: &Side) -> Vec<String> {
    let same_body_runs = pair
        .held
        .iter()
        .any(|held| matches!(held, Held::SameBodyRuns));
    assert!(
        !same_body_runs || pair.left_out.added_cells.is_empty(),
        "{}: the pair adds things the right program is asked for, so the two programs' body \
         runs do not correspond and it cannot hold that they are the same",
        pair.what
    );
    pair.held
        .iter()
        .filter_map(|held| match held {
            Held::Alike {
                left: at_left,
                right: at_right,
            } => {
                let added = added_failures(at_right, &pair.left_out, right.run);
                let (was, is) = (left.run.at(at_left), right.run.at(at_right));
                (!alike(was, is, &pair.left_out, added)).then(|| {
                    let beside = if added > 0 {
                        format!(
                            ", where it should count {added} more failed members: the cells \
                             the right program adds that failed"
                        )
                    } else {
                        String::new()
                    };
                    format!(
                        "`{at_left}` is {} in the left program, but `{at_right}` is {} in the \
                         right{beside}",
                        said(was),
                        said(is)
                    )
                })
            }
            Held::Together { each, whole } => {
                let parts: Vec<&Asked> = each.iter().map(|path| left.run.at(path)).collect();
                let together = together(&parts);
                let is = right.run.at(whole);
                (together != state(is)).then(|| {
                    let parts: Vec<String> = parts.iter().map(|part| said(part)).collect();
                    format!(
                        "the left program's verdicts ({}) are together {together:?}, but \
                         `{whole}` is {} in the right",
                        parts.join("; "),
                        said(is)
                    )
                })
            }
            Held::SameDefaultRoots { renamed } => {
                let mut expected: Vec<String> = left
                    .default_roots
                    .iter()
                    .map(|root| {
                        renamed
                            .iter()
                            .find(|(from, _)| from == root)
                            .map_or(root.clone(), |(_, to)| to.clone())
                    })
                    .collect();
                expected.sort();
                (expected != right.default_roots).then(|| {
                    format!(
                        "the left program's default roots are {:?}, but the right's {:?}",
                        left.default_roots, right.default_roots
                    )
                })
            }
            Held::NoMoreSolves => {
                let (was, is) = (left.run.solves(), right.run.solves());
                (is > was)
                    .then(|| format!("the right program ran {is} solve bodies, the left {was}"))
            }
            Held::SameBodyRuns => {
                let differing = differing_runs(&left.run.body_runs, &right.run.body_runs);
                (!differing.is_empty()).then(|| {
                    format!(
                        "the two programs ran other bodies: {}",
                        differing.join("; ")
                    )
                })
            }
        })
        .collect()
}

/// Each kind whose bodies ran a different number of times in `left` and
/// in `right`, in words.
fn differing_runs(left: &BodyRuns, right: &BodyRuns) -> Vec<String> {
    let kinds: BTreeSet<&'static str> = left
        .by_kind()
        .chain(right.by_kind())
        .map(|(kind, _)| kind)
        .collect();
    kinds
        .into_iter()
        .filter_map(|kind| {
            let (was, is) = (left.of_kind(kind), right.of_kind(kind));
            (was != is).then(|| format!("{kind}: {was} in the left, {is} in the right"))
        })
        .collect()
}

/// Each path of `paths` that `first` and `again`, two hosts asked in
/// different orders for one program, answer differently, in words.
pub fn differing_by_order(paths: &[&InstancePath], first: &Run, again: &Run) -> Vec<String> {
    paths
        .iter()
        .filter(|path| first.at(path) != again.at(path))
        .map(|path| {
            format!(
                "`{path}` is {} asked in order, but {} asked in reverse",
                said(first.at(path)),
                said(again.at(path))
            )
        })
        .collect()
}

/// Whether the left answer `was` and the right answer `is` are alike, apart
/// from what `left_out` leaves out, where the right summary also counts
/// `added_failures` failed cells the left program has not.
fn alike(was: &Asked, is: &Asked, left_out: &LeftOut, added_failures: u32) -> bool {
    match (was, is) {
        (Ok(HostAnswer::Summary(was)), Ok(HostAnswer::Summary(is))) => {
            let mut expected = *was;
            expected.members.failed += added_failures;
            counted(&expected, left_out) == counted(is, left_out)
        }
        (
            Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))),
            Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))),
        )
        | (
            Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))),
            Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))),
        ) if left_out.class => true,
        _ => was == is,
    }
}

/// A summary's counts as a law compares them: group by group, the
/// undetermined of both classes together where the class is left out.
fn counted(summary: &SummaryAnswer, left_out: &LeftOut) -> [[u32; 4]; 4] {
    let group = |counts: &GroupCounts| {
        if left_out.class {
            [
                counts.violated,
                counts.undetermined_partial + counts.undetermined_other,
                0,
                counts.failed,
            ]
        } else {
            [
                counts.violated,
                counts.undetermined_partial,
                counts.undetermined_other,
                counts.failed,
            ]
        }
    };
    [
        group(&summary.constraints),
        group(&summary.purposes),
        group(&summary.arguments),
        group(&summary.members),
    ]
}

/// How many of the cells `left_out` says the right program adds lie under
/// the instance whose summary `summary` is, and failed in `right`.
fn added_failures(summary: &InstancePath, left_out: &LeftOut, right: &Run) -> u32 {
    let Some((PathStep::Summary, instance)) = summary.steps().split_last() else {
        return 0;
    };
    let failed = left_out
        .added_cells
        .iter()
        .filter(|cell| cell.root() == summary.root() && cell.steps().starts_with(instance))
        .filter(|cell| matches!(right.at(cell), Ok(HostAnswer::Failed(_))))
        .count();
    u32::try_from(failed).expect("a pair adds fewer than u32::MAX cells")
}

/// A verdict's state with its class left out, or that the verdict failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Satisfied,
    Violated,
    Undetermined,
    Failed,
    /// No verdict and no failure: the path holds something else.
    NoVerdict,
}

fn state(answer: &Asked) -> State {
    match answer {
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => State::Satisfied,
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => State::Violated,
        Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(_))) => State::Undetermined,
        Ok(HostAnswer::Failed(_)) => State::Failed,
        _ => State::NoVerdict,
    }
}

/// The verdict of a conjunction of `parts`: failed if any failed, since a
/// failure is never absorbed; else violated if any is; else undetermined if
/// any is; else satisfied.
fn together(parts: &[&Asked]) -> State {
    let states: Vec<State> = parts.iter().map(|part| state(part)).collect();
    [
        State::NoVerdict,
        State::Failed,
        State::Violated,
        State::Undetermined,
    ]
    .into_iter()
    .find(|state| states.contains(state))
    .unwrap_or(State::Satisfied)
}
