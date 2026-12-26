//! The wider walk: every family's cases walked twice, as written under
//! every order of candidates with every order of requests
//! (`orders::every`, which past a bound takes the gate's orders of
//! candidates), and with every list widened (`Case::widened`) under the
//! gate's orders. The sibling check's designs are walked as the gate
//! judges them, then all of them widened by `Design::widened`
//! (`shared::widened_cases`). `#[ignore]`d: the offline deep-test lane runs
//! it in release. It requires no count: over more values other answers are
//! reached, and the gate holds each family's counts. A family too large to
//! stay far within the offline lane's ceiling is walked in groups of its
//! cases (`nesting_*`, `the_default_*`).

use crate::case::Case;
use crate::families::{self, Family, default, nesting, shared};
use crate::gate::walked_cases;

fn walked_wider(family: &Family) {
    walked_group(family.name, family.cases);
}

/// `cases` as written under every order, then widened under the gate's.
fn walked_group(name: &str, cases: fn() -> Vec<Case>) {
    let every = cases().into_iter().map(Case::in_every_order).collect();
    walked_cases(name, every, &[]);
    let widened = cases()
        .into_iter()
        .map(|case| case.widened().in_gate_orders())
        .collect();
    walked_cases(&format!("{name}, widened"), widened, &[]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_seeds() {
    walked_wider(&families::SEEDS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn one_unknown() {
    walked_wider(&families::ONE_UNKNOWN);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn two_unknowns() {
    walked_wider(&families::TWO_UNKNOWNS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn three_unknowns() {
    walked_wider(&families::THREE_UNKNOWNS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn what_is_left_out() {
    walked_wider(&families::LEFT_OUT);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn nesting_what_the_inner_solve_answers() {
    walked_group("nesting", nesting::what_the_inner_solve_answers);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn nesting_two_levels() {
    walked_group("nesting", nesting::two_levels);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn nesting_how_passed() {
    walked_group("nesting", nesting::how_passed);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn trials_that_show_nothing() {
    walked_wider(&families::SHOWS_NOTHING);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn closeness() {
    walked_wider(&families::CLOSENESS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn ranks() {
    walked_wider(&families::RANKS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_default_bounds() {
    walked_group("default", default::bounds);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_default_what_ends_a_stretch() {
    walked_group("default", default::what_ends_a_stretch);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_default_two_widest_stretches() {
    walked_group("default", default::two_widest_stretches);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_default_where_it_does_not_choose() {
    walked_group("default", default::where_it_does_not_choose);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_sibling_s_designs() {
    let every = shared::cases()
        .into_iter()
        .map(Case::in_every_order)
        .collect();
    walked_cases("shared", every, &[]);
    walked_cases("shared, widened", shared::widened_cases(), &[]);
}
