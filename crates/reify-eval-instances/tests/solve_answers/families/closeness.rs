//! The first comparison of 2.2: among fitting candidates, one that brings
//! the two sides of an `==` closer together is better, before any
//! objective (specification 2.2, "First, an `==` is met as closely as
//! possible", ruled 2026-12-12, "As close as possible"). The visible
//! unknown is an integer, so that several of its values meet a length `==`
//! within its micrometre and only the miss tells them apart, where two real
//! values within the tolerance would be one value. The family varies how
//! many `==` constraints the part has, whether an objective prefers a less
//! close value, how the `==` is written, and whether its sides are
//! integers.
//!
//! - "several values within the tolerance, one exact": 2.2, "First": "one
//!   that brings the two sides of an `==` that counts closer together is
//!   better": `20mm + (n - 1) * 0.0004mm == 20mm` holds at every listed
//!   `n` but 3, exactly only at 1.
//! - "the closest before an objective that prefers another": 2.2, "First
//!   ... before any objective": the same, with `maximize n`.
//! - "two `==`: the largest miss first, not the sum": 2.2, PROPOSED: "the
//!   misses are compared largest first, then the next, each as a fraction
//!   of its own tolerance": misses (0.6, 0) at `n` = 0 against (0.5, 0.5)
//!   at `n` = 1 choose 1, where a sum of misses would choose 0.
//! - "an `==` seen through a `let`": 2.2, "First": "The `==` is seen
//!   through any `let`".
//! - "an integer `==` is exact": 2.2, "First": an integer's sides are
//!   exact, so `n * n == 4` meets its two roots alike and neither is
//!   closer: not unique (2.3, "Not unique").

use crate::case::Case;
use crate::definition::Sense::Maximize;
use crate::design::Literal::{self, Int};

const ZERO_TO_THREE: [Literal; 4] = [Int(0), Int(1), Int(2), Int(3)];

/// The sides of the `==` apart by 0.4 of its tolerance per step of `n`
/// from 1.
const EXACT_AT_ONE: &str = "constraint 20mm + (n - 1) * 0.0004mm == 20mm";

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "several values within the tolerance, one exact",
            "Asm",
            format!("structure def Asm {{ let n : Int = {{n}}   {EXACT_AT_ONE} }}"),
        )
        .unknown("Asm", "n", "Asm.n", &ZERO_TO_THREE)
        .equality("Asm/constraint[0]")
        .every_order(),
        Case::new(
            "the closest before an objective that prefers another",
            "Asm",
            format!("structure def Asm {{ let n : Int = {{n}}   {EXACT_AT_ONE}   {{goal}} }}"),
        )
        .unknown("Asm", "n", "Asm.n", &ZERO_TO_THREE)
        .equality("Asm/constraint[0]")
        .goal("maximize n", &["n"], Maximize),
        Case::new(
            "two `==`: the largest miss first, not the sum",
            "Asm",
            "structure def Asm { let n : Int = {n}   \
             constraint 20mm + (6 - n) * 0.0001mm == 20mm   \
             constraint 20mm + n * n * 0.0005mm == 20mm }",
        )
        .unknown("Asm", "n", "Asm.n", &ZERO_TO_THREE)
        .equality("Asm/constraint[0]")
        .equality("Asm/constraint[1]"),
        Case::new(
            "an `==` seen through a `let`",
            "Asm",
            "structure def Asm { let n : Int = {n}   let off = (n - 1) * 0.0004mm   \
             let total = 20mm + off   constraint total == 20mm }",
        )
        .unknown("Asm", "n", "Asm.n", &ZERO_TO_THREE)
        .equality("Asm/constraint[0]"),
        Case::new(
            "an integer `==` is exact",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n * n == 4 }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(-2), Int(0), Int(2), Int(3)])
        .equality("Asm/constraint[0]"),
    ]
}
