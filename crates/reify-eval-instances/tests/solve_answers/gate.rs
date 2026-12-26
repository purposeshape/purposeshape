//! One test per family: each case judged, one line printed per case under
//! `--nocapture` and a total, failing with every broken duty and every
//! count the family must reach left at zero.

use crate::families::{self, Family};
use crate::reach::Reach;
use crate::walk::judged;

fn walked(family: &Family) {
    let mut total = Reach::default();
    let mut hosts = 0;
    let mut broken = Vec::new();
    for case in (family.cases)() {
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
    let unreached: Vec<&str> = family
        .must_reach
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
#[ignore = "disputed: two different nothings (the reference's answer changes with the order of candidates); an inner none found the outer unknown cannot affect (reading 3); a link whose guard an unknown controls still ties (the evidence's simplification of Link)"]
fn disputed() {
    walked(&families::DISPUTED);
}
