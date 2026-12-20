//! The two-places test of contract 5.4, over one table with an entry for
//! every toy kind: a result must not contain where it is. The check is the
//! one offered to every crate that writes kinds
//! (`reify_eval_kind_checks::check`); this file holds the toy kinds' table.

use std::thread::ThreadId;

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Input, InputKey, Kind, KindId, Outcome, Produced, Ref,
};
use reify_eval_kind_checks::{
    Entry, Mismatch, Unrelated, check, every_kind_has_one_entry, same_as,
};

use crate::toy::{
    self, Call, Cell, Collection, Guard, HeldBox, Measure, NondetShape, Part, Scope, Shape, Solve,
    Solved, ToyKernel, Watch,
};

/// The table: one entry per toy kind in `toy::TOY_KINDS`.
fn table() -> Vec<Entry> {
    vec![
        Entry {
            kind: Cell::ID,
            subject: toy::cell_over([toy::sibling(&["x"]), toy::input("v")]),
            siblings: vec![("x", toy::cell(&["v"]))],
            inputs: vec![toy::named("v", 3_i64)],
            same: same_as::<i64>,
        },
        Entry {
            kind: Scope::ID,
            subject: toy::scope("inner"),
            siblings: Vec::new(),
            inputs: vec![toy::named(
                "inner",
                toy::members([("m", toy::cell(&["v"]))]),
            )],
            same: same_as::<toy::Members>,
        },
        Entry {
            kind: Guard::ID,
            subject: toy::guard(toy::input("holds"), "inner"),
            siblings: Vec::new(),
            inputs: vec![
                toy::named("holds", true),
                toy::named("inner", toy::members([("m", toy::cell(&["v"]))])),
            ],
            same: same_as::<toy::Members>,
        },
        Entry {
            kind: Collection::ID,
            subject: toy::collection(toy::input("n"), toy::input("element")),
            siblings: Vec::new(),
            inputs: vec![
                toy::named("n", 3_i64),
                toy::named("element", toy::cell(&["v"])),
            ],
            same: same_as::<toy::Elements>,
        },
        shape_entry(),
        Entry {
            kind: NondetShape::ID,
            subject: toy::nondet_shape("side"),
            ..shape_entry()
        },
        Entry {
            kind: Measure::ID,
            subject: toy::measure(toy::sibling(&["s"])),
            siblings: vec![("s", toy::shape("side"))],
            inputs: vec![toy::named("side", 2_i64)],
            same: same_as::<i64>,
        },
        Entry {
            kind: Call::ID,
            subject: toy::call([toy::input("v")], toy::input("calls")),
            siblings: Vec::new(),
            inputs: vec![
                toy::named("v", 3_i64),
                toy::named(
                    "calls",
                    toy::Calls(vec![toy::site(&[1], false, 0, Declaration::new(Cell::ID))]),
                ),
            ],
            same: same_as::<i64>,
        },
    ]
    .into_iter()
    .chain(solve_entries())
    .collect()
}

fn shape_entry() -> Entry {
    Entry {
        kind: Shape::ID,
        subject: toy::shape("side"),
        siblings: Vec::new(),
        inputs: vec![toy::named("side", 2_i64)],
        same: same_as::<toy::BoxShape>,
    }
}

/// A solve whose unknown "u" is the solved int of the solve beside it,
/// "s", and whose constraint "c" holds where u is 2 or more.
fn solve_siblings(solve_at: &[&str]) -> Vec<(&'static str, Declaration)> {
    let at_least_two = toy::cell_over([
        toy::sibling(&["u"]),
        Binding::Constant(toy::input_of(-2_i64)),
    ]);
    vec![
        ("u", toy::solved_int(toy::sibling(solve_at), 0)),
        ("c", at_least_two),
    ]
}

/// The problem of the solve entries: u is 1 or 2.
fn ints_problem() -> (InputKey, Input) {
    let candidates = [1, 2].map(|value| vec![Part::Int(value)]);
    toy::named("problem", toy::problem(candidates, 1))
}

fn sibling_solve() -> Declaration {
    toy::solve(
        toy::input("problem"),
        [toy::sibling(&["u"])],
        [toy::sibling(&["c"])],
    )
}

fn solve_entries() -> [Entry; 3] {
    let mut with_solve = solve_siblings(&["s"]);
    with_solve.push(("s", sibling_solve()));
    let flags = [vec![Part::Flag(true)]];
    [
        Entry {
            kind: Solve::ID,
            subject: sibling_solve(),
            siblings: solve_siblings(&["subject"]),
            inputs: vec![ints_problem()],
            same: same_as::<toy::Solution>,
        },
        Entry {
            kind: Solved::<i64>::ID,
            subject: toy::solved_int(toy::sibling(&["s"]), 0),
            siblings: with_solve.clone(),
            inputs: vec![ints_problem()],
            same: same_as::<i64>,
        },
        Entry {
            kind: Solved::<bool>::ID,
            subject: toy::solved_flag(toy::sibling(&["s"]), 0),
            siblings: vec![
                ("u", toy::cell(&["v"])),
                ("c", toy::cell(&["v"])),
                ("s", sibling_solve()),
            ],
            inputs: vec![
                toy::named("v", 3_i64),
                toy::named("problem", toy::problem(flags, 1)),
            ],
            same: same_as::<bool>,
        },
    ]
}

/// The toy's unrelated kernel work: a shape of another side, at root
/// "other".
fn unrelated() -> Unrelated {
    Unrelated {
        inputs: vec![
            toy::named("other.side", 5_i64),
            toy::root("other", toy::shape("other.side")),
        ],
        asked: vec![toy::at("other")],
    }
}

/// A core of `builder`'s kinds with a toy kernel in a world of its own.
fn ungated(builder: Builder) -> Core {
    toy::ungated(builder, &Watch::default())
}

#[test]
fn every_toy_kind_has_a_two_places_entry() {
    let entries = table();
    let registered = toy::TOY_KINDS.iter().map(|(kind, _)| *kind);
    let covered = entries.iter().map(|entry| entry.kind);
    assert_eq!(every_kind_has_one_entry(registered, covered), Ok(()));
}

#[test]
fn the_two_places_test_holds_for_every_toy_kind() {
    for entry in table() {
        assert_eq!(
            check(&entry, toy::with_every_kind, ungated, &unrelated()),
            Ok(()),
            "{:?}",
            entry.kind
        );
    }
}

/// A box that remembers the handle number the toy kernel minted for it,
/// which its equality compares: it contains where it was made.
#[derive(Debug)]
pub struct LeakyBox {
    _handle: HeldBox,
    minted: u32,
    volume: i64,
    _built_on: ThreadId,
}

impl PartialEq for LeakyBox {
    fn eq(&self, other: &Self) -> bool {
        (self.minted, self.volume) == (other.minted, other.volume)
    }
}

/// The toy shape, with the minted handle number copied into its result.
struct LeakyShape;

impl Kind for LeakyShape {
    type Out = LeakyBox;
    const ID: KindId = KindId("test.leaky_shape");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<LeakyBox> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let (handle, built_on) = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        let minted = handle.0;
        Produced::Deterministic(Outcome::of(LeakyBox {
            _handle: handle,
            minted,
            volume: side * side * side,
            _built_on: built_on,
        }))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn with_leaky_shape() -> Builder {
    toy::with_every_kind()
        .kind::<LeakyShape>()
        .expect("distinct kinds")
}

#[test]
fn two_places_check_catches_resource_minted_id_in_result() {
    let leaky = Entry {
        kind: LeakyShape::ID,
        subject: Declaration::new(LeakyShape::ID).bind("side", toy::input("side")),
        siblings: Vec::new(),
        inputs: vec![toy::named("side", 2_i64)],
        same: same_as::<LeakyBox>,
    };
    assert_eq!(
        check(&leaky, with_leaky_shape, ungated, &unrelated()),
        Err(Mismatch::Differs {
            kind: LeakyShape::ID
        })
    );
    assert_eq!(
        check(&shape_entry(), with_leaky_shape, ungated, &unrelated()),
        Ok(())
    );
}
