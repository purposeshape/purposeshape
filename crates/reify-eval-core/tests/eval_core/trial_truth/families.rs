//! The families of the check. Three rules for writing a template:
//!
//! - a cell's terms are a list, read in order, and a cell stops at its
//!   first absent or failed term: where a hole says "a and the other
//!   cell", both orders are fillings;
//! - a member of a guard, or a collection's element, that reads r's a or i
//!   reads it through a binding its declarer passes;
//! - supposed ints, the constants and the input values of a filling are
//!   distinct, so that a node computed under the trial is found in the
//!   store from the snapshot's own answers only where the family means it.

use crate::sequences::design::{Bind, Part, PartType, cell};
use crate::sequences::under_r::{at, read};

use super::template::{Family, Filling, Hole, K1Bound, Member, Slot, Template};

/// A term of a cell in the family "cells over the unknowns".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Term {
    A,
    B,
    I,
    TheOtherCell,
}

const TERMS: [Term; 4] = [Term::A, Term::B, Term::I, Term::TheOtherCell];

impl Term {
    /// The member of r the term reads, in a cell whose other cell is
    /// `other`.
    fn member(self, other: &'static str) -> &'static str {
        match self {
            Term::A => "a",
            Term::B => "b",
            Term::I => "i",
            Term::TheOtherCell => other,
        }
    }

    /// The term with the slots a and b swapped.
    fn swapped(self) -> Term {
        match self {
            Term::A => Term::B,
            Term::B => Term::A,
            other => other,
        }
    }
}

/// Every list of one or two distinct terms, order counting.
fn term_lists() -> Vec<Vec<Term>> {
    let ones = TERMS.iter().map(|term| vec![*term]);
    let twos = TERMS.iter().flat_map(|first| {
        let seconds = TERMS.iter().filter(move |second| *second != first);
        seconds.map(move |second| vec![*first, *second])
    });
    ones.chain(twos).collect()
}

/// The list the gate plays in the place of `terms`: two terms that cannot
/// ring, a, b and i, in the order of `TERMS`, since their order changes
/// nothing but which is read first; any other list itself. With the other
/// cell, the order decides whether the ring is entered before or after a
/// slot is read.
fn in_the_gate_as(terms: &[Term]) -> Vec<Term> {
    let rank = |term: &Term| TERMS.iter().position(|of| of == term);
    let mut played = terms.to_vec();
    if !terms.contains(&Term::TheOtherCell) {
        played.sort_by_key(rank);
    }
    played
}

/// The index of `terms` among `lists`.
fn index_of(lists: &[Vec<Term>], terms: &[Term]) -> usize {
    let found = lists.iter().position(|list| list == terms);
    found.expect("every list of one or two distinct terms is a choice")
}

/// `terms` in words, in a cell whose other cell is `other`.
fn in_words(terms: &[Term], other: &'static str) -> String {
    let members: Vec<_> = terms.iter().map(|term| term.member(other)).collect();
    format!("[{}]", members.join(", "))
}

/// The cell `name` over `terms`, its other cell being `other`.
fn cell_over(name: &'static str, terms: &[Term], other: &'static str) -> Member {
    let binds: Vec<Bind> = terms
        .iter()
        .map(|term| read(&[term.member(other)]))
        .collect();
    Member {
        name,
        decl: cell(binds),
        words: format!("cell{}", in_words(terms, other)),
    }
}

/// x = cell[Tx] and y = cell[Ty], each hole a list of one or two of a, b,
/// i and the other cell, order counting; the slots a and b, each supposed
/// its own int, another int, a negative int or a flag. It is for
/// dependence through values at one and two removes; a read that never
/// depended; two nodes declared alike, the second found in the store
/// within one trial; a ring between x and y under the view; a supposed
/// value of another type; a read that depended and gives the surrounding
/// state's answer; three trials or more in one run.
///
/// The gate plays a pair of a, b and i in one order only, and of two
/// fillings the same up to the swap, one: a filling is the same as
/// another up to the swap where it is that filling with a and b exchanged
/// in the terms of x and of y, a pair of a, b and i taken in either order.
/// Its smallest fillings, which the routes and views held together play,
/// are those whose two cells have one term each.
pub fn cells_over_the_unknowns() -> Family {
    let lists = term_lists();
    let gate: Vec<usize> = lists
        .iter()
        .map(|terms| index_of(&lists, &in_the_gate_as(terms)))
        .collect();
    let hole = |name, other| Hole {
        name,
        choices: lists.iter().map(|terms| in_words(terms, other)).collect(),
        in_the_gate_as: gate.clone(),
    };
    let holes = vec![hole("Tx", "y"), hole("Ty", "x")];
    let one_term_each = {
        let lists = lists.clone();
        move |filling: &Filling| filling.0.iter().all(|choice| lists[*choice].len() == 1)
    };
    let swapping = lists.clone();
    let swapped = move |filling: &Filling| {
        let swap = |choice: usize| {
            let terms: Vec<Term> = swapping[choice].iter().map(|term| term.swapped()).collect();
            index_of(&swapping, &terms)
        };
        Filling(filling.0.iter().map(|choice| swap(*choice)).collect())
    };
    let members = move |filling: &Filling| {
        vec![
            cell_over("x", &lists[filling.choice(0)], "y"),
            cell_over("y", &lists[filling.choice(1)], "x"),
        ]
    };
    Family {
        name: "cells over the unknowns",
        template: Template {
            holes,
            members: Box::new(members),
        },
        slots: vec![
            Slot {
                name: "a",
                of_type: PartType::Int,
                held: 2,
                outcomes: vec![Part::Int(2), Part::Int(7), Part::Int(-40), Part::Flag(true)],
            },
            Slot {
                name: "b",
                of_type: PartType::Int,
                held: 3,
                outcomes: vec![
                    Part::Int(3),
                    Part::Int(11),
                    Part::Int(-500),
                    Part::Flag(false),
                ],
            },
        ],
        i_holds: 1000,
        reads: ["a", "b", "i", "x", "y", "none"]
            .map(|name| at(&[name]))
            .to_vec(),
        deciding: vec![vec![at(&["x"]), at(&["y"])], vec![at(&["x"]), at(&["b"])]],
        k1_bound: Box::new(|_, _| K1Bound {
            edit_built: true,
            left_out: 0,
        }),
        swapped: Box::new(swapped),
        smallest: Box::new(one_term_each),
    }
}

mod tests {
    use super::{TERMS, cells_over_the_unknowns, term_lists};
    use crate::trial_truth::template::Fillings;

    #[test]
    fn the_term_lists_are_each_term_alone_and_each_ordered_pair_of_two() {
        let lists = term_lists();
        assert_eq!(lists.len(), TERMS.len() + TERMS.len() * (TERMS.len() - 1));
        let distinct = (0..lists.len()).all(|a| (0..a).all(|b| lists[a] != lists[b]));
        assert!(distinct, "{lists:?}");
    }

    #[test]
    fn each_deciding_list_of_the_cells_family_names_reads_of_the_family() {
        let family = cells_over_the_unknowns();
        let deciding = family.deciding.iter().flatten();
        let unread: Vec<_> = deciding
            .filter(|read| !family.reads.contains(read))
            .collect();
        assert!(unread.is_empty(), "{unread:?}");
    }

    /// Of 13 lists per hole, 5 are their own swap ([i], [x or y], [a, b],
    /// and i with the other cell either way) and 8 are 4 pairs: so 25
    /// fillings are their own swap and the other 144 are 72 pairs. Tx
    /// orders a pair first, so of the 4 pairs of lists only the first of
    /// each is played at Tx.
    #[test]
    fn the_gate_plays_thirteen_lists_per_hole_and_one_filling_of_each_swapped_pair() {
        let family = cells_over_the_unknowns();
        let gates = family.fillings(Fillings::TheGates);
        assert_eq!(gates.len(), 25 + 72);
        let lists = |hole: usize| {
            let mut chosen: Vec<_> = gates.iter().map(|filling| filling.choice(hole)).collect();
            chosen.sort();
            chosen.dedup();
            chosen.len()
        };
        assert_eq!((lists(0), lists(1)), (13 - 4, 13));
        let described: Vec<_> = gates
            .iter()
            .map(|filling| family.template.described(filling))
            .collect();
        assert!(described.contains(&"Tx = [a, i], Ty = [x]".to_owned()));
        assert!(!described.contains(&"Tx = [b, i], Ty = [x]".to_owned()));
        assert!(!described.contains(&"Tx = [i, a], Ty = [x]".to_owned()));
        assert!(described.contains(&"Tx = [y, a], Ty = [b, x]".to_owned()));
        assert_eq!(family.fillings(Fillings::Every).len(), 16 * 16);
    }

    /// Of 16 fillings whose cells have one term each, 4 are their own
    /// swap (x and y each over i or the other cell) and 12 are 6 pairs.
    #[test]
    fn the_smallest_fillings_in_the_gate_are_ten_of_sixteen_whose_cells_have_one_term_each() {
        let family = cells_over_the_unknowns();
        let smallest = |fillings: Vec<_>| {
            let smallest = fillings.iter().filter(|filling| (family.smallest)(filling));
            smallest.count()
        };
        assert_eq!(smallest(family.fillings(Fillings::Every)), 16);
        assert_eq!(smallest(family.fillings(Fillings::TheGates)), 10);
    }
}
