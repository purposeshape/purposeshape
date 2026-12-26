//! Clause 2, nothing lost and nothing taken wrongly. Lost: a constraint
//! the trials show varying with an unknown of the part (two points that
//! differ only in it give it different states) is accounted for by the
//! flat problem: taken, left out, at or below an instance it could not
//! enter, or an element of a forall block it leaves out as over elements.
//! Taken wrongly: what a design of this check's own families states of a
//! part, which constraints are left out and why and which instances are
//! unentered, is exactly what the flat problem says; and clause 1 at
//! every point fails a constraint taken that moves by a route the flat
//! problem did not follow.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::flat_problem::{NotPlain, NotPlainBecause};

use crate::case::Stated;
use crate::part::Part;
use crate::reach::Reach;
use crate::trials::Trials;

/// Each constraint the part loses, in the design's words.
pub fn lost(part: &Part<'_>, trials: &Trials, reach: &mut Reach) -> Vec<String> {
    let mut varying: Vec<(InstancePath, String)> = Vec::new();
    for &index in &part.autos {
        for (left, right) in trials.neighbours(index) {
            for constraint in &trials.constraints {
                let (one, other) = (&left.verdicts[constraint], &right.verdicts[constraint]);
                if one != other && !varying.iter().any(|(seen, _)| seen == constraint) {
                    let between = format!(
                        "{one:?} at {}, {other:?} at {}",
                        part.design.describe(&left.combination),
                        part.design.describe(&right.combination)
                    );
                    varying.push((constraint.clone(), between));
                }
            }
        }
    }
    reach.varying += varying.len();
    varying
        .into_iter()
        .filter(|(constraint, _)| !accounted_for(part, constraint))
        .map(|(constraint, between)| {
            format!(
                "{}: `{constraint}` varies with it ({between}) but is neither taken nor left out",
                part.describe()
            )
        })
        .collect()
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

fn same_members<T: PartialEq>(one: &[T], other: &[T]) -> bool {
    one.len() == other.len() && one.iter().all(|item| other.contains(item))
}
