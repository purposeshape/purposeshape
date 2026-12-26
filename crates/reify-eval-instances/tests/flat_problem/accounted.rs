//! Clause 2, nothing lost and nothing taken wrongly. Lost: a constraint
//! the trials show varying with an unknown of the part (two points that
//! differ only in it give it different states, or measures whose
//! differences differ) is accounted for by the flat problem: taken, left
//! out, at or below an instance it could not enter, or an element of a
//! forall block it leaves out as over elements; and so is every verdict
//! the trial's walk of the part read at any point, but one read absent (a
//! link read absent is neither taken nor left out). Taken wrongly: what a
//! design of this check's own families states of a part, which
//! constraints are left out and why and which instances are unentered, is
//! exactly what the flat problem says, each member as often; and clause 1
//! at every point fails a constraint taken that moves by a route the flat
//! problem did not follow.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::MeasureAnswer;
use reify_eval_instances::flat_problem::{NotPlain, NotPlainBecause};
use reify_eval_instances::trial_walk::Seen as Walked;

use crate::case::Stated;
use crate::literal_form::LiteralForm;
use crate::part::Part;
use crate::reach::Reach;
use crate::solver::same_value;
use crate::trials::Trial;

/// Each constraint the part loses, in the design's words.
pub fn lost(part: &Part<'_>, engine: &LiteralForm, reach: &mut Reach) -> Vec<String> {
    let varying = varying(part, engine);
    reach.varying += varying.len();
    let mut lost: Vec<String> = varying
        .into_iter()
        .filter(|(constraint, _)| !accounted_for(part, constraint))
        .map(|(constraint, between)| {
            format!(
                "{}: `{constraint}` varies with it ({between}) but is neither taken nor left out",
                part.describe()
            )
        })
        .collect();
    let mut read: Vec<InstancePath> = Vec::new();
    for point in part.walked {
        for verdict in &point.verdicts {
            let constraint = part.at(&verdict.seen.constraint.typed());
            if verdict.seen.seen != Walked::Absent
                && !read.contains(&constraint)
                && !accounted_for(part, &constraint)
            {
                lost.push(format!(
                    "{} at {}: the trial's walk of the part reads `{constraint}` ({:?}) but it \
                     is neither taken nor left out",
                    part.describe(),
                    part.describe_indices(&point.indices),
                    verdict.seen.seen
                ));
                read.push(constraint);
            }
        }
    }
    lost
}

/// Each constraint the literal form shows varying with an unknown of the
/// part, once, with the two points that show it, in words.
fn varying(part: &Part<'_>, engine: &LiteralForm) -> Vec<(InstancePath, String)> {
    let trials = &engine.trials;
    let mut varying: Vec<(InstancePath, String)> = Vec::new();
    for &index in &part.autos {
        for (left, right) in trials.neighbours(index) {
            for constraint in &trials.constraints {
                if varying.iter().any(|(seen, _)| seen == constraint) {
                    continue;
                }
                if let Some(how) = how_it_varies(engine, constraint, left, right) {
                    let between = format!(
                        "{how} at {} and at {}",
                        part.design.describe(&left.combination),
                        part.design.describe(&right.combination)
                    );
                    varying.push((constraint.clone(), between));
                }
            }
        }
    }
    varying
}

/// How `constraint` differs between the trials `left` and `right`: in its
/// state, or in its measure's differences; none where it does not.
fn how_it_varies(
    engine: &LiteralForm,
    constraint: &InstancePath,
    left: &Trial,
    right: &Trial,
) -> Option<String> {
    let (one, other) = (&left.verdicts[constraint], &right.verdicts[constraint]);
    if one != other {
        return Some(format!("{one:?}, then {other:?}"));
    }
    let differences = |trial: &Trial| match engine.measures_at(trial).get(constraint) {
        Some(MeasureAnswer::Measure { differences, .. }) => Some(differences.clone()),
        _ => None,
    };
    let (Some(one), Some(other)) = (differences(left), differences(right)) else {
        return None;
    };
    let same = one.len() == other.len() && one.iter().zip(&other).all(|(a, b)| same_value(a, b));
    (!same).then(|| {
        let listed = |values: &[reify_ir::Value]| {
            values
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "{one_state:?} with differences [{}], then [{}]",
            listed(&one),
            listed(&other),
            one_state = left.verdicts[constraint]
        )
    })
}

fn accounted_for(part: &Part<'_>, constraint: &InstancePath) -> bool {
    let flat = part.flat;
    let taken = flat
        .plain()
        .iter()
        .any(|name| part.at(&name.typed()) == *constraint);
    let left_out = flat
        .not_plain()
        .iter()
        .any(|not| part.at(&not.constraint.typed()) == *constraint);
    let under_unentered = flat.unentered().iter().any(|place| {
        constraint
            .steps()
            .starts_with(part.at(&place.typed()).steps())
    });
    taken || left_out || under_unentered || element_of_left_out_block(part, constraint)
}

fn element_of_left_out_block(part: &Part<'_>, constraint: &InstancePath) -> bool {
    let Some((PathStep::Element(_), block)) = constraint.steps().split_last() else {
        return false;
    };
    part.flat.not_plain().iter().any(|not| {
        not.because == NotPlainBecause::OverElements
            && part.at(&not.constraint.typed()).steps() == block
    })
}

/// How the flat problem differs from what the design states of the part,
/// `stated`; the constraints left out and the instances unentered counted
/// in `reach`.
pub fn as_stated(part: &Part<'_>, stated: Option<&Stated>, reach: &mut Reach) -> Vec<String> {
    let flat = part.flat;
    for not in flat.not_plain() {
        *reach.left_out.entry(not.because).or_default() += 1;
    }
    reach.unentered += flat.unentered().len();
    let Some(stated) = stated else {
        return Vec::new();
    };
    let mut broken = Vec::new();
    let left_out: Vec<(InstancePath, NotPlainBecause)> = flat
        .not_plain()
        .iter()
        .map(|not| (part.at(&not.constraint.typed()), not.because))
        .collect();
    if !same_members(&left_out, &stated.left_out) {
        broken.push(format!(
            "{} leaves out {}, where the design states {}",
            part.describe(),
            described(flat.not_plain(), part),
            listed(
                stated
                    .left_out
                    .iter()
                    .map(|(at, because)| format!("`{at}` ({because:?})"))
            )
        ));
    }
    let unentered: Vec<InstancePath> = flat
        .unentered()
        .iter()
        .map(|place| part.at(&place.typed()))
        .collect();
    if !same_members(&unentered, &stated.unentered) {
        broken.push(format!(
            "{} cannot enter {}, where the design states {}",
            part.describe(),
            listed(unentered.iter().map(|at| format!("`{at}`"))),
            listed(stated.unentered.iter().map(|at| format!("`{at}`")))
        ));
    }
    broken
}

fn described(not_plain: &[NotPlain], part: &Part<'_>) -> String {
    listed(not_plain.iter().map(|not| {
        format!(
            "`{}` ({:?}, at `{}`)",
            part.at(&not.constraint.typed()),
            not.because,
            part.at(&not.at.typed())
        )
    }))
}

fn listed(each: impl Iterator<Item = String>) -> String {
    format!("[{}]", each.collect::<Vec<_>>().join(", "))
}

/// Whether `one` and `other` hold the same members, each as often.
fn same_members<T: PartialEq>(one: &[T], other: &[T]) -> bool {
    let times = |list: &[T], item: &T| list.iter().filter(|it| *it == item).count();
    one.len() == other.len()
        && one
            .iter()
            .all(|item| times(one, item) == times(other, item))
}
