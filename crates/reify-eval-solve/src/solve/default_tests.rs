//! The default's values judged beside the candidates the first two
//! comparisons left (specification 2.2: the default chooses only among the
//! values the comparisons before it leave equally good), end to end
//! through a real host: a value the stretch finder would give is checked,
//! judged whole, and given only where, put beside the candidates left, the
//! `==` comparison and the ranks keep it (#13047).

use reify_eval_instances::ReasonAnswer;
use reify_ir::Value;

use super::test_answers::{assert_default, decision_at, mms, not_decided};
use crate::test_host::{answers, mm};

/// Not unique, showing `first` and `second`.
fn not_unique(first: Value, second: Value) -> reify_eval_instances::HostAnswer {
    not_decided(ReasonAnswer::NotUnique {
        shown: Box::new([first, second]),
    })
}

// Reproduces #13047 (specification 2.2, "First"; fix point 1).
/// The task's counterexample: 0 and 2 mm fit and meet the `==` exactly,
/// and the midpoint of the stretch they bracket, 1 mm, fits but misses it
/// by half its tolerance. Put beside 0 and 2 mm the `==` comparison drops
/// the midpoint, so they stand: not unique, 0 and 2 mm (before the fix the
/// default decided about 1 mm, tried for fit alone).
#[test]
fn a_midpoint_the_equality_puts_below_the_values_left_leaves_them_not_unique() {
    let answered = answers(
        "structure def Asm { let x : Length = auto   constraint x >= 0mm   \
         constraint x <= 2mm   constraint x * (2mm - x) * 0.0005 / 1mm == 0mm }",
        "Asm",
        &[("Asm.x", mms(&[-1.0, 0.0, 2.0, 3.0]))],
        &["Asm/solves.x"],
    );
    assert_eq!(answered, vec![not_unique(mm(0.0), mm(2.0))]);
}

// Reproduces #13047 (specification 2.2, "Second"; fix point 1).
/// The objective form: `Inner`'s `minimize k` is used for `a.x` only
/// through the answer of `k`'s own solve (2.2, "Used"), so `a.x` is the
/// default's. 0 and 2 mm give `k` 0 mm, the midpoint 1 mm gives `k` 1 mm:
/// put beside them the rank of `minimize k` drops the midpoint, so 0 and
/// 2 mm stand, not unique.
#[test]
fn a_midpoint_a_term_below_puts_below_the_values_left_leaves_them_not_unique() {
    let unknown = "Asm/auto[a.x]";
    let answered = answers(
        "structure def Inner { param x : Length   param k : Length = auto   \
         constraint k >= x * (2mm - x) / 1mm   minimize k }\n\
         structure def Asm { sub a : Inner { x = auto }   constraint self.a.x >= 0mm   \
         constraint self.a.x <= 2mm }\n",
        "Asm",
        &[
            (unknown, mms(&[-1.0, 0.0, 2.0, 3.0])),
            ("Asm.a.k", mms(&[-1.0, 0.0, 1.0, 2.0])),
        ],
        &[&decision_at(unknown)],
    );
    assert_eq!(answered, vec![not_unique(mm(0.0), mm(2.0))]);
}

/// An `==` every value meets exactly does not stop the default: the
/// midpoint meets it as closely as the values left, so it is given
/// (`default-is-the-middle-of-the-widest-stretch-that-fits`'s `Plain`,
/// with `t - t == 0mm`).
#[test]
fn a_midpoint_that_meets_the_equality_as_closely_is_still_the_default() {
    let answered = answers(
        "structure def Plain { param t : Length = auto   constraint t >= 3mm   \
         constraint t <= 12mm   constraint t - t == 0mm }",
        "Plain",
        &[("Plain.t", mms(&[2.0, 3.0, 7.5, 12.0, 13.0]))],
        &["Plain/solves.t"],
    );
    assert_default(&answered[0], mm(7.5), (mm(3.0), mm(12.0)));
}
