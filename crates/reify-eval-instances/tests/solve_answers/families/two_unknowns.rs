//! Two unknowns of one owner: whether a link makes them one part, and,
//! where it does, how the best candidates are judged unknown by unknown
//! (specification 1, "Part: ... Two unknowns are in the same part if a link
//! can be affected by both"; 1, "Link: ... A link that is absent is no
//! link"; 2.3, "Not unique. ... the judgement is made unknown by
//! unknown"). The family varies which pairs fit and what ties the two.
//!
//! - "fitting only as (0, 1) and (1, 0)": 2.3, "Not unique. An unknown
//!   whose value differs among the best candidates"; neither is decided,
//!   and no answer is put together from two trials (Part 3, C1). Every
//!   order (C5).
//! - "exactly one pair fits": 2.3, "Decided. ... With one best candidate,
//!   that is every unknown of the part."
//! - "no pair fits": 2.3, "No value fits. ... Each unknown of the part is
//!   undefined".
//! - "one the same in every best candidate, the other not": 2.3, "Not
//!   unique." (ruled 2026-12-13, "Yes: wall is 2 mm").
//! - "no link, one part with no value that fits": 1, "Part: ... a solve
//!   answers each part of its group separately" (ruled 2026-12-10, "one
//!   failed part does not take the others with it").
//! - "tied only under a guard that is false": 1, "Link: ... A link that is
//!   absent is no link", the guard a root parameter that reads no unknown,
//!   so fixed before the first trial, as the case states (entry
//!   `absent-link-splits-unknowns-into-parts`, in integers).
//! - "a boolean and an integer in one part": 2.3, "Decided." over a part
//!   whose unknowns are of two types.

use crate::case::Case;
use crate::design::Literal::{Bool, Int};

const ZERO_TO_TWO: [crate::design::Literal; 3] = [Int(0), Int(1), Int(2)];

fn pair(name: &'static str, constraints: &'static str) -> Case {
    Case::new(
        name,
        "Asm",
        format!(
            "structure def Asm {{ let a : Int = {{a}}   let b : Int = {{b}}   {constraints} }}"
        ),
    )
    .unknown("Asm", "a", "Asm.a", &ZERO_TO_TWO)
    .unknown("Asm", "b", "Asm.b", &ZERO_TO_TWO)
}

pub fn cases() -> Vec<Case> {
    vec![
        pair(
            "fitting only as (0, 1) and (1, 0)",
            "constraint a + b == 1",
        )
        .equality("Asm/constraint[0]")
        .every_order(),
        pair(
            "exactly one pair fits",
            "constraint a + b == 3   constraint a > b",
        )
        .equality("Asm/constraint[0]"),
        pair("no pair fits", "constraint a + b == 5").equality("Asm/constraint[0]"),
        pair(
            "one the same in every best candidate, the other not",
            "constraint a == 2   constraint a + b >= 2",
        )
        .equality("Asm/constraint[0]"),
        pair(
            "no link, one part with no value that fits",
            "constraint a > 5   constraint b == 1",
        )
        .equality("Asm/constraint[1]"),
        Case::new(
            "tied only under a guard that is false",
            "Asm",
            "structure def Asm { param link : Bool = false   let a : Int = {a}   let b : Int = {b}   \
             constraint a >= 5   constraint a <= 3   constraint b == 1   \
             constraint a + b <= 100 where link }",
        )
        .unknown("Asm", "a", "Asm.a", &ZERO_TO_TWO)
        .unknown("Asm", "b", "Asm.b", &ZERO_TO_TWO)
        .equality("Asm/constraint[2]")
        .guard_fixed("Asm/constraint[3]"),
        Case::new(
            "a boolean and an integer in one part",
            "Asm",
            "structure def Asm { let on : Bool = {on}   let n : Int = {n}   \
             constraint n + (if on then 1 else 0) == 3   constraint n > 2 }",
        )
        .unknown("Asm", "on", "Asm.on", &[Bool(false), Bool(true)])
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3)])
        .equality("Asm/constraint[0]"),
    ]
}
