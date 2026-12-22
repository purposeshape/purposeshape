//! The family "a shape under the trial": a box on the toy kernel, built in
//! a section, whose side may be a slot, and its measure.

use crate::sequences::design::{Part, PartType, measure, shape};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{Family, Filling, K1Bound, Member, Scope, Seat, Slot, Template};

use super::shared::{Over, every_filling, hole_over, no_swap, reads};

/// What the box's side is.
const SIDES: [Over; 2] = [Over::Member("a"), Over::Member("i")];

/// sh = shape(Ts) and ms = measure(sh): Ts is a or i. The slot a,
/// supposed two positive ints and a negative one, whose box measures
/// negative, so that a candidate is rejected. It is for a read through a
/// view that waits on a section.
pub fn a_shape_under_the_trial() -> Family {
    let members = |filling: &Filling| {
        let side = SIDES[filling.choice(0)];
        let words = format!("a box on the toy kernel of side {}", side.in_words());
        vec![
            Member::of("sh", shape(side.bind()), words),
            Member::of("ms", measure(read(&["sh"])), "the measure of sh".to_owned()),
        ]
    };
    Family {
        name: "a shape under the trial",
        template: Template {
            holes: vec![hole_over("Ts", &SIDES)],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![Slot {
            name: "a",
            of_type: PartType::Int,
            seat: Seat::Member {
                of: Scope::R,
                held: 2,
            },
            outcomes: vec![Part::Int(3), Part::Int(4), Part::Int(-6)],
            gate_leaves_out: Vec::new(),
        }],
        i_holds: 5,
        reads: reads(&[&["a"], &["i"], &["sh"], &["ms"], &["none"]]),
        deciding: vec![vec![at(&["ms"])]],
        k1_bound: Box::new(|_, _, _| K1Bound::every_read()),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
