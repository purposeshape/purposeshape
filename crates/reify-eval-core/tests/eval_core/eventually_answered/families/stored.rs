//! The families walked on a store that holds what an earlier core worked
//! out.

use reify_eval_core::{Input, InputKey};

use super::super::family::{Earlier, Family};
use super::solves::unknown_of;
use super::{over, pair, r, scope_r};
use crate::toy::{self, sibling};

/// `family`, walked on the store of a core that was asked for the members
/// of R named `asked` where each input of `otherwise` was as it says.
fn after(
    family: Family,
    otherwise: impl IntoIterator<Item = (InputKey, Input)>,
    asked: &[&str],
) -> Family {
    let otherwise: Vec<_> = otherwise.into_iter().collect();
    let earlier = Earlier {
        inputs: toy::with_changed(&family.inputs, &otherwise),
        asked: asked.iter().map(|name| r(name)).collect(),
    };
    Family {
        earlier: Some(earlier),
        ..family
    }
}

/// The solve s, whose answer is stored, tries u at 1 and then at 2 under c,
/// which is u + m. It is there for a lookup that checks the record of the
/// stored solve, waiting on m in the view it checks the record in, and
/// finds the solve again.
pub fn a_stored_solve() -> Family {
    let members = [
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        ("u", unknown_of("s")),
        ("c", over(&["u", "m"])),
        ("m", toy::cell(&["minus two"])),
    ];
    let others = [
        toy::named("problem", toy::ints([1, 2], 1)),
        toy::named("minus two", -2_i64),
        toy::named("unread", 0_i64),
    ];
    let family = Family::of(
        "a solve found in the store by a check of its record",
        scope_r(members, others),
        vec![r("s"), r("u"), r("m")],
    );
    after(family, [toy::named("unread", 1_i64)], &["s"])
}

/// a reads b, b reads c and c reads a, where a stored cell reads what "0"
/// binds, as each of them does. It is there for a ring whose members are
/// all lookups when it is first found.
pub fn a_ring_of_lookups() -> Family {
    let members = [
        ("a", over(&["b"])),
        ("b", over(&["c"])),
        ("c", over(&["a"])),
        ("l", toy::cell(&["one"])),
    ];
    let ring = vec![r("a"), r("b"), r("c")];
    let family = Family {
        on_a_ring: ring.clone(),
        ..Family::of(
            "a ring of three cells that start as lookups",
            scope_r(members, [toy::named("one", 1_i64)]),
            ring,
        )
    };
    after(family, [], &["l"])
}

/// a reads b where f holds and an input where it does not, and b the other
/// way about. Both are stored for another value of the input b reads, so a
/// follows its stored read of b, and b its own of the input, and each finds
/// nothing past it. It is there for lookups that wait on one another in a
/// chain, miss and run, in a design that is a ring only as text.
pub fn a_mutual_reference_that_is_no_ring() -> Family {
    let f = || toy::input("f");
    let members = [
        ("a", toy::choose(f(), sibling(&["b"]), toy::input("one"))),
        ("b", toy::choose(f(), toy::input("two"), sibling(&["a"]))),
    ];
    let others = [
        toy::named("f", true),
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
    ];
    let family = Family::of(
        "two cells that read each other on either side of a flag",
        scope_r(members, others),
        vec![r("a"), r("b")],
    );
    after(family, [toy::named("two", 3_i64)], &["a", "b"])
}

/// The solve s, whose constraint c reads m, is stored for a flag under
/// which m reads an input. Here m reads t, which reads s and x at once, and
/// x is a guard on itself. It is there for two rings found at one rest: one
/// through the lookup of s, which waits on m in the view it checks its
/// record in, and that of x, a body in the same view, which closes as the
/// lookup is made to miss.
pub fn a_checked_solve_beside_a_ring_in_its_check() -> Family {
    let flag = || toy::input("flag");
    let members = [
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        ("u", unknown_of("s")),
        ("c", over(&["u", "m"])),
        (
            "m",
            toy::choose(flag(), sibling(&["t"]), toy::input("five")),
        ),
        ("t", pair("s", "x")),
        ("x", toy::guard(sibling(&["x"]), "x.members")),
    ];
    let others = [
        toy::named("problem", toy::ints([1], 1)),
        toy::named("flag", true),
        toy::named("five", 5_i64),
        toy::named("x.members", toy::members([])),
    ];
    let family = Family {
        on_a_ring: vec![r("s"), r("x")],
        ..Family::of(
            "a stored solve whose check waits on it and on a ring",
            scope_r(members, others),
            vec![r("s"), r("x")],
        )
    };
    after(family, [toy::named("flag", false)], &["s"])
}
