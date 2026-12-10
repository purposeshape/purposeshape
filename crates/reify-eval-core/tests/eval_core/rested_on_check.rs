//! When a stored result applies (contract 6, "When a stored result
//! applies"): a lookup that reaches a record answers its members, in a
//! view of its own, in the order they were first read, and stops at the
//! first whose content differs now.

use reify_eval_core::{Builder, Declaration, Input, InputKey, Kind};

use crate::toy::{self, Pair, Part, Solution, Solve};

fn with_pairs() -> Builder {
    toy::with_every_kind()
        .kind::<Pair>()
        .expect("toy kind ids are distinct")
}

/// A solve over t with one constraint c0 = gate + n + t, where "gate" is
/// an input and n a toy pair of the inputs "p0" and "p1". A cell reads its
/// terms in order and stops at the first that reads absent: with "gate"
/// set, c0 reads an input, then a node, then t; with it unset, the input
/// alone.
fn an_input_read_before_a_node(gate: Option<i64>, p0: i64) -> Vec<(InputKey, Input)> {
    let n = Declaration::new(Pair::ID)
        .bind("0", toy::input("p0"))
        .bind("1", toy::input("p1"));
    let c0 = toy::cell_over([
        toy::input("gate"),
        toy::sibling(&["n"]),
        toy::sibling(&["t"]),
    ]);
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", toy::solve_over(&["t"], &[&["c0"]])),
            ("t", toy::solved_int(toy::sibling(&["solve"]), 0)),
            ("n", n),
            ("c0", c0),
        ]),
    ));
    inputs.extend([
        toy::named("problem", toy::ints(-3..=0, 1)),
        toy::named("p0", p0),
        toy::named("p1", 1_i64),
    ]);
    inputs.extend(gate.map(|gate| toy::named("gate", gate)));
    inputs
}

/// The record's members in first-read order are the input "gate", then n.
/// On the second snapshot "gate" is unset and p0 changed: the check stops
/// at "gate", so n is never answered in its view, and the solve's run,
/// whose c0 stops at the absent "gate", never reads n either.
#[test]
fn a_check_stops_at_the_first_changed_member_in_first_read_order_where_an_input_was_read_before_a_node()
 {
    let solve = toy::member("solve");
    let mut core = with_pairs().build();
    let first = core.snapshot(an_input_read_before_a_node(Some(0), 1));
    assert_eq!(
        toy::value_of::<Solution>(toy::answer_alone_and_end(&mut core, &first, &solve)),
        Solution(vec![Part::Int(-2)]),
        "0 + 2 + t >= 0 first holds at t = -2"
    );
    let before = toy::Work::of(&core, &[Solve::ID, Pair::ID]);

    let second = core.snapshot(an_input_read_before_a_node(None, 5));
    assert_eq!(
        toy::value_of::<Solution>(toy::answer_alone_and_end(&mut core, &second, &solve)),
        Solution(vec![Part::Int(-3)]),
        "with \"gate\" absent c0 sums nothing, and holds at the first candidate"
    );
    let work = toy::Work::of(&core, &[Solve::ID, Pair::ID]).since(&before);
    assert_eq!(work.runs_of(Solve::ID), 1, "the record does not apply");
    assert_eq!(
        work.runs_of(Pair::ID),
        0,
        "the check stops at \"gate\", read before n, and the run never reads n"
    );
}
