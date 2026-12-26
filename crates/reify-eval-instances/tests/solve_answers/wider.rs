//! The wider walk: every family's cases walked twice, as written under
//! every order of candidates with every order of requests
//! (`orders::every`, which past a bound takes the gate's orders of
//! candidates), and with every list widened (`Case::widened`) under the
//! gate's orders. The sibling check's designs are walked as the gate
//! judges them, then all of them widened by `Design::widened`
//! (`shared::widened_cases`). `#[ignore]`d: the offline deep-test lane runs
//! it in release. It requires no count: over more values other answers are
//! reached, and the gate holds each family's counts.

use crate::case::Case;
use crate::families::{self, Family, shared};
use crate::gate::{walked_as, walked_cases};

fn walked_wider(family: &Family) {
    walked_as(family, Case::in_every_order, &[]);
    walked_as(family, |case| case.widened().in_gate_orders(), &[]);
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
fn nesting() {
    walked_wider(&families::NESTING);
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
fn the_default() {
    walked_wider(&families::DEFAULT);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_sibling_s_designs() {
    walked_as(&families::SHARED, Case::in_every_order, &[]);
    walked_cases("shared, widened", shared::widened_cases(), &[]);
}
