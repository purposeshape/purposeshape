//! The walk: each family's designs judged on their own, then the pairs
//! written two ways. A failure prints every design that broke a duty,
//! with the source; a pass prints one line per design with the measure.
//! `wider.rs` walks the same designs over more values.

use crate::design::Design;
use crate::families::{self, Family};
use crate::judge::{Judged, Reach, judged};
use crate::same::{Pair, compared, pairs};

fn walked(family: &Family) {
    walked_as(family, |design| design, &[]);
}

/// Judges every design of `family`, each as `as_walked` makes it, prints
/// what each reached, and fails on any fault, broken duty, or count left
/// at zero that the family must reach, but those `excused` names.
pub fn walked_as(family: &Family, as_walked: fn(Design) -> Design, excused: &[&str]) {
    let mut total = Reach::default();
    let mut broken = Vec::new();
    for design in (family.designs)().into_iter().map(as_walked) {
        let judged = judged(&design);
        println!("[{}] {}", family.name, line(&judged));
        total.add(judged.reached);
        if let Some(why) = broken_duty(&judged) {
            broken.push(format!("{why}\n  source:\n{}", design.with_auto().text));
        }
    }
    println!("[{}] total: {}", family.name, measured(&total));
    let unreached: Vec<&str> = family
        .must_reach
        .iter()
        .filter(|(name, count)| count(&total) == 0 && !excused.contains(name))
        .map(|(name, _)| *name)
        .collect();
    assert!(
        broken.is_empty() && unreached.is_empty(),
        "family `{}`: {} design(s) broke a duty:\n{}\nthe walk left these counts at zero: {unreached:?}",
        family.name,
        broken.len(),
        broken.join("\n\n")
    );
}

fn broken_duty(judged: &Judged) -> Option<String> {
    let mut why = Vec::new();
    if let Some(fault) = &judged.fault {
        why.push(format!("could not be judged: {fault}"));
    }
    why.extend(
        judged
            .missed
            .iter()
            .map(|missed| format!("cover: {missed}")),
    );
    why.extend(
        judged
            .too_small
            .iter()
            .map(|small| format!("groups: {small}")),
    );
    why.extend(judged.harmed.iter().map(|harm| format!("harm: {harm}")));
    (!why.is_empty()).then(|| format!("`{}`:\n  {}", judged.design, why.join("\n  ")))
}

fn line(judged: &Judged) -> String {
    format!(
        "{}: {}; groups {:?}",
        judged.design,
        measured(&judged.reached),
        judged.groups
    )
}

fn measured(reach: &Reach) -> String {
    format!(
        "varying {} (places {}, terms {}), shared links {}, decided {}; listed {}, of which beyond the trials {}",
        reach.varying,
        reach.varying_places,
        reach.varying_terms,
        reach.shared,
        reach.decided,
        reach.listed,
        reach.excess
    )
}

#[test]
fn by_the_constraint_s_expression() {
    walked(&families::EXPRESSION);
}

#[test]
fn by_whether_the_constraint_exists() {
    walked(&families::EXISTENCE);
}

#[test]
fn through_an_argument_down_to_a_member() {
    walked(&families::ARGUMENT);
}

#[test]
fn through_another_unknown() {
    walked(&families::INNER_UNKNOWN);
}

#[test]
fn through_a_function() {
    walked(&families::FUNCTION);
}

#[test]
fn where_a_gap_starts() {
    walked(&families::GAPS);
}

#[test]
fn what_ties_unknowns() {
    walked(&families::TIES);
}

#[test]
fn the_same_however_written() {
    compared_as(|pair| pair);
}

/// Compares every pair, each as `as_walked` makes it, and fails on a
/// broken duty of either side or a difference between them.
pub fn compared_as(as_walked: fn(Pair) -> Pair) {
    let mut broken = Vec::new();
    for pair in pairs().into_iter().map(as_walked) {
        let compared = compared(&pair);
        println!(
            "[same] {}: left {}; right {}",
            pair.name,
            measured(&compared.left.reached),
            measured(&compared.right.reached)
        );
        let sides = [
            broken_duty(&compared.left).map(|why| (why, &pair.left)),
            broken_duty(&compared.right).map(|why| (why, &pair.right)),
        ];
        for (why, design) in sides.into_iter().flatten() {
            broken.push(format!(
                "{}: {why}\n  source:\n{}",
                pair.name,
                design.with_auto().text
            ));
        }
        if !compared.differing.is_empty() {
            broken.push(format!(
                "{}: the two ways differ:\n  {}\n  left:\n{}\n  right:\n{}",
                pair.name,
                compared.differing.join("\n  "),
                pair.left.with_auto().text,
                pair.right.with_auto().text
            ));
        }
    }
    assert!(
        broken.is_empty(),
        "{} pair(s) broke:\n{}",
        broken.len(),
        broken.join("\n\n")
    );
}
