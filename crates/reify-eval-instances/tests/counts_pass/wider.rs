//! The wider walk: every family and pair over more values for each of the
//! owner's unknowns (`Design::widened`), so that a constraint that varies
//! only between values the gate does not try is seen. `#[ignore]`d: the
//! offline deep-test lane runs it in release after merges (the heavy
//! filterset's atom for `counts_pass`'s `wider::`), and so can a change to
//! the pass by hand.

use crate::design::Design;
use crate::families::{self, DECIDED};
use crate::gate::{compared_as, walked_as};
use crate::same::Pair;

/// Over more values several usually fit, so the reference decides fewer
/// runs; the harm is held only where one is decided, and the gate keeps
/// the count of decided runs above zero.
fn widened(design: Design) -> Design {
    design.widened()
}

fn widened_pair(pair: Pair) -> Pair {
    Pair {
        left: pair.left.widened(),
        right: pair.right.widened(),
        ..pair
    }
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn by_the_constraint_s_expression() {
    walked_as(&families::EXPRESSION, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn by_whether_the_constraint_exists() {
    walked_as(&families::EXISTENCE, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn through_an_argument_down_to_a_member() {
    walked_as(&families::ARGUMENT, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn through_another_unknown() {
    walked_as(&families::INNER_UNKNOWN, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn through_a_function() {
    walked_as(&families::FUNCTION, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn where_a_gap_starts() {
    walked_as(&families::GAPS, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn what_ties_unknowns() {
    walked_as(&families::TIES, widened, &[DECIDED.0]);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn the_same_however_written() {
    compared_as(widened_pair);
}
