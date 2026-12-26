//! The wider walk: every family with each of the owner's unknowns over
//! more values (`Design::widened`: every midpoint of adjacent values and a
//! step beyond each end), so that a bound cutting off a value between the
//! gate's points is seen. `#[ignore]`d: the offline deep-test lane runs it.

use crate::case::Case;
use crate::families;
use crate::gate::walked_as;

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn where_a_reference_names_a_place() {
    walked_as(&families::PLACES, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn across_units() {
    walked_as(&families::UNITS, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn over_one_two_and_three_unknowns() {
    walked_as(&families::UNKNOWNS, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn beside_a_constraint_that_is_not_plain() {
    walked_as(&families::NOT_PLAIN, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn by_the_shape_of_a_bound() {
    walked_as(&families::BOUNDS, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn through_a_square_root_in_a_conditional_branch() {
    walked_as(&families::ROOT_IN_A_BRANCH, Case::widened);
}

#[test]
#[ignore = "the wider walk: the offline deep-test lane runs it"]
fn over_the_counts_pass_designs() {
    walked_as(&families::SHARED, Case::widened);
}
