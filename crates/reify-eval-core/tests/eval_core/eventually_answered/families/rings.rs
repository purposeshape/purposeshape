//! The families with rings of waits, on an empty store.

use reify_eval_core::{Binding, Declaration, Kind, Ref};

use super::super::family::Family;
use super::super::kinds::Onward;
use super::{blocked_at, cycle, over, pair, r, scope_r};
use crate::toy::{self, Calls, Cell, sibling};

/// a and b read each other, and c reads a. It is there for a ring of two
/// bodies and for a reader the ring blocks.
pub fn a_ring_of_two_and_its_reader() -> Family {
    let on_the_ring = |other: &str| toy::cell_over([sibling(&[other]), toy::input("one")]);
    let members = [
        ("a", on_the_ring("b")),
        ("b", on_the_ring("a")),
        ("c", over(&["a"])),
    ];
    Family::of(
        "a ring of two cells and a reader of it",
        scope_r(members, [toy::named("one", 1_i64)]),
        [
            (r("a"), cycle()),
            (r("b"), cycle()),
            (r("c"), blocked_at("0")),
        ],
    )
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
    Family::of(
        "a ring of three cells",
        scope_r(members, []),
        ["a", "b", "c"].map(|name| (r(name), cycle())),
    )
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
    Family::of(
        "a cell reading itself and one reading below itself",
        scope_r(members, []),
        [
            (r("a"), cycle()),
            (r("b"), cycle()),
            (r("c"), blocked_at("0")),
        ],
    )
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
    Family::of(
        "a ring through a member of a guard and its condition",
        scope_r(members, others),
        [r("a"), r("g"), toy::below("R", &["g", "x"])].map(|path| (path, cycle())),
    )
}

/// r reads itself; u reads v, and v reads u and r in one read; c reads u,
/// and w reads r and c in one read. It is there for two rings that stand at
/// one rest, the second reading the first, so that the search for rings
/// comes from one to the other it has found already; and for w and c, which
/// lead to both and are on neither: c is blocked by u, and w, a pair, hands
/// on r's failure.
pub fn a_ring_that_reads_another() -> Family {
    let members = [
        ("r", over(&["r"])),
        ("u", over(&["v"])),
        ("v", pair("u", "r")),
        ("c", over(&["u"])),
        ("w", pair("r", "c")),
    ];
    Family::of(
        "a ring of two cells that reads a cell reading itself",
        scope_r(members, []),
        [
            (r("r"), cycle()),
            (r("u"), cycle()),
            (r("v"), cycle()),
            (r("w"), cycle()),
            (r("c"), blocked_at("0")),
        ],
    )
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
    Family::of(
        "a reader that goes on past one ring and joins another",
        scope_r(members, []),
        [(r("a"), cycle()), (r("e"), cycle())],
    )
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
    Family::of(
        "a reader that goes on past one ring and joins one of two cells",
        scope_r(members, []),
        [(r("a"), cycle()), (r("e"), cycle())],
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
    Family::of(
        "a child whose declarer is on one ring, waiting on another",
        scope_r(members, [toy::named("calls", calls)]),
        [
            (r("p"), cycle()),
            (child, blocked_at("1")),
            (r("x"), cycle()),
        ],
    )
}
