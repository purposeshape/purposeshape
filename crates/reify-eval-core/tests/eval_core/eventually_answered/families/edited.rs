//! The families whose snapshot is edited from one a live request is on: what
//! it inherits is confirmed by a walk, entry by entry, which has waits of
//! its own (contract 4.4). In each, what is asked before the edit is what
//! the edited snapshot can inherit, and "before" and "after" are of the
//! edit.

use reify_eval_core::{Declaration, Input, InputKey, Kind};

use super::super::family::{Due, EditedFrom, Family, Sections};
use super::super::held_sections::{Hundreds, Sectioned};
use super::solves::unknown_of;
use super::stored::after;
use super::{cycle, over, r, scope_r};
use crate::toy::{self, Calls, Cell, Got, sibling};

/// `family`, its snapshot edited from one where each input of `before` was
/// as it says, on which a request for `asked` is live.
fn edited(
    family: Family,
    before: impl IntoIterator<Item = (InputKey, Input)>,
    asked: impl IntoIterator<Item = Due>,
) -> Family {
    Family {
        edited_from: Some(EditedFrom {
            before: before.into_iter().collect(),
            asked: asked.into_iter().collect(),
        }),
        ..family
    }
}

/// n reads b, b reads a, and a reads the input x: the design of the two
/// families after this.
fn a_reader_and_what_it_reads(name: &'static str, x: i64) -> Family {
    let members = [
        ("a", toy::cell(&["x"])),
        ("b", over(&["a"])),
        ("n", over(&["b"])),
    ];
    let others = [toy::named("x", x), toy::named("unread", 0_i64)];
    let asked = ["b", "a", "n"].map(|name| (r(name), Got::Int(x)));
    Family::of(name, scope_r(members, others), asked)
}

/// b is kept, and the edit changes the input a reads. It is there for an
/// entry checked again that waits on what it read, a, not confirmed yet:
/// for the walk, or for n, which the edited snapshot is the first to ask
/// for and which reads b before the walk comes to it.
pub fn a_reader_of_a_cell_that_changes() -> Family {
    edited(
        a_reader_and_what_it_reads("a kept reader of a cell the edit changes", 2),
        [toy::named("x", 1_i64)],
        [(r("b"), Got::Int(1))],
    )
}

/// The same, the edit changing an input nothing reads. It is there for a
/// walk that ends with nothing to check, and for the paths that wait on its
/// end alone.
pub fn a_reader_the_edit_leaves_alone() -> Family {
    edited(
        a_reader_and_what_it_reads("a kept reader the edit leaves alone", 1),
        [toy::named("unread", 1_i64)],
        [(r("b"), Got::Int(1))],
    )
}

/// c reads b, which is the hundreds of a, which reads the input x. The edit
/// changes what a answers and leaves what b does. It is there for a walk
/// that stops where an answer is as it was.
pub fn a_change_that_stops_below_a_reader() -> Family {
    let members = [
        ("a", toy::cell(&["x"])),
        ("b", toy::divided(over(&["a"]), toy::input("hundred"))),
        ("c", over(&["b"])),
    ];
    let others = [toy::named("x", 150_i64), toy::named("hundred", 100_i64)];
    edited(
        Family::of(
            "a kept reader of a cell that answers alike after the edit",
            scope_r(members, others),
            [
                (r("c"), Got::Int(1)),
                (r("b"), Got::Int(1)),
                (r("a"), Got::Int(150)),
            ],
        ),
        [toy::named("x", 100_i64)],
        [(r("c"), Got::Int(1))],
    )
}

/// d reads s, which runs a section over the input x that the edit changes,
/// and then u, over w, which it leaves alone; n reads u and is asked for
/// first on the edited snapshot. It is there for a path that is inherited
/// and demanded, u, while the walk waits on the section of s: nothing works
/// on it, and it is told once the walk ends, or once n has come for it.
pub fn an_inherited_path_beside_a_held_section() -> Family {
    let members = [
        ("s", Sectioned::<0>::of(toy::input("x"))),
        ("w", toy::cell(&["one"])),
        ("u", over(&["w"])),
        ("d", over(&["s", "u"])),
        ("n", over(&["u"])),
    ];
    let others = [toy::named("x", 2_i64), toy::named("one", 1_i64)];
    let family = Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "an inherited path demanded while the walk waits on a section",
            scope_r(members, others),
            [
                (r("d"), Got::Int(3)),
                (r("u"), Got::Int(1)),
                (r("n"), Got::Int(1)),
            ],
        )
    };
    edited(family, [toy::named("x", 1_i64)], [(r("d"), Got::Int(2))])
}

/// k reads the cell m where f holds and an input where it does not; m reads
/// s, which runs a section over the input x, and y runs one over x on the
/// other resource.
fn a_branch_over_a_section(
    name: &'static str,
    f: bool,
    asked: impl IntoIterator<Item = Due>,
) -> Family {
    let members = [
        ("s", Sectioned::<0>::of(toy::input("x"))),
        ("m", over(&["s"])),
        (
            "k",
            toy::choose(toy::input("f"), sibling(&["m"]), toy::input("five")),
        ),
        ("y", Sectioned::<1>::of(toy::input("x"))),
    ];
    let others = [
        toy::named("x", 2_i64),
        toy::named("f", f),
        toy::named("five", 5_i64),
    ];
    Family {
        sections: Sections::TwoAtOnce,
        ..Family::of(name, scope_r(members, others), asked)
    }
}

/// k stays on the branch over s, whose input the edit changes. The walk
/// comes to s before anything demanded waits on it, so its section waits
/// for a demanded path, and k comes for it through m. It is there for a
/// reader of an entry that waits, worked out from the start for k, while
/// the section of y, new to the edited snapshot, is in flight.
pub fn a_costly_node_under_a_reader_that_stays() -> Family {
    let family = a_branch_over_a_section(
        "a costly node under a kept reader that stays",
        true,
        [(r("k"), Got::Int(2)), (r("y"), Got::Int(2))],
    );
    edited(family, [toy::named("x", 1_i64)], [(r("k"), Got::Int(1))])
}

/// The edit turns k away from the branch over s, and changes what s reads.
/// It is there for an entry that waits for a demanded path, s, which none
/// comes for but a request for s itself: one made with that for k, while
/// the walk goes on, or once it has ended and let s go.
pub fn a_costly_node_under_a_reader_that_leaves() -> Family {
    let family = a_branch_over_a_section(
        "a costly node under a kept reader that leaves",
        false,
        [
            (r("k"), Got::Int(5)),
            (r("s"), Got::Int(2)),
            (r("y"), Got::Int(2)),
        ],
    );
    let before = [toy::named("x", 1_i64), toy::named("f", true)];
    edited(family, before, [(r("k"), Got::Int(1))])
}

/// k reads top where d holds, and an input where it does not; top reads a,
/// which reads b where f holds, and b reads a where h holds. Each of a and
/// b is stored as it reads the other, a by the core before this one and b
/// before the edit, which makes a ring of them and turns k away. It is
/// there for a ring that only the entry of the walk reaches, none of it
/// demanded: it waits whole, no body of it started, and the walk goes on to
/// its end; asked for, it answers "cycle".
///
/// That the walk meets the ring shows in no count: where ring-breaking does
/// not look from the walk's entry, the walk stands still at it.
pub fn a_ring_only_the_walk_reaches() -> Family {
    let flagged = |flag: &str, other: &str| {
        toy::choose(toy::input(flag), sibling(&[other]), toy::input("one"))
    };
    let members = [
        ("a", flagged("f", "b")),
        ("b", flagged("h", "a")),
        ("top", over(&["a", "b"])),
        (
            "k",
            toy::choose(toy::input("d"), sibling(&["top"]), toy::input("five")),
        ),
    ];
    let others = [
        toy::named("f", true),
        toy::named("h", true),
        toy::named("d", false),
        toy::named("one", 1_i64),
        toy::named("five", 5_i64),
    ];
    let family = Family::of(
        "a ring no demanded path waits on, which the walk comes to",
        scope_r(members, others),
        [(r("k"), Got::Int(5)), (r("a"), cycle()), (r("b"), cycle())],
    );
    let family = after(family, [toy::named("h", false)], &["a"]);
    let before = [toy::named("f", false), toy::named("d", true)];
    edited(family, before, [(r("k"), Got::Int(2))])
}

/// a reads b, b reads c, and c reads a where f holds, which the edit makes
/// so; the core before this one stored a choice made where f holds, l. So c
/// is looked up as the walk works on it, a and b are checked again, and
/// their ring is found before the walk is at its end. It is there for a
/// ring whose lookups start again one by one, each still waited on by a
/// demanded path though the one started before it no longer waits.
pub fn a_ring_the_edit_makes() -> Family {
    let where_f = |then: &str| toy::choose(toy::input("f"), sibling(&[then]), toy::input("one"));
    let members = [
        ("a", over(&["b"])),
        ("b", over(&["c"])),
        ("c", where_f("a")),
        ("l", where_f("o")),
        ("o", toy::cell(&["one"])),
    ];
    let others = [toy::named("f", true), toy::named("one", 1_i64)];
    let family = Family::of(
        "a ring of three kept cells that the edit makes",
        scope_r(members, others),
        ["a", "b", "c"].map(|name| (r(name), cycle())),
    );
    let family = after(family, [], &["l"]);
    edited(family, [toy::named("f", false)], [(r("a"), Got::Int(1))])
}

/// The solve s, kept through its unknown u, tries u at 1 and then at 2 under
/// c, which is u + m; the edit changes what m answers, and with that the
/// candidate that holds. It is there for a node that opened views checked
/// again on what they read, m, and answered again, as the entry the walk
/// works on, while nothing demanded waits on it.
pub fn a_kept_solve() -> Family {
    let members = [
        ("s", toy::solve_over(&["u"], &[&["c"]])),
        ("u", unknown_of("s")),
        ("c", over(&["u", "m"])),
        ("m", toy::cell(&["x"])),
    ];
    let others = [
        toy::named("problem", toy::ints([1, 2], 1)),
        toy::named("x", -2_i64),
    ];
    let family = Family::of(
        "a kept solve whose constraint reads what the edit changes",
        scope_r(members, others),
        [
            (r("u"), Got::Int(2)),
            (r("s"), Got::solution(2)),
            (r("m"), Got::Int(-2)),
        ],
    );
    edited(family, [toy::named("x", -1_i64)], [(r("u"), Got::Int(1))])
}

/// The call p, with its child, is kept over an edit nothing they read
/// changes, and n, asked for first on the edited snapshot, reads p. It is
/// there for a call checked again, for n, which declares its child again as
/// it was recorded and goes on past it; and, where a budget ends the request
/// for p meanwhile, for one that has left the index as it does so.
pub fn a_kept_call_and_its_child() -> Family {
    let calls = Calls(vec![toy::site(&[1], false, 1, Declaration::new(Cell::ID))]);
    let members = [
        ("p", toy::call([toy::input("five")], toy::input("calls"))),
        ("n", over(&["p"])),
    ];
    let others = [
        toy::named("calls", calls),
        toy::named("five", 5_i64),
        toy::named("unread", 0_i64),
    ];
    let child = r("p").child(toy::call_step(&[1], None));
    let family = Family::of(
        "a kept call and its child, which the edit leaves alone",
        scope_r(members, others),
        [
            (r("p"), Got::Int(11)),
            (child, Got::Int(6)),
            (r("n"), Got::Int(11)),
        ],
    );
    edited(
        family,
        [toy::named("unread", 1_i64)],
        [(r("p"), Got::Int(11))],
    )
}

/// k reads the call e where f holds, and an input where it does not. e reads
/// x, then its first child, then the input i with its second; x runs a
/// section over i and answers alike after the edit, which changes i and
/// turns k away from e. m reads x and n reads k, both asked for first on the
/// edited snapshot. It is there for a call that leaves the index while it
/// is checked again: the walk checks e, which waits on the section of x
/// that m has started, and n has k answered meanwhile, which lets go of e;
/// then x answers, and e goes on to declare its first child again.
pub fn a_call_let_go_while_it_is_checked() -> Family {
    let child = || Declaration::new(Cell::ID);
    let calls = Calls(vec![
        toy::site(&[1], false, 1, child()),
        toy::site(&[2], false, 2, child()).reading_beside(),
    ]);
    let e = toy::call([sibling(&["x"])], toy::input("calls")).bind(toy::BESIDE, toy::input("i"));
    let members = [
        ("x", Hundreds::of(toy::input("i"))),
        ("e", e),
        (
            "k",
            toy::choose(toy::input("f"), sibling(&["e"]), toy::input("seven")),
        ),
        ("m", over(&["x"])),
        ("n", over(&["k"])),
    ];
    let others = [
        toy::named("calls", calls),
        toy::named("i", 150_i64),
        toy::named("f", false),
        toy::named("seven", 7_i64),
    ];
    let family = Family {
        sections: Sections::OneAtATime,
        ..Family::of(
            "a kept call let go of while it is checked again",
            scope_r(members, others),
            [
                (r("k"), Got::Int(7)),
                (r("m"), Got::Int(1)),
                (r("n"), Got::Int(7)),
            ],
        )
    };
    let before = [toy::named("i", 100_i64), toy::named("f", true)];
    edited(family, before, [(r("k"), Got::Int(106))])
}
