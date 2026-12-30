//! The families of the walks, each a design of a few nodes under root scope
//! R. Each says what it is there to reach. Those here hold cells, calls and
//! sections, on an empty store; solves.rs holds those with solves, and
//! stored.rs those on a store that holds results.

pub mod solves;
pub mod stored;

use reify_eval_core::{Binding, Declaration, Input, InputKey, Kind, Limit, Path, Ref, Step};

use super::family::{Family, Sections};
use super::held_sections::{PanicsInItsSection, Sectioned};
use super::kinds::Onward;
use crate::toy::{self, Calls, Cell, Pair, sibling};

/// R/`name`.
fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// The inputs of root scope R with `members`, beside `others`.
fn scope_r<'a>(
    members: impl IntoIterator<Item = (&'a str, Declaration)>,
    others: impl IntoIterator<Item = (InputKey, Input)>,
) -> Vec<(InputKey, Input)> {
    let mut inputs: Vec<_> = others.into_iter().collect();
    inputs.extend(toy::root_scope("R", toy::members(members)));
    inputs
}

/// A cell adding the members of R named `names`.
fn over(names: &[&str]) -> Declaration {
    toy::cell_over(names.iter().map(|name| sibling(&[name])))
}

/// A pair, which reads the members of R named `first` and `second` in one
/// read.
fn pair(first: &str, second: &str) -> Declaration {
    Declaration::new(Pair::ID)
        .bind("0", sibling(&[first]))
        .bind("1", sibling(&[second]))
}

/// d reads b and then c, and each of the two reads a, which reads an input.
/// It is there for a body's read, a lookup's read and, b and c being
/// declared alike, a lookup that follows or joins the run of the other.
pub fn a_diamond() -> Family {
    let members = [
        ("a", toy::cell(&["one"])),
        ("b", over(&["a"])),
        ("c", over(&["a"])),
        ("d", over(&["b", "c"])),
    ];
    Family::of(
        "a diamond of cells",
        scope_r(members, [toy::named("one", 1_i64)]),
        vec![r("d"), r("b"), r("c")],
    )
}

/// a and b read each other, and c reads a. It is there for a ring of two
/// bodies and for a reader the ring blocks.
pub fn a_ring_of_two_and_its_reader() -> Family {
    let on_the_ring = |other: &str| toy::cell_over([sibling(&[other]), toy::input("one")]);
    let members = [
        ("a", on_the_ring("b")),
        ("b", on_the_ring("a")),
        ("c", over(&["a"])),
    ];
    Family {
        on_a_ring: vec![r("a"), r("b")],
        ..Family::of(
            "a ring of two cells and a reader of it",
            scope_r(members, [toy::named("one", 1_i64)]),
            vec![r("a"), r("b"), r("c")],
        )
    }
}

/// a reads b, b reads c and c reads a. It is there for a ring some member
/// of which is still a lookup when it is first found: the core makes that
/// one miss, and finds the ring again a rest later.
pub fn a_ring_of_three() -> Family {
    let members = [
        ("a", over(&["b"])),
        ("b", over(&["c"])),
        ("c", over(&["a"])),
    ];
    Family {
        on_a_ring: vec![r("a"), r("b"), r("c")],
        ..Family::of(
            "a ring of three cells",
            scope_r(members, []),
            vec![r("a"), r("b"), r("c")],
        )
    }
}

/// a reads itself, b reads the place x below itself, and c reads a. It is
/// there for a ring of one body, and for one of a body and a path that
/// waits on it as its parent.
pub fn cells_that_wait_on_themselves() -> Family {
    let members = [
        ("a", over(&["a"])),
        ("b", toy::cell_over([sibling(&["b", "x"])])),
        ("c", over(&["a"])),
    ];
    Family {
        on_a_ring: vec![r("a"), r("b")],
        ..Family::of(
            "a cell reading itself and one reading below itself",
            scope_r(members, []),
            vec![r("a"), r("b"), r("c")],
        )
    }
}

/// a reads the member x of the guard g, whose condition reads a. It is
/// there for a ring through a path that waits on its parent, x, which
/// answers "cycle" with it.
pub fn a_ring_through_a_guard() -> Family {
    let members = [
        ("a", toy::cell_over([sibling(&["g", "x"])])),
        ("g", toy::guard(sibling(&["a"]), "g.members")),
    ];
    let under_g = toy::members([("x", toy::cell(&["one"]))]);
    let others = [toy::named("g.members", under_g), toy::named("one", 1_i64)];
    let asked = vec![r("a"), r("g"), toy::below("R", &["g", "x"])];
    Family {
        on_a_ring: asked.clone(),
        ..Family::of(
            "a ring through a member of a guard and its condition",
            scope_r(members, others),
            asked,
        )
    }
}

/// The call p declares one child, and n reads that child. It is there for
/// a path that waits on its parent until the parent's run declares it, for
/// a declarer that waits on its child, and for a declarer dropped as it
/// declares the child its last waiter waited through.
pub fn a_call_and_its_child() -> Family {
    let step = toy::call_step(&[1], None);
    let child = r("p").child(step.clone());
    let calls = Calls(vec![toy::site(&[1], false, 1, Declaration::new(Cell::ID))]);
    let members = [
        ("p", toy::call([toy::input("five")], toy::input("calls"))),
        (
            "n",
            toy::cell_over([Binding::Declarer(vec![Step::named("p"), step])]),
        ),
    ];
    let others = [toy::named("calls", calls), toy::named("five", 5_i64)];
    Family::of(
        "a call, its child and a reader of the child",
        scope_r(members, others),
        vec![r("p"), child, r("n")],
    )
}

/// x and y each run a section, on a resource of its own, and d reads both
/// at once.
fn two_sections_and_their_reader() -> [(&'static str, Declaration); 3] {
    [
        ("x", Sectioned::<0>::of(toy::input("one"))),
        ("y", Sectioned::<1>::of(toy::input("two"))),
        ("d", pair("x", "y")),
    ]
}

fn one_and_two() -> [(InputKey, Input); 2] {
    [toy::named("one", 1_i64), toy::named("two", 2_i64)]
}

/// It is there for bodies that wait on sections of two resources, delivered
/// in either order.
pub fn sections_on_two_resources() -> Family {
    Family {
        sections: Sections::TwoAtOnce,
        ..Family::of(
            "sections on two resources and a reader of both",
            scope_r(two_sections_and_their_reader(), one_and_two()),
            vec![r("d"), r("x"), r("y")],
        )
    }
}

/// The two sections and their reader, beside a ring of a and b. It is there
/// for a ring that stands while a section is held: the core looks for rings
/// only once no section runs.
pub fn sections_beside_a_ring() -> Family {
    let ring = [("a", over(&["b"])), ("b", over(&["a"]))];
    let members = two_sections_and_their_reader().into_iter().chain(ring);
    Family {
        on_a_ring: vec![r("a"), r("b")],
        sections: Sections::TwoAtOnce,
        ..Family::of(
            "sections on two resources beside a ring of two cells",
            scope_r(members, one_and_two()),
            vec![r("d"), r("a"), r("b")],
        )
    }
}

/// r reads itself; a reads itself and e at once; e reads r, goes on when
/// that fails, and then reads a. It is there for a ring found while a node
/// on it still waits on another ring: e joins a's ring only once r's is
/// answered, and must answer "cycle" whichever is asked first.
pub fn a_reader_that_goes_on_past_a_ring_to_join_another() -> Family {
    let members = [
        ("r", over(&["r"])),
        ("a", pair("a", "e")),
        ("e", Onward::of(sibling(&["r"]), sibling(&["a"]))),
    ];
    Family {
        on_a_ring: vec![r("a"), r("e")],
        ..Family::of(
            "a reader that goes on past one ring and joins another",
            scope_r(members, []),
            vec![r("a"), r("e")],
        )
    }
}

/// The same with the ring of a in two nodes: a reads b and e at once, and b
/// reads a. Whether b is a lookup or a body as r's ring is found turns on
/// the order of ready work alone.
pub fn a_reader_that_goes_on_past_a_ring_to_join_one_of_two() -> Family {
    let members = [
        ("r", over(&["r"])),
        ("a", pair("b", "e")),
        ("b", over(&["a"])),
        ("e", Onward::of(sibling(&["r"]), sibling(&["a"]))),
    ];
    Family {
        on_a_ring: vec![r("a"), r("e")],
        ..Family::of(
            "a reader that goes on past one ring and joins one of two cells",
            scope_r(members, []),
            vec![r("a"), r("e")],
        )
    }
}

/// a and b, declared alike, each run a section over s, which runs one of
/// its own. It is there for a lookup that joins the run of a node alike
/// while that run's section is held, and for a run dropped while a lookup
/// has joined it.
pub fn alike_over_a_held_section() -> Family {
    let over_s = || Sectioned::<1>::of(sibling(&["s"]));
    let members = [
        ("s", Sectioned::<0>::of(toy::input("one"))),
        ("a", over_s()),
        ("b", over_s()),
    ];
    let inputs = scope_r(members, [toy::named("one", 1_i64)]);
    let name = "two nodes alike, each a section over a held section";
    Family {
        sections: Sections::OneAtATime,
        ..Family::of(name, inputs, vec![r("a"), r("b")])
    }
}

/// The diamond, with d and b urgent. It is there for a node that is ready
/// at the priority of c when what d needs comes to wait on it.
pub fn a_diamond_at_two_priorities() -> Family {
    Family {
        name: "a diamond of cells asked at two priorities",
        urgent: vec![r("d"), r("b")],
        ..a_diamond()
    }
}

/// The section of z panics, and c reads z; d reads x and z at once, and x
/// runs a section on the other resource. It is there for a failure outside
/// the inputs, which leaves c and d pending while x answers.
pub fn a_section_that_panics() -> Family {
    let members = [
        ("x", Sectioned::<0>::of(toy::input("one"))),
        ("z", PanicsInItsSection::declared()),
        ("c", over(&["z"])),
        ("d", pair("x", "z")),
    ];
    let inputs = scope_r(members, [toy::named("one", 1_i64)]);
    let name = "a section that panics beside one that does not";
    Family {
        pending: vec![r("c"), r("d")],
        sections: Sections::TwoAtOnce,
        ..Family::of(name, inputs, vec![r("c"), r("d"), r("x")])
    }
}

/// The call v declares a call of its own recipe, which declares another,
/// without end, where a path may be 3 steps deep; w reads v. It is there
/// for a body that would declare children for ever, which the depth setting
/// stops.
pub fn a_call_that_calls_itself() -> Family {
    let callee =
        Declaration::new(toy::Call::ID).bind("calls", Binding::Passed(Ref::binding("calls")));
    let calls = Calls(vec![toy::site(&[1], false, 1, callee)]);
    let v = toy::call([toy::input("one")], toy::input("calls"));
    let others = [
        toy::named("calls", calls),
        toy::named("one", 1_i64),
        toy::limit(Limit::Depth, 3),
    ];
    let step = || toy::call_step(&[1], None);
    let too_deep = [step(), step(), step()]
        .into_iter()
        .fold(r("v"), |path, step| path.child(step));
    let asked = vec![r("v"), r("w"), too_deep];
    Family::of(
        "a call that calls itself, as deep as a path may be",
        scope_r([("v", v), ("w", over(&["v"]))], others),
        asked,
    )
}

/// The call p reads x and its one child in one read; x reads p, and the
/// child reads y, which is on a ring with z. It is there for a child whose
/// declarer is answered, on one ring, while the child waits on another: it
/// answers as it was declared, blocked by y, whether it is asked before p
/// or after.
pub fn a_child_whose_declarer_ends_on_a_ring() -> Family {
    let callee = Declaration::new(Cell::ID).bind("1", Binding::Passed(Ref::binding("y")));
    let calls = Calls(vec![toy::site(&[1], false, 1, callee).reading_beside()]);
    let p = toy::call([], toy::input("calls"))
        .bind(toy::BESIDE, sibling(&["x"]))
        .bind("y", sibling(&["y"]));
    let members = [
        ("p", p),
        ("x", over(&["p"])),
        ("y", over(&["z"])),
        ("z", over(&["y"])),
    ];
    let child = r("p").child(toy::call_step(&[1], None));
    let name = "a child whose declarer is on one ring, waiting on another";
    Family {
        on_a_ring: vec![r("p"), r("x")],
        ..Family::of(
            name,
            scope_r(members, [toy::named("calls", calls)]),
            vec![r("p"), child, r("x")],
        )
    }
}
