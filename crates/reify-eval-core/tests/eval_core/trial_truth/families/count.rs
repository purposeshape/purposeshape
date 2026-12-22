//! The family "a count on trial": a collection whose count may be a slot,
//! and a picker of one of its elements.

use crate::sequences::design::{
    self, Decl, ModelPath, Part, PartType, cell, collection, constant, declaration, input, int,
    named, passed, picker,
};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{
    Family, Filling, K1Bound, Member, OnTrial, Scope, Seat, Slot, Template,
};

use super::shared::{Over, every_filling, hole, hole_over, no_swap, passing_down, reads};

/// What the collection's count is.
const COUNTS: [Over; 3] = [Over::Member("n"), Over::Constant(2), Over::Member("i")];

/// What the picker picks.
const PICKS: [Over; 2] = [Over::Member("a"), Over::Constant(1)];

/// What each element of the collection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element {
    /// cell[-6].
    OverAConstant,
    /// cell[a], a passed down by the collection.
    OverA,
}

const ELEMENTS: [Element; 2] = [Element::OverAConstant, Element::OverA];

/// The constant an element over a constant adds.
const ELEMENT_CONSTANT: i64 = -6;

/// The index of the slot list/[0] among the family's slots.
const ELEMENT_ZERO: usize = 2;

impl Element {
    fn decl(self) -> Decl {
        match self {
            Element::OverAConstant => cell([constant(int(ELEMENT_CONSTANT))]),
            Element::OverA => cell([passed("a", [])]),
        }
    }

    /// The members of r the collection passes down to its elements.
    fn passing(self) -> &'static [&'static str] {
        match self {
            Element::OverAConstant => &[],
            Element::OverA => &["a"],
        }
    }

    fn in_words(self) -> String {
        match self {
            Element::OverAConstant => format!("cell[{ELEMENT_CONSTANT}]"),
            Element::OverA => "cell[a, passed down by list]".to_owned(),
        }
    }
}

/// The element of list at `index`.
fn element(index: u64) -> ModelPath {
    at(&["list"]).child(design::index(index))
}

/// list = collection(N, elem), its element the declaration at the input
/// "elem".
fn the_list(count: Over, element: Element) -> Member {
    let decl = passing_down(collection(count.bind(), input("elem")), element.passing());
    let words = format!(
        "a collection of {} elements, each {} (the input \"elem\")",
        count.in_words(),
        element.in_words()
    );
    Member {
        name: "list",
        decl,
        words,
        inputs: vec![(named("elem"), declaration(element.decl()))],
    }
}

/// z = picker(K, list): the element of list at K.
fn the_picker(pick: Over) -> Member {
    let decl = picker(pick.bind(), read(&["list"]));
    Member::of(
        "z",
        decl,
        format!("the element of list at {}", pick.in_words()),
    )
}

/// list = collection(N, elem) and z = picker(K, list): N is n, a constant
/// 2 or i; K is a or a constant 1; elem a cell over a constant or over a,
/// passed down by list. The slots: n, supposed 0, 1, 2 and 3, or left
/// absent or unassigned as a solver leaves an unknown it did not assign
/// (contract 8), the plain n holding 1; a, supposed two ints; and as a
/// probe family list/[0], supposed two ints. It is for a count larger and
/// smaller than the surrounding one; an element that exists only under the
/// trial; a read whose way to a supposed place a value decides; a count
/// that is absent or failed, so the collection is too.
///
/// An element of a collection cannot be held in an edited snapshot, so a
/// trial supposing list/[0] has none, and K2 to K4 alone judge its reads.
pub fn a_count_on_trial() -> Family {
    let members = |filling: &Filling| {
        let list = the_list(COUNTS[filling.choice(0)], ELEMENTS[filling.choice(2)]);
        vec![list, the_picker(PICKS[filling.choice(1)])]
    };
    let elements: Vec<String> = ELEMENTS.iter().map(|element| element.in_words()).collect();
    let elements: Vec<&str> = elements.iter().map(String::as_str).collect();
    Family {
        name: "a count on trial",
        template: Template {
            holes: vec![
                hole_over("N", &COUNTS),
                hole_over("K", &PICKS),
                hole("elem", &elements),
            ],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![
            Slot {
                name: "n",
                of_type: PartType::Int,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 1,
                },
                outcomes: vec![
                    Part::Int(0),
                    Part::Int(1),
                    Part::Int(2),
                    Part::Int(3),
                    Part::Absent,
                    Part::Unassigned,
                ],
                gate_leaves_out: Vec::new(),
            },
            Slot {
                name: "a",
                of_type: PartType::Int,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 0,
                },
                outcomes: vec![Part::Int(2), Part::Int(-1)],
                gate_leaves_out: Vec::new(),
            },
            Slot {
                name: "list/[0]",
                of_type: PartType::Int,
                seat: Seat::Below { at: element(0) },
                outcomes: vec![Part::Int(40), Part::Int(-50)],
                gate_leaves_out: Vec::new(),
            },
        ],
        i_holds: 4,
        reads: [
            reads(&[&["n"], &["a"], &["i"], &["list"], &["z"]]),
            (0..3).map(element).collect(),
            reads(&[&["none"]]),
        ]
        .concat(),
        deciding: vec![vec![at(&["z"])], vec![at(&["n"])]],
        k1_bound: Box::new(
            |_, on_trial: &OnTrial, _| match on_trial.contains(&ELEMENT_ZERO) {
                true => K1Bound::NoEdit,
                false => K1Bound::every_read(),
            },
        ),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
