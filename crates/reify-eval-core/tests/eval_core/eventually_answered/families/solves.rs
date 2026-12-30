//! The families with toy solves, whose trials read through a view.

use reify_eval_core::Declaration;

use super::super::family::Family;
use super::{blocked_at, cycle, over, pair, r, scope_r};
use crate::toy::{self, Got, sibling};

/// The unknown the solve `solve` of R owns.
pub fn unknown_of(solve: &str) -> Declaration {
    toy::solved_int(sibling(&[solve]), 0)
}

/// The solve s tries u at 1 and then at 2 under c, which is u - 2, and u
/// reads s. It is there for a body that reads through a view it opened,
/// for the nodes of one view closed as the next opens, and for a reader of
/// what was solved.
pub fn a_solve_and_its_readers() -> Family {
    let members = [
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        ("u", unknown_of("s")),
        ("c", toy::cell_over([sibling(&["u"]), toy::constant(-2)])),
    ];
    Family::of(
        "a solve, its unknown and its constraint",
        scope_r(members, [toy::named("problem", toy::ints([1, 2], 1))]),
        [
            (r("s"), Got::solution(2)),
            (r("u"), Got::Int(2)),
            (r("c"), Got::Int(0)),
        ],
    )
}

/// The constraint c of the solve s reads s. It is there for the path of s
/// under its own view, which waits on the running s: a ring. In the
/// snapshot c is another node, which the ring blocks.
pub fn a_solve_its_constraint_reads() -> Family {
    let members = [
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        ("u", unknown_of("s")),
        ("c", over(&["s"])),
    ];
    Family::of(
        "a solve its own constraint reads",
        scope_r(members, [toy::named("problem", toy::ints([1], 1))]),
        [
            (r("s"), cycle()),
            (r("c"), blocked_at("0")),
            (r("u"), blocked_at("solve")),
        ],
    )
}

/// The solve inner owns v, tried at 1 and then at 2 under v - 2, and the
/// solve outer owns w, tried at -3 and then at -1 under v + w. It is there
/// for a node under a view, inner's, that answers as its path does in the
/// snapshot, whether that is answered already or not.
pub fn an_inner_solve_beside_an_outer_one() -> Family {
    let members = [
        ("inner", solve_of("v.problem", "v", "cv")),
        ("v", unknown_of("inner")),
        ("cv", toy::cell_over([sibling(&["v"]), toy::constant(-2)])),
        ("outer", solve_of("w.problem", "w", "cw")),
        ("w", unknown_of("outer")),
        ("cw", over(&["v", "w"])),
    ];
    let problems = [
        toy::named("v.problem", toy::ints([1, 2], 1)),
        toy::named("w.problem", toy::ints([-3, -1], 1)),
    ];
    Family::of(
        "an inner solve read under an outer solve's trials",
        scope_r(members, problems),
        [(r("v"), Got::Int(2)), (r("w"), Got::Int(-1))],
    )
}

/// A solve of the problem at the input `problem` over the member `unknown`
/// of R, under its member `constraint`.
fn solve_of(problem: &str, unknown: &str, constraint: &str) -> Declaration {
    toy::solve(
        toy::input(problem),
        [sibling(&[unknown])],
        [sibling(&[constraint])],
    )
}

/// The solves s1 and s2 of one problem, over u1 and u2, each tried at 1:
/// s2 under c2, which is u2, and s1 under c1, which reads u2 and then u1.
fn two_solves_alike() -> [(&'static str, Declaration); 6] {
    [
        ("s1", toy::solve_over(&["u1"], &[&["c1"]])),
        ("u1", unknown_of("s1")),
        ("c1", over(&["u2", "u1"])),
        ("s2", toy::solve_over(&["u2"], &[&["c2"]])),
        ("u2", unknown_of("s2")),
        ("c2", over(&["u2"])),
    ]
}

/// It is there for a ring that is not in the design: s2's lookup joins the
/// run of s1, whose trial then waits on s2. The lookup is made to miss, and
/// nothing answers "cycle".
pub fn a_solve_whose_trials_read_one_alike() -> Family {
    let problem = toy::named("problem", toy::ints([1], 1));
    Family::of(
        "a solve whose trials read a solve alike",
        scope_r(two_solves_alike(), [problem]),
        [(r("u1"), Got::Int(1)), (r("u2"), Got::Int(1))],
    )
}

/// The two solves alike, with a, which reads itself and e at once, and e,
/// which reads u2 and then a. It is there for a ring, that of a, found
/// while a node on it still waits, through e, on a lookup that is made to
/// miss at the same rest: e joins the ring once u2 is answered, and must
/// answer "cycle" whatever is asked beside it.
pub fn a_reader_of_a_solve_that_joins_a_ring() -> Family {
    let ring = [("a", pair("a", "e")), ("e", over(&["u2", "a"]))];
    let members = two_solves_alike().into_iter().chain(ring);
    let problem = toy::named("problem", toy::ints([1], 1));
    Family::of(
        "a reader of a solve that then joins a ring",
        scope_r(members, [problem]),
        [(r("a"), cycle()), (r("e"), cycle()), (r("u1"), Got::Int(1))],
    )
}
