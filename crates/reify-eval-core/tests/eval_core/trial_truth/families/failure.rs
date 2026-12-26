//! The family "a failure by value": i divided by a divisor a slot may
//! make zero, and a cell over the quotient.

use crate::sequences::design::{Part, PartType, cell, divided};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{Family, Filling, K1Bound, Member, Scope, Seat, Slot, Template};

use super::shared::{Over, every_filling, hole_over, reads};

/// What d divides by.
const DIVISORS: [Over; 3] = [Over::Member("a"), Over::Member("b"), Over::Member("i")];

/// The divisor with the slots a and b swapped.
fn swapped(divisor: usize) -> usize {
    let swapped = match DIVISORS[divisor] {
        Over::Member("a") => Over::Member("b"),
        Over::Member("b") => Over::Member("a"),
        other => other,
    };
    let found = DIVISORS.iter().position(|over| *over == swapped);
    found.expect("the swap of a divisor is a divisor")
}

/// d = divided(cell[i], D) and e = cell[d]: D is a, b or i. The slots: a
/// and b, each supposed 0, a positive int and a negative int. It is for an
/// operation that has no value because of the trial; what is blocked
/// behind it; a zero divisor, so that both verdicts occur. Of the
/// fillings D = a and D = b, the same up to the swap, the gate plays one.
pub fn a_failure_by_value() -> Family {
    let members = |filling: &Filling| {
        let divisor = DIVISORS[filling.choice(0)];
        let d = divided(cell([read(&["i"])]), divisor.bind());
        let words = format!("cell[i], divided by {}", divisor.in_words());
        vec![
            Member::of("d", d, words),
            Member::of("e", cell([read(&["d"])]), "cell[d]".to_owned()),
        ]
    };
    let int_slot = |name, held, outcomes: [i64; 3]| Slot {
        name,
        of_type: PartType::Int,
        seat: Seat::Member { of: Scope::R, held },
        outcomes: outcomes.map(Part::Int).to_vec(),
        gate_leaves_out: Vec::new(),
    };
    Family {
        name: "a failure by value",
        template: Template {
            holes: vec![hole_over("D", &DIVISORS)],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![int_slot("a", 4, [0, 6, -7]), int_slot("b", 3, [0, 9, -11])],
        i_holds: 84,
        reads: reads(&[&["a"], &["b"], &["i"], &["d"], &["e"], &["none"]]),
        deciding: vec![vec![at(&["e"])], vec![at(&["d"])]],
        k1_bound: Box::new(|_, _, _| K1Bound::every_read()),
        swapped: Box::new(|filling| Filling(vec![swapped(filling.choice(0))])),
        smallest: every_filling(),
    }
}
