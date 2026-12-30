//! The families of the walks, each a design of a few nodes under root scope
//! R. Each says what it is there to reach.

use reify_eval_core::{Binding, Declaration, Input, InputKey, Kind, Path, Step};

use super::family::{Family, Sections};
use super::held_sections::Sectioned;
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
    Family {
        name: "a diamond of cells",
        inputs: scope_r(members, [toy::named("one", 1_i64)]),
        asked: vec![r("d"), r("b"), r("c")],
        on_a_ring: Vec::new(),
        sections: Sections::None,
    }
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
        name: "a ring of two cells and a reader of it",
        inputs: scope_r(members, [toy::named("one", 1_i64)]),
        asked: vec![r("a"), r("b"), r("c")],
        on_a_ring: vec![r("a"), r("b")],
        sections: Sections::None,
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
        name: "a ring of three cells",
        inputs: scope_r(members, []),
        asked: vec![r("a"), r("b"), r("c")],
        on_a_ring: vec![r("a"), r("b"), r("c")],
        sections: Sections::None,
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
        name: "a cell reading itself and one reading below itself",
        inputs: scope_r(members, []),
        asked: vec![r("a"), r("b"), r("c")],
        on_a_ring: vec![r("a"), r("b")],
        sections: Sections::None,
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
        name: "a ring through a member of a guard and its condition",
        inputs: scope_r(members, others),
        on_a_ring: asked.clone(),
        asked,
        sections: Sections::None,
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
    Family {
        name: "a call, its child and a reader of the child",
        inputs: scope_r(members, others),
        asked: vec![r("p"), child, r("n")],
        on_a_ring: Vec::new(),
        sections: Sections::None,
    }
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
        name: "sections on two resources and a reader of both",
        inputs: scope_r(two_sections_and_their_reader(), one_and_two()),
        asked: vec![r("d"), r("x"), r("y")],
        on_a_ring: Vec::new(),
        sections: Sections::OnTwoResources,
    }
}

/// The two sections and their reader, beside a ring of a and b. It is there
/// for a ring that stands while a section is held: the core looks for rings
/// only once no section runs.
pub fn sections_beside_a_ring() -> Family {
    let ring = [("a", over(&["b"])), ("b", over(&["a"]))];
    let members = two_sections_and_their_reader().into_iter().chain(ring);
    Family {
        name: "sections on two resources beside a ring of two cells",
        inputs: scope_r(members, one_and_two()),
        asked: vec![r("d"), r("a"), r("b")],
        on_a_ring: vec![r("a"), r("b")],
        sections: Sections::OnTwoResources,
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
        name: "a reader that goes on past one ring and joins another",
        inputs: scope_r(members, []),
        asked: vec![r("a"), r("e")],
        on_a_ring: vec![r("a"), r("e")],
        sections: Sections::None,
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
        name: "a reader that goes on past one ring and joins one of two cells",
        inputs: scope_r(members, []),
        asked: vec![r("a"), r("e")],
        on_a_ring: vec![r("a"), r("e")],
        sections: Sections::None,
    }
}
