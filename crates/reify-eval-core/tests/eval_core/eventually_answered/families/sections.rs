//! The families whose nodes run sections, on an empty store.

use reify_eval_core::{Binding, Declaration, Input, InputKey, Kind, Ref, Step};

use super::super::family::{Family, Sections};
use super::super::held_sections::{PanicsInItsSection, Sectioned};
use super::{cycle, over, pair, r, scope_r};
use crate::toy::{self, CallSite, Calls, Cell, Got, sibling};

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
            [
                (r("d"), Got::Int(3)),
                (r("x"), Got::Int(1)),
                (r("y"), Got::Int(2)),
            ],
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
        sections: Sections::TwoAtOnce,
        ..Family::of(
            "sections on two resources beside a ring of two cells",
            scope_r(members, one_and_two()),
            [(r("d"), Got::Int(3)), (r("a"), cycle()), (r("b"), cycle())],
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
    Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "two nodes alike, each a section over a held section",
            scope_r(members, [toy::named("one", 1_i64)]),
            [(r("a"), Got::Int(1)), (r("b"), Got::Int(1))],
        )
    }
}

/// The call p declares one child, which runs a section, and n reads that
/// child. It is there for a call dropped while its child's section is in
/// flight, which declares the child again as it runs again.
pub fn a_call_whose_child_runs_a_section() -> Family {
    let site = CallSite {
        argument: String::from("of"),
        ..toy::site(&[1], false, 1, Sectioned::<0>::callee())
    };
    let step = toy::call_step(&[1], None);
    let child = r("p").child(step.clone());
    let to_the_child = Binding::Declarer(vec![Step::named("p"), step]);
    let members = [
        ("p", toy::call([toy::input("five")], toy::input("calls"))),
        ("n", toy::cell_over([to_the_child])),
    ];
    let others = [
        toy::named("calls", Calls(vec![site])),
        toy::named("five", 5_i64),
    ];
    Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "a call whose child runs a section",
            scope_r(members, others),
            [
                (r("p"), Got::Int(11)),
                (child, Got::Int(6)),
                (r("n"), Got::Int(6)),
            ],
        )
    }
}

/// The call p declares one child, a cell that reads s, which runs a
/// section. It is there for a call dropped while its child waits on what it
/// reads, which declares the child again as it runs again.
pub fn a_call_whose_child_reads_a_section() -> Family {
    let callee = Declaration::new(Cell::ID).bind("1", Binding::Passed(Ref::binding("s")));
    let calls = Calls(vec![toy::site(&[1], false, 1, callee)]);
    let p = toy::call([toy::input("five")], toy::input("calls")).bind("s", sibling(&["s"]));
    let members = [("p", p), ("s", Sectioned::<0>::of(toy::input("one")))];
    let others = [
        toy::named("calls", calls),
        toy::named("five", 5_i64),
        toy::named("one", 1_i64),
    ];
    let child = r("p").child(toy::call_step(&[1], None));
    Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "a call whose child reads a node that runs a section",
            scope_r(members, others),
            [
                (r("p"), Got::Int(12)),
                (child, Got::Int(7)),
                (r("s"), Got::Int(1)),
            ],
        )
    }
}

/// The section of z panics, and c reads z; d reads x and z at once, and x
/// runs a section on the other resource. It is there for a failure outside
/// the inputs, which leaves c and d pending while x answers.
pub fn a_section_that_panics() -> Family {
    let z = PanicsInItsSection::of(toy::input("one"), toy::input("yes"));
    let members = [
        ("x", Sectioned::<0>::of(toy::input("one"))),
        ("z", z),
        ("c", over(&["z"])),
        ("d", pair("x", "z")),
    ];
    let others = [toy::named("one", 1_i64), toy::named("yes", true)];
    Family {
        sections: Sections::TwoAtOnce,
        ..Family::of(
            "a section that panics beside one that does not",
            scope_r(members, others),
            [
                (r("c"), PanicsInItsSection::leaves_pending()),
                (r("d"), PanicsInItsSection::leaves_pending()),
                (r("x"), Got::Int(1)),
            ],
        )
    }
}

/// b and c read a, and then b's section panics where c answers. It is there
/// for a lookup of c that joins the run of b, alike up to its first read,
/// and must have let go of it when b fails outside the inputs.
pub fn alike_until_one_fails_outside() -> Family {
    let then = |panics: &str| PanicsInItsSection::of(sibling(&["a"]), toy::input(panics));
    let members = [
        ("a", toy::cell(&["one"])),
        ("b", then("yes")),
        ("c", then("no")),
    ];
    let others = [
        toy::named("one", 1_i64),
        toy::named("yes", true),
        toy::named("no", false),
    ];
    Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "two nodes alike in their first read, one then failing outside the inputs",
            scope_r(members, others),
            [
                (r("b"), PanicsInItsSection::leaves_pending()),
                (r("c"), Got::Int(1)),
            ],
        )
    }
}
