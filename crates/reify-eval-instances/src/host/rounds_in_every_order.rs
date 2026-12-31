//! That the rounds of every unit end, and that a design answers the same,
//! whatever order the core takes ready work in (contract 10; PRD 5.5):
//! small designs of this crate's own kinds, each run again and again on the
//! real core, under a schedule that chooses which ready entry the core
//! takes at each turn.
//!
//! The adapter gives a unit's round the whole of each need's answers at
//! once, so an order reaches a unit only as the turn at which its next
//! round starts, and as which of the nodes it makes, opens and reads work
//! before which. In every order walked:
//! - the core comes to rest within a bound on its turns, so a unit whose
//!   rounds never end fails the walk and does not hang it;
//! - each path asked is told the answer its design states there, its
//!   cause, its diagnostics and the ref that blocks it included. The same
//!   path asked alone, of a core with no schedule, is held to it first;
//! - the longest unit takes the rounds its design states: no order makes a
//!   unit go round again.
//!
//! No design's orders are all walked: each has too many. A test walks every
//! order that departs from the core's own a few times, and drawn ones far
//! from it. What this leaves out is in the skill
//! `.claude/skills/eval-core-eventually-answered` ("Not covered", "The
//! instance layer").
//!
//! Layout: designs.rs holds the designs, each with what is due at each path
//! asked; walk.rs runs one design in the orders of an extent.

use reify_eval_kind_checks::choices::Extent;

use designs::Design;
use walk::walk;

mod designs;
mod walk;

/// Walks `design` in every order that takes another ready entry than the
/// core's own first at most `departures` times, then in 300 drawn orders.
fn hold_near_the_own_order_and_drawn(design: &Design, departures: usize) {
    let drawn = Extent::Drawn {
        orders: 300,
        seed: 0,
    };
    walk(design, &[Extent::DepartingAtMost(departures), drawn]);
}

#[test]
fn siblings_that_each_make_an_instance_answer_alike_in_orders_near_the_core_s_own() {
    let design = designs::siblings_that_each_make_an_instance_and_open_its_member();
    hold_near_the_own_order_and_drawn(&design, 1);
}

#[test]
fn siblings_that_open_every_element_of_a_list_answer_alike_in_orders_near_the_core_s_own() {
    let design = designs::siblings_that_each_open_a_member_of_every_element_of_a_list();
    hold_near_the_own_order_and_drawn(&design, 1);
}

#[test]
fn siblings_that_read_in_several_rounds_answer_alike_in_orders_near_the_core_s_own() {
    let design = designs::siblings_that_read_in_several_rounds();
    hold_near_the_own_order_and_drawn(&design, 2);
}

#[test]
fn a_read_placed_by_its_sub_is_answered_alike_in_orders_near_the_core_s_own() {
    hold_near_the_own_order_and_drawn(&designs::a_read_placed_by_its_sub(), 2);
}

#[test]
fn readers_of_two_members_that_fail_name_the_same_one_in_orders_near_the_core_s_own() {
    hold_near_the_own_order_and_drawn(&designs::readers_of_two_members_that_fail(), 2);
}

#[test]
fn a_constraint_beside_a_cell_answers_alike_in_orders_near_the_core_s_own() {
    hold_near_the_own_order_and_drawn(&designs::a_constraint_beside_a_cell(), 1);
}

/// Asked alone, one of the siblings that each make an instance has one
/// ready entry at every turn, so a walk of it would hold nothing of orders.
#[test]
#[should_panic(expected = "never offers a choice")]
fn a_design_that_never_offers_a_choice_is_refused() {
    let mut design = designs::siblings_that_each_make_an_instance_and_open_its_member();
    design.asked.truncate(1);
    hold_near_the_own_order_and_drawn(&design, 1);
}
