//! One unknown, alone in its part: what 2.3 answers for it when one, none
//! or several of its listed values fit (specification 2.1, "A candidate
//! fits if"; 2.3, "No value fits.", "Decided." and "Not unique."). The
//! family varies the unknown's type (an integer, a boolean, a length an
//! `==` pins) and how many listed values fit.
//!
//! - "an integer, one value of four fits": 2.3, "Decided. Where the part
//!   has at least one best candidate", under every order (Part 3, C5).
//! - "an integer, no value fits": 2.3, "No value fits. No candidate fits".
//! - "an integer from 1 to 4, nothing chooses": 2.3, "Not unique. An
//!   unknown whose value differs among the best candidates" (ruled
//!   2026-12-09, an integer from 1 to 4 and no constraint).
//! - "a boolean, one value fits" and "a boolean, both values fit": 2.3,
//!   "Decided." and "Not unique." for a boolean.
//! - "a length an `==` pins at a listed value": 2.2, "First, an `==` is
//!   met as closely as possible", where one listed value meets it.
//! - "a violated constraint the unknown cannot affect": 1, "Counts: a
//!   constraint counts for an unknown if it is inside the unknown's owner
//!   and the unknown can affect it" (ruled 2026-12-08: "A part broken for
//!   a reason the unknown cannot affect leaves the unknown its value").

use crate::case::Case;
use crate::design::Literal::{Bool, Int, Mm};

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "an integer, one value of four fits",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n > 2   constraint n < 4 }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3), Int(4)])
        .every_order(),
        Case::new(
            "an integer, no value fits",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n > 5 }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3)]),
        Case::new(
            "an integer from 1 to 4, nothing chooses",
            "Asm",
            "structure def Asm { let n : Int = {n} }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3), Int(4)]),
        Case::new(
            "a boolean, one value fits",
            "Asm",
            "structure def Asm { let on : Bool = {on}   constraint not on }",
        )
        .unknown("Asm", "on", "Asm.on", &[Bool(false), Bool(true)]),
        Case::new(
            "a boolean, both values fit",
            "Asm",
            "structure def Asm { let on : Bool = {on}   let n : Int = if on then 1 else 2   \
             constraint n >= 1 }",
        )
        .unknown("Asm", "on", "Asm.on", &[Bool(false), Bool(true)]),
        Case::new(
            "a length an `==` pins at a listed value",
            "Asm",
            "structure def Asm { let t : Length = {t}   constraint t == 4mm }",
        )
        .unknown("Asm", "t", "Asm.t", &[Mm(2.0), Mm(4.0), Mm(6.0)])
        .equality("Asm/constraint[0]"),
        Case::new(
            "a violated constraint the unknown cannot affect",
            "Asm",
            "structure def Asm { param k : Int = 3   let n : Int = {n}   constraint n == 2   \
             constraint k >= 4 }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3)])
        .equality("Asm/constraint[0]"),
    ]
}
