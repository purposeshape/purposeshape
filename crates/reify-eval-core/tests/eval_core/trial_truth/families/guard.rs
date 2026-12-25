//! The family "a guard on trial": a guard g over a members input of its
//! own, on the flag slot f or a constant, and a cell y over its member x.

use std::collections::BTreeSet;

use crate::sequences::design::{Bind, Decl, Part, PartType, cell, constant, flag, int, passed};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{
    Family, Filling, K1Bound, Member, OnTrial, Scope, Seat, Slot, Template,
};

use super::shared::{every_filling, guard_over, hole, no_swap, reads, supposed};

/// What the guard's condition is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Condition {
    F,
    True,
    False,
}

const CONDITIONS: [Condition; 3] = [Condition::F, Condition::True, Condition::False];

/// What the guard's members are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// x = cell[30].
    XOverAConstant,
    /// x = cell[a], a passed down by the guard.
    XOverA,
    /// x = cell[i], i passed down by the guard.
    XOverI,
    /// x = cell[w] and w = cell[x]: a ring.
    XAndWReadingEachOther,
}

const HELD: [Held; 4] = [
    Held::XOverAConstant,
    Held::XOverA,
    Held::XOverI,
    Held::XAndWReadingEachOther,
];

/// The constant x adds where it is over a constant.
const X_CONSTANT: i64 = 30;

/// The index of the slot f, and of the slot g/x, among the family's slots.
const F: usize = 0;
const G_X: usize = 2;

impl Condition {
    fn bind(self) -> Bind {
        match self {
            Condition::F => read(&["f"]),
            Condition::True => constant(flag(true)),
            Condition::False => constant(flag(false)),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Condition::F => "f",
            Condition::True => "true",
            Condition::False => "false",
        }
    }

    /// Whether the guard is open in a trial of `candidate` over the slots
    /// `on_trial`: on f, where the trial supposes f true.
    fn open(self, on_trial: &OnTrial, candidate: &[Part]) -> bool {
        match self {
            Condition::F => supposed(on_trial, candidate, F) == Some(Part::Flag(true)),
            Condition::True => true,
            Condition::False => false,
        }
    }
}

impl Held {
    /// The guard's members, and the members of r it passes down.
    fn members(self) -> (Vec<(&'static str, Decl)>, &'static [&'static str]) {
        match self {
            Held::XOverAConstant => (vec![("x", cell([constant(int(X_CONSTANT))]))], &[]),
            Held::XOverA => (vec![("x", cell([passed("a", [])]))], &["a"]),
            Held::XOverI => (vec![("x", cell([passed("i", [])]))], &["i"]),
            Held::XAndWReadingEachOther => (
                vec![("x", cell([read(&["w"])])), ("w", cell([read(&["x"])]))],
                &[],
            ),
        }
    }

    fn in_words(self) -> String {
        match self {
            Held::XOverAConstant => format!("x = cell[{X_CONSTANT}]"),
            Held::XOverA => "x = cell[a, passed down by g]".to_owned(),
            Held::XOverI => "x = cell[i, passed down by g]".to_owned(),
            Held::XAndWReadingEachOther => "x = cell[w], w = cell[x]".to_owned(),
        }
    }
}

/// The guard g of `filling`.
fn the_guard(condition: Condition, held: Held) -> Member {
    let (members, passing) = held.members();
    let words = format!(
        "a guard on {} over the members input \"g.m\": {}",
        condition.in_words(),
        held.in_words()
    );
    guard_over("g", condition.bind(), members, passing, words)
}

/// y = cell[g/x] or cell[g/x, a].
fn the_cell_y(with_a: bool) -> Member {
    let over_x = read(&["g", "x"]);
    match with_a {
        true => Member::of("y", cell([over_x, read(&["a"])]), "cell[g/x, a]".to_owned()),
        false => Member::of("y", cell([over_x]), "cell[g/x]".to_owned()),
    }
}

/// g = guard(C, members) and y = cell[g/x, Ty]: C is f, a constant true
/// or a constant false; the members x = cell[Tx] with Tx a constant, a or
/// i, or x and w reading each other; Ty nothing or a. The slots: f,
/// supposed true or false, and as a probe family an int; a, supposed two
/// ints; and as a probe family g/x, an int. f and a are also left absent
/// or unassigned, as a solver leaves an unknown it did not assign
/// (contract 8). It is for a guard the trial opens and closes; a node
/// that exists only under the trial and reads nothing supposed; a ring
/// that exists only under the trial; a supposed place below a parent the
/// trial makes absent, and below one absent in every trial; a guard on an
/// absent condition, which is absent, and on a failed one, which it
/// passes on as its answer; a cell over an absent or failed a.
///
/// The gate leaves out f's absent, which closes the guard as false does,
/// and a's unassigned, which f's stands for (`Outcomes::TheGates`); a
/// wider walk plays every outcome.
///
/// Where g/x is on trial and the guard is open in the trial, g has read
/// the members input the edit replaced x in, so its read is left out.
pub fn a_guard_on_trial() -> Family {
    let members = |filling: &Filling| {
        let condition = CONDITIONS[filling.choice(0)];
        let held = HELD[filling.choice(1)];
        vec![
            the_guard(condition, held),
            the_cell_y(filling.choice(2) == 1),
        ]
    };
    let k1_bound = |filling: &Filling, on_trial: &OnTrial, candidate: &[Part]| {
        let open = CONDITIONS[filling.choice(0)].open(on_trial, candidate);
        match on_trial.contains(&G_X) && open {
            true => K1Bound::Edit {
                left_out: BTreeSet::from([at(&["g"])]),
            },
            false => K1Bound::every_read(),
        }
    };
    let conditions = CONDITIONS.map(Condition::in_words);
    let held: Vec<String> = HELD.iter().map(|held| held.in_words()).collect();
    let held: Vec<&str> = held.iter().map(String::as_str).collect();
    Family {
        name: "a guard on trial",
        template: Template {
            holes: vec![
                hole("C", &conditions),
                hole("members", &held),
                hole("Ty", &["nothing", "a"]),
            ],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![
            Slot {
                name: "f",
                of_type: PartType::Flag,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 5,
                },
                outcomes: vec![
                    Part::Flag(true),
                    Part::Flag(false),
                    Part::Int(13),
                    Part::Absent,
                    Part::Unassigned,
                ],
                gate_leaves_out: vec![Part::Absent],
            },
            Slot {
                name: "a",
                of_type: PartType::Int,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 2,
                },
                outcomes: vec![Part::Int(7), Part::Int(-40), Part::Absent, Part::Unassigned],
                gate_leaves_out: vec![Part::Unassigned],
            },
            Slot {
                name: "g/x",
                of_type: PartType::Int,
                seat: Seat::Below {
                    at: at(&["g", "x"]),
                },
                outcomes: vec![Part::Int(50)],
                gate_leaves_out: Vec::new(),
            },
        ],
        i_holds: 1000,
        reads: reads(&[
            &["f"],
            &["a"],
            &["i"],
            &["g"],
            &["y"],
            &["g", "x"],
            &["g", "w"],
            &["none"],
        ]),
        deciding: vec![vec![at(&["y"])], vec![at(&["a"])]],
        k1_bound: Box::new(k1_bound),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
