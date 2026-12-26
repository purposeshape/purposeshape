//! One test per family: each case judged, one line printed per case under
//! `--nocapture` and a total, failing with every broken duty and every
//! count the family must reach left at zero. `wider.rs` walks the same
//! cases harder.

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
    let mut total = Reach::default();
    let mut hosts = 0;
    let mut broken = Vec::new();
    for case in (family.cases)().into_iter().map(as_walked) {
        let judged = judged(&case);
        println!(
            "[{}] {}: {}; hosts {}; broken {}",
            family.name,
            judged.case,
            judged.reach,
            judged.hosts,
            judged.broken.len()
        );
        for named in &judged.named_differently {
            println!("[{}]   failure named differently: {named}", family.name);
        }
        total.add(judged.reach);
        hosts += judged.hosts;
        broken.extend(judged.broken);
    }
    println!("[{}] total: {total}; hosts {hosts}", family.name);
    let unreached: Vec<&str> = must_reach
        .iter()
        .filter(|(_, count)| count(&total) == 0)
        .map(|(name, _)| *name)
        .collect();
    assert!(
        broken.is_empty() && unreached.is_empty(),
        "family `{}`: {} broken duty(ies):\n\n{}\n\nthe walk left these counts at zero: {unreached:?}",
        family.name,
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

#[test]
#[ignore = "blocked on #11844 — disputed: two different nothings (the reference's answer changes with the order of candidates); an inner none found the outer unknown cannot affect (reading 3); a lone fitting real value that is the first listed (readings 25, 15); a middle that fits but misses the `==` by half its tolerance (readings 13, 18); two lone fitting reals in one part (reading 25); an `==` under a guard the unknown controls (2.2, ruled); an integer beside a real (reading 19, what is shown); a conflict after an earlier rank decided one unknown and a flat objective below that reads an unknown left not unique (duty 3, tried whole)"]
fn disputed() {
    walked(&families::DISPUTED);
}
