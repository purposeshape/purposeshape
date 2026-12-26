//! The wider walk: every family but `disputed`, each case walked twice,
//! as written and with every list widened (`Case::widened`), both times
//! under every order of candidates with every order of requests
//! (`orders::every`, which past a bound takes the gate's orders of
//! candidates). `#[ignore]`d: it is meant for the offline deep-test lane,
//! in release. It requires no count: over more values other answers are
//! reached, and the gate holds each family's counts.

use crate::case::Case;
use crate::families::{self, Family};
use crate::gate::walked_as;

fn walked_wider(family: &Family) {
    walked_as(family, Case::in_every_order, &[]);
    walked_as(family, |case| case.widened().in_every_order(), &[]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_seeds() {
    walked_wider(&families::SEEDS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_one_unknown() {
    walked_wider(&families::ONE_UNKNOWN);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_two_unknowns() {
    walked_wider(&families::TWO_UNKNOWNS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_three_unknowns() {
    walked_wider(&families::THREE_UNKNOWNS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_left_out() {
    walked_wider(&families::LEFT_OUT);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_nesting() {
    walked_wider(&families::NESTING);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_shows_nothing() {
    walked_wider(&families::SHOWS_NOTHING);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_closeness() {
    walked_wider(&families::CLOSENESS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_ranks() {
    walked_wider(&families::RANKS);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_default() {
    walked_wider(&families::DEFAULT);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn wider_shared() {
    walked_wider(&families::SHARED);
}
