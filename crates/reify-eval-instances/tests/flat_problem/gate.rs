//! The walk at the designs' own grids: each family's cases walked, one
//! line printed per design and a total per family. A failure prints every
//! broken design with its source, the part, the point and both sides'
//! answers. `wider.rs` walks the same families over more values.

use crate::case::Case;
use crate::families::{self, Family};
use crate::reach::Reach;
use crate::walk::walked;

/// Walks every case of `family`, each as `as_walked` makes it, and fails on
/// any fault, broken claim, or count left at zero that the family must
/// reach.
pub fn walked_as(family: &Family, as_walked: fn(Case) -> Case) {
    let mut total = Reach::default();
    let mut broken = Vec::new();
    let cases = (family.cases)();
    let designs = cases.len();
    for case in cases.into_iter().map(as_walked) {
        let walked = walked(&case);
        println!(
            "[{}] {}: {}",
            family.name,
            walked.design,
            walked.reach.line()
        );
        total.add(&walked.reach);
        let mut why: Vec<String> = walked
            .fault
            .iter()
            .map(|fault| format!("could not be walked: {fault}"))
            .collect();
        why.extend(walked.broken);
        why.extend(
            walked
                .judges_differ
                .iter()
                .map(|differ| format!("the trial and the literal form differ: {differ}")),
        );
        if !why.is_empty() {
            broken.push(format!(
                "`{}`:\n  {}\n  source:\n{}",
                walked.design,
                why.join("\n  "),
                case.design.with_auto().text
            ));
        }
    }
    println!(
        "[{}] total over {designs} designs: {}",
        family.name,
        total.line()
    );
    let unreached: Vec<&str> = family
        .must_reach
        .iter()
        .filter(|(_, count)| count(&total) == 0)
        .map(|(name, _)| *name)
        .collect();
    assert!(
        broken.is_empty() && unreached.is_empty(),
        "family `{}`: {} design(s) broke a claim:\n{}\nthe walk left these counts at zero: {unreached:?}",
        family.name,
        broken.len(),
        broken.join("\n\n")
    );
}

fn walked_at_its_grid(family: &Family) {
    walked_as(family, |case| case);
}

#[test]
fn where_a_reference_names_a_place() {
    walked_at_its_grid(&families::PLACES);
}

#[test]
fn across_units() {
    walked_at_its_grid(&families::UNITS);
}

#[test]
fn over_one_two_and_three_unknowns() {
    walked_at_its_grid(&families::UNKNOWNS);
}

#[test]
fn beside_a_constraint_that_is_not_plain() {
    walked_at_its_grid(&families::NOT_PLAIN);
}

#[test]
fn by_the_shape_of_a_bound() {
    walked_at_its_grid(&families::BOUNDS);
}

#[test]
#[ignore = "blocked on #13035 — the solver's interval pass reads a square root in a conditional's branch as always evaluated, so it refutes the first design and cuts fitting values off in the second"]
fn through_a_square_root_in_a_conditional_branch() {
    walked_at_its_grid(&families::ROOT_IN_A_BRANCH);
}

#[test]
fn over_the_counts_pass_designs() {
    walked_at_its_grid(&families::SHARED);
}
