//! Placing what a structure read's node reports, and the place the read is
//! of: [`placed_from_reader`] and [`read_place`] on steps alone. The
//! `count` arm that finds the counted child in a problem is measured end to
//! end by the walk test
//! `an_elements_read_whose_count_is_undefined_is_followed_to_where_it_starts`,
//! as building a `Problem` by hand would pin its layout.

use reify_core::PathName;
use reify_eval_core::{Ref, Step};

use super::{Placed, placed_from_reader, read_place};
use crate::declarations;
use crate::step_map;

fn member(name: &str) -> Step {
    step_map::member(&PathName::new(name).expect("an identifier"))
}

/// A guard cell a guarded member's node reports, `declarer/guard[k]`, is
/// the guard's steps below the instance the read was made from, however
/// deep below it the node is.
#[test]
fn a_declarer_guard_cell_is_placed_below_the_reading_instance() {
    let from = vec![member("a")];
    let node = vec![member("a"), member("s"), step_map::problem()];
    let read = Ref::binding(declarations::DECLARER).step(step_map::guard(1));
    assert_eq!(
        placed_from_reader(&from, None, &node, &read),
        Placed::Below(vec![member("a"), step_map::guard(1)])
    );
}

/// The `count` binding is placed only through the counted child the
/// reading instance's problem lists: with no problem it cannot be placed,
/// nor can a `count` ref with steps below it.
#[test]
fn a_count_that_no_problem_lists_cannot_be_placed() {
    let from = vec![member("a")];
    let node = vec![member("a"), member("xs")];
    let count = Ref::binding(declarations::COUNT);
    assert_eq!(
        placed_from_reader(&from, None, &node, &count),
        Placed::Unplaced
    );
    let below = Ref::binding(declarations::COUNT).step(member("x"));
    assert_eq!(
        placed_from_reader(&from, None, &node, &below),
        Placed::Unplaced
    );
}

/// Any other binding, such as the writer's names, is relative to an
/// ancestor the reader cannot name.
#[test]
fn any_other_binding_cannot_be_placed() {
    let from = vec![member("a")];
    let node = vec![member("a"), member("s"), step_map::problem()];
    let read = Ref::binding(declarations::WRITER).step(member("g"));
    assert_eq!(
        placed_from_reader(&from, None, &node, &read),
        Placed::Unplaced
    );
}

/// An instance's problem is of the instance, a node's made list of the
/// node; any other read is of its own node.
#[test]
fn a_read_is_of_its_instance_or_its_maker_or_its_own_node() {
    let problem = [member("a"), member("s"), step_map::problem()];
    assert_eq!(read_place(&problem), [member("a"), member("s")]);
    let made = [member("a"), member("d"), step_map::made_list()];
    assert_eq!(read_place(&made), [member("a"), member("d")]);
    let elements = [member("a"), member("xs")];
    assert_eq!(read_place(&elements), elements);
    assert_eq!(read_place(&[]), [] as [Step; 0]);
}
