//! Whether two programs' answers are alike in each thing a pair holds of
//! them, apart from what its law leaves out.

use std::collections::BTreeSet;

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    AnswerFailure, BodyRuns, Class, GroupCounts, HostAnswer, SummaryAnswer, VerdictAnswer,
};

use crate::asked::{Asked, Run};
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::said::{said, summary_said};

/// One program of a pair, as one host answered it.
pub struct Side<'r> {
    pub default_roots: &'r [String],
    pub run: &'r Run,
}

/// One thing a pair holds that its answers break.
#[derive(Debug)]
pub struct Broken {
    /// How the answers break it, in words, as a failure prints it.
    pub told: String,
    pub differing: Differing,
}

impl Broken {
    fn whole(told: String) -> Self {
        Self {
            told,
            differing: Differing::Whole,
        }
    }
}

/// Where two programs' answers differ, by the parts the judge counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Differing {
    /// The answers as wholes: a value, a verdict, a failure, the default
    /// roots, how many solve bodies ran.
    Whole,
    /// Two summaries held alike, in these groups.
    Groups(Vec<Group>),
    /// The bodies run, of these kinds.
    Kinds(Vec<&'static str>),
}

/// A group of a summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Constraints,
    Purposes,
    Arguments,
    Members,
}

impl Group {
    /// Every group, in the order `counted` gives them.
    const ALL: [Group; 4] = [
        Group::Constraints,
        Group::Purposes,
        Group::Arguments,
        Group::Members,
    ];

    fn name(self) -> &'static str {
        match self {
            Group::Constraints => "constraints",
            Group::Purposes => "purposes",
            Group::Arguments => "arguments",
            Group::Members => "members",
        }
    }
}

/// Each thing `pair` holds that the answers of `left` and `right` break.
///
/// # Panics
///
/// If `pair` holds that both programs run the same bodies but asks them
/// for different paths, since their body runs then do not correspond.
pub fn broken(pair: &Pair, left: &Side, right: &Side) -> Vec<Broken> {
    if pair
        .held
        .iter()
        .any(|held| matches!(held, Held::SameBodyRuns))
    {
        let (asked_left, asked_right) = (pair.left_paths(), pair.right_paths());
        assert!(
            asked_left == asked_right,
            "{}: the pair holds that both programs run the same bodies, but asks the left for \
             {} and the right for {}, so their body runs do not correspond",
            pair.what,
            listed(&asked_left),
            listed(&asked_right)
        );
    }
    pair.held
        .iter()
        .filter_map(|held| match held {
            Held::Alike {
                left: at_left,
                right: at_right,
            } => {
                let added = added_under(at_right, &pair.left_out, right.run);
                let (was, is) = (left.run.at(at_left), right.run.at(at_right));
                (!alike(was, is, &pair.left_out, &added))
                    .then(|| told_apart((at_left, was), (at_right, is), &added, &pair.left_out))
            }
            Held::Together { each, whole } => {
                let parts: Vec<&Asked> = each.iter().map(|path| left.run.at(path)).collect();
                let together = together(&parts);
                let is = right.run.at(whole);
                (together != state(is)).then(|| {
                    let parts: Vec<String> = parts.iter().map(|part| said(part)).collect();
                    Broken::whole(format!(
                        "the left program's verdicts ({}) are together {together:?}, but \
                         `{whole}` is {} in the right",
                        parts.join("; "),
                        said(is)
                    ))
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
                    Broken::whole(format!(
                        "the left program's default roots are {:?}, but the right's {:?}",
                        left.default_roots, right.default_roots
                    ))
                })
            }
            Held::NoMoreSolves => {
                let (was, is) = (left.run.solves(), right.run.solves());
                (is > was).then(|| {
                    Broken::whole(format!(
                        "the right program ran {is} solve bodies, the left {was}"
                    ))
                })
            }
            Held::SameBodyRuns => {
                let (was, is) = (&left.run.body_runs, &right.run.body_runs);
                let kinds = differing_kinds(was, is);
                (!kinds.is_empty()).then(|| {
                    let told: Vec<String> = kinds
                        .iter()
                        .map(|kind| {
                            format!(
                                "{kind}: {} in the left, {} in the right",
                                was.of_kind(kind),
                                is.of_kind(kind)
                            )
                        })
                        .collect();
                    Broken {
                        told: format!("the two programs ran other bodies: {}", told.join("; ")),
                        differing: Differing::Kinds(kinds),
                    }
                })
            }
        })
        .collect()
}

/// `paths`, each in backticks.
fn listed(paths: &[InstancePath]) -> String {
    let listed: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
    listed.join(", ")
}

/// Each kind whose bodies ran a different number of times in `left` and
/// in `right`.
fn differing_kinds(left: &BodyRuns, right: &BodyRuns) -> Vec<&'static str> {
    let kinds: BTreeSet<&'static str> = left
        .by_kind()
        .chain(right.by_kind())
        .map(|(kind, _)| kind)
        .collect();
    kinds
        .into_iter()
        .filter(|kind| left.of_kind(kind) != right.of_kind(kind))
        .collect()
}

/// Each path of `paths` that `first` and `again`, two hosts asked in
/// different orders for one program, answer differently, in words.
pub fn differing_by_order(paths: &[InstancePath], first: &Run, again: &Run) -> Vec<String> {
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
/// `added`, what the things the right program adds come to.
fn alike(was: &Asked, is: &Asked, left_out: &LeftOut, added: &SummaryAnswer) -> bool {
    match (was, is) {
        (Ok(HostAnswer::Summary(was)), Ok(HostAnswer::Summary(is))) => {
            counted(&plus(was, added), left_out) == counted(is, left_out)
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

/// A left answer and a right answer, each at its path, told apart; for two
/// summaries, with what the things the right program adds come to, and the
/// groups in which the right differs from that sum.
fn told_apart(
    (at_left, was): (&InstancePath, &Asked),
    (at_right, is): (&InstancePath, &Asked),
    added: &SummaryAnswer,
    left_out: &LeftOut,
) -> Broken {
    let told = format!(
        "`{at_left}` is {} in the left program, but `{at_right}` is {} in the right",
        said(was),
        said(is)
    );
    let (Ok(HostAnswer::Summary(was)), Ok(HostAnswer::Summary(is))) = (was, is) else {
        return Broken::whole(told);
    };
    let expected = plus(was, added);
    let beside = if *added == NOTHING {
        String::new()
    } else {
        format!(
            ", where the things the right program adds come to {}, so it should be {}",
            summary_said(added),
            summary_said(&expected)
        )
    };
    let groups: Vec<Group> = Group::ALL
        .into_iter()
        .zip(
            counted(&expected, left_out)
                .into_iter()
                .zip(counted(is, left_out)),
        )
        .filter(|(_, (expected, is))| expected != is)
        .map(|(group, _)| group)
        .collect();
    let names: Vec<&str> = groups.iter().map(|group| group.name()).collect();
    Broken {
        told: format!("{told}{beside}; they differ in {}", names.join(" and ")),
        differing: Differing::Groups(groups),
    }
}

const NONE_COUNTED: GroupCounts = GroupCounts {
    violated: 0,
    undetermined_partial: 0,
    undetermined_other: 0,
    failed: 0,
};

/// A summary that counts nothing. A law compares counts alone, so the
/// summaries the judge builds list nothing undecided or failed.
const NOTHING: SummaryAnswer = SummaryAnswer {
    constraints: NONE_COUNTED,
    purposes: NONE_COUNTED,
    arguments: NONE_COUNTED,
    members: NONE_COUNTED,
    undecided: Vec::new(),
    failed: Vec::new(),
};

/// What the things `left_out` says the right program adds under the
/// instance whose summary `summary` is come to, each by what it answered
/// in `right`; nothing where `summary` is no summary.
fn added_under(summary: &InstancePath, left_out: &LeftOut, right: &Run) -> SummaryAnswer {
    let Some((PathStep::Summary, instance)) = summary.steps().split_last() else {
        return NOTHING;
    };
    left_out
        .added
        .iter()
        .filter(|added| {
            let at = added.at();
            at.root() == summary.root()
                && at.steps().len() > instance.len()
                && at.steps().starts_with(instance)
        })
        .fold(NOTHING, |sum, added| {
            plus(&sum, &contribution(added, right.at(&added.asked())))
        })
}

/// What `added`, answering `answer` at the path it is asked, comes to in a
/// summary at or above it, as `src/summary.rs`'s head comment counts it.
fn contribution(added: &Added, answer: &Asked) -> SummaryAnswer {
    let mut comes_to = NOTHING;
    match (added, answer) {
        (Added::Cell(_), Ok(HostAnswer::Failed(_))) => comes_to.members.failed += 1,
        (Added::Cell(_), _) => {}
        (Added::Verdict(_), answer) => count_one(answer, &mut comes_to.constraints),
        (Added::Instance(_), Ok(HostAnswer::Summary(summary))) => {
            comes_to = SummaryAnswer {
                constraints: summary.constraints,
                purposes: summary.purposes,
                arguments: summary.arguments,
                members: summary.members,
                ..NOTHING
            };
        }
        (Added::Instance(_), answer) => count_one(answer, &mut comes_to.members),
        (Added::Purpose(_), Ok(HostAnswer::Summary(summary))) => {
            comes_to.purposes = [summary.constraints, summary.arguments, summary.members]
                .iter()
                .fold(summary.purposes, |sum, group| plus_group(&sum, group));
        }
        (Added::Purpose(_), answer) => count_one(answer, &mut comes_to.purposes),
    }
    comes_to
}

/// Counts one thing that answered `answer` into `group`: violated, or
/// undetermined of its class, verdict or presence, or failed; anything
/// else counts nothing.
fn count_one(answer: &Asked, group: &mut GroupCounts) {
    match answer {
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => group.violated += 1,
        Ok(
            HostAnswer::Verdict(VerdictAnswer::Undetermined(class))
            | HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class)),
        ) => match class {
            Class::Partial => group.undetermined_partial += 1,
            Class::Other => group.undetermined_other += 1,
        },
        Ok(HostAnswer::Failed(_)) => group.failed += 1,
        _ => {}
    }
}

/// Two summaries' counts summed, group by group.
fn plus(summary: &SummaryAnswer, more: &SummaryAnswer) -> SummaryAnswer {
    SummaryAnswer {
        constraints: plus_group(&summary.constraints, &more.constraints),
        purposes: plus_group(&summary.purposes, &more.purposes),
        arguments: plus_group(&summary.arguments, &more.arguments),
        members: plus_group(&summary.members, &more.members),
        ..NOTHING
    }
}

fn plus_group(counts: &GroupCounts, more: &GroupCounts) -> GroupCounts {
    GroupCounts {
        violated: counts.violated + more.violated,
        undetermined_partial: counts.undetermined_partial + more.undetermined_partial,
        undetermined_other: counts.undetermined_other + more.undetermined_other,
        failed: counts.failed + more.failed,
    }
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
