//! Cases on which the reference and the judge disagree, each kept whole
//! and judged by its own ignored test until the task that owns it settles
//! it. One line per case says what disagrees.
//!
//! - "two different nothings" (Part 3, C4 with C5, "The answer depends on
//!   the problem and the solver's settings alone"): an inner "none found"
//!   under `u = 1` and an inner "not built yet" under `u = 2`. The reference
//!   answers what the first trial that showed nothing showed, so `u` is
//!   "none found" where 1 is tried before 2 and the failure "not built yet"
//!   where 2 is; the definition answers the failure under every order
//!   (reading 2 of the definition's readings).
//! - "an inner none found the outer unknown cannot affect" (2.1, PROPOSED,
//!   "where a solve inside answers 'none found' ... that trial shows
//!   nothing"): `u` cannot affect the inner `k`, whose solve finds none
//!   under every outer candidate, and `self.a.k <= u * 1mm` reads it. The
//!   reference leaves the constraint out and answers `u` not unique; the
//!   definition takes the trial to show nothing and answers "none found"
//!   (reading 3).
//! - "a link whose guard an unknown controls still ties" (1, "Link",
//!   PROPOSED: "a link whose presence an unknown can affect ties every
//!   unknown that can affect it or its guard"; Part 5, point 2, second
//!   half): `a + b <= 100 where b > 10` is absent at every listed `b`. The
//!   reference ties `a` and `b` and answers both "no value fits", as the
//!   text does; the judge's evidence takes a link absent at every
//!   combination to be no link (`evidence/mod.rs`, its simplification of
//!   "Link") and expects two parts, `b` decided 7.

use crate::case::Case;
use crate::design::Literal::Int;
use crate::families::shows_nothing::{NONE_FOUND_AT_ONE, ONE_TO_THREE_MM, ZERO_TO_TWO};

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "two different nothings",
            "Asm",
            format!(
                "{NONE_FOUND_AT_ONE}structure def Failing {{ param p : Int   \
                 where p == 2 {{ pub let j : Int = auto   constraint j >= 0 }} }}\n\
                 structure def Asm {{ let u : Int = {{u}}   sub a : Inner {{ p = u }}   \
                 sub b : Failing {{ p = u }}   constraint self.a.k <= 5mm }}"
            ),
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM)
        .equality("Asm.a/constraint[0]")
        .every_order(),
        Case::new(
            "an inner none found the outer unknown cannot affect",
            "Asm",
            "structure def Inner { pub let k : Length = {k}   constraint k >= 2mm }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner   \
             constraint self.a.k <= u * 1mm   constraint u >= 1 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM),
        Case::new(
            "a link whose guard an unknown controls still ties",
            "Tie",
            "structure def Tie { let a : Int = {a}   let b : Int = {b}   \
             constraint a >= 5   constraint a <= 3   constraint b == 7   \
             constraint a + b <= 100 where b > 10 }",
        )
        .unknown("Tie", "a", "Tie.a", &[Int(2), Int(4), Int(6)])
        .unknown("Tie", "b", "Tie.b", &[Int(6), Int(7)])
        .equality("Tie/constraint[2]"),
    ]
}
