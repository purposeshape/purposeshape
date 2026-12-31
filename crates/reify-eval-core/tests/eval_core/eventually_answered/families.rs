//! The families of the walks, each a design of a few nodes under root scope
//! R. Each says what it is there to reach. Those here hold cells and calls
//! on an empty store; rings.rs holds those with rings of waits, sections.rs
//! those whose nodes run sections, solves.rs those with solves, stored.rs
//! those on a store that holds results, and edited.rs those whose snapshot
//! is edited under a live request.

pub mod edited;
pub mod rings;
pub mod sections;
pub mod solves;
pub mod stored;

use reify_eval_core::{
    Binding, Declaration, Failure, Input, InputKey, Kind, Limit, Path, Ref, Step,
};

use super::family::Family;
use crate::toy::{self, Calls, Cell, Got, Pair, sibling};

/// R/`name`.
fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// What is due on a ring of waits.
fn cycle() -> Got {
    Got::Failed(Failure::Cycle)
}

/// What is due at a node whose read of its binding `binding` failed.
fn blocked_at(binding: &str) -> Got {
    let at = Ref::binding(binding);
    Got::Failed(Failure::BlockedBy { at })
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
        [
            (r("d"), Got::Int(2)),
            (r("b"), Got::Int(1)),
            (r("c"), Got::Int(1)),
        ],
    )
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

/// b reads a and then c; c reads a and then an input. It is there for a
/// lookup of c that joins the run of b, alike up to its first read, and
/// must have let go of it when b comes to wait on c.
pub fn cells_alike_until_one_reads_the_other() -> Family {
    let members = [
        ("a", toy::cell(&["one"])),
        ("b", over(&["a", "c"])),
        ("c", toy::cell_over([sibling(&["a"]), toy::input("one")])),
    ];
    Family::of(
        "two cells alike in their first read, one then reading the other",
        scope_r(members, [toy::named("one", 1_i64)]),
        [(r("b"), Got::Int(3)), (r("c"), Got::Int(2))],
    )
}

/// p reads the member "nowhere", which R does not declare, and a in one
/// read. It is there for a body that waits on several nodes one of which is
/// answered as soon as it is asked for, before the others are.
pub fn a_pair_over_a_member_not_declared() -> Family {
    let members = [("p", pair("nowhere", "a")), ("a", toy::cell(&["one"]))];
    Family::of(
        "a pair over a member that is not declared and a cell",
        scope_r(members, [toy::named("one", 1_i64)]),
        [
            (r("p"), Got::Absent),
            (r("a"), Got::Int(1)),
            (r("nowhere"), Got::Absent),
        ],
    )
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
        [
            (r("p"), Got::Int(11)),
            (child, Got::Int(6)),
            (r("n"), Got::Int(6)),
        ],
    )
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
    Family::of(
        "a call that calls itself, as deep as a path may be",
        scope_r([("v", v), ("w", over(&["v"]))], others),
        [
            (r("v"), Got::Failed(toy::blocked_by_child(step()))),
            (r("w"), blocked_at("0")),
            (too_deep, Got::Failed(Failure::TooDeep { limit: 3 })),
        ],
    )
}
