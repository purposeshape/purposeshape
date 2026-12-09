//! The families of the check (design 5.1). Three rules for writing a
//! template:
//!
//! - a cell's terms are a list, read in order, and a cell stops at its
//!   first absent or failed term: where a hole says "a and the other
//!   cell", both orders are fillings;
//! - a member of a guard, or a collection's element, that reads r's a or i
//!   reads it through a binding its declarer passes;
//! - supposed ints, the constants and the input values of a filling are
//!   distinct, so that a node computed under the trial is found in the
//!   store from the snapshot's own answers only where the family means it.

use crate::sequences::design::{Bind, Part, cell};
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
pub fn cells_over_the_unknowns() -> Family {
    let lists = term_lists();
    let hole = |name, other| Hole {
        name,
        choices: lists.iter().map(|terms| in_words(terms, other)).collect(),
    };
    let holes = vec![hole("Tx", "y"), hole("Ty", "x")];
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
                held: 2,
                outcomes: vec![Part::Int(2), Part::Int(7), Part::Int(-40), Part::Flag(true)],
            },
            Slot {
                name: "b",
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
    }
}

mod tests {
    use super::{TERMS, cells_over_the_unknowns, term_lists};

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
}
