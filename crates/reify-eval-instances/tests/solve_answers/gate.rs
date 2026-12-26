//! One test per family: each case judged, one line printed per case under
//! `--nocapture` and a total, failing with every broken duty and every
//! count the family must reach left at zero. `wider.rs` walks the same
//! cases harder, and `disputed.rs` the cases the reference and the judge
//! disagree on.

use crate::case::Case;
use crate::families::{self, Count, Family};
use crate::reach::Reach;
use crate::walk::judged;

fn walked(family: &Family) {
    walked_as(family, |case| case, family.must_reach);
}

/// Judges every case of `family`, each as `as_walked` makes it, and fails
/// on any broken duty or any of `must_reach` left at zero.
pub fn walked_as(family: &Family, as_walked: fn(Case) -> Case, must_reach: &[Count]) {
    let cases = (family.cases)().into_iter().map(as_walked).collect();
    walked_cases(family.name, cases, must_reach);
}

/// Judges each of `cases`, printing under `name`, and fails on any broken
/// duty or any of `must_reach` left at zero.
pub fn walked_cases(name: &str, cases: Vec<Case>, must_reach: &[Count]) {
    let mut total = Reach::default();
    let mut hosts = 0;
    let mut broken = Vec::new();
    for case in cases {
        let judged = judged(&case);
        println!(
            "[{name}] {}: {}; hosts {}; broken {}",
            judged.case,
            judged.reach,
            judged.hosts,
            judged.broken.len()
        );
        for named in &judged.named_differently {
            println!("[{name}]   failure named differently: {named}");
        }
        total.add(judged.reach);
        hosts += judged.hosts;
        broken.extend(judged.broken);
    }
    println!("[{name}] total: {total}; hosts {hosts}");
    let unreached: Vec<&str> = must_reach
        .iter()
        .filter(|(_, count)| count(&total) == 0)
        .map(|(name, _)| *name)
        .collect();
    assert!(
        broken.is_empty() && unreached.is_empty(),
        "`{name}`: {} broken duty(ies):\n\n{}\n\nthe walk left these counts at zero: {unreached:?}",
        broken.len(),
        broken.join("\n\n")
    );
}

#[test]
fn the_seeds() {
    walked(&families::SEEDS);
}

#[test]
fn one_unknown() {
    walked(&families::ONE_UNKNOWN);
}

#[test]
fn two_unknowns() {
    walked(&families::TWO_UNKNOWNS);
}

#[test]
fn three_unknowns() {
    walked(&families::THREE_UNKNOWNS);
}

#[test]
fn left_out() {
    walked(&families::LEFT_OUT);
}

#[test]
fn nesting() {
    walked(&families::NESTING);
}

#[test]
fn shows_nothing() {
    walked(&families::SHOWS_NOTHING);
}

#[test]
fn closeness() {
    walked(&families::CLOSENESS);
}

#[test]
fn ranks() {
    walked(&families::RANKS);
}

#[test]
fn default() {
    walked(&families::DEFAULT);
}

#[test]
fn shared() {
    walked(&families::SHARED);
}
