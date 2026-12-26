//! Three unknowns of one owner (catalogue S4: only with three can a group
//! lose its first unknown and still be a group). The family varies how
//! the three are linked, which of them is present, and how long each list
//! is (specification 1, "Group", "Link" and "Part"; 2.3).
//!
//! - "a chain, one combination fits": 1, "Part: ... directly or through a
//!   chain of links"; 2.3, "Decided. ... With one best candidate, that is
//!   every unknown of the part", under every order of requests (C5).
//! - "one decided, two not unique": 2.3, "Not unique. ... So one part can
//!   decide some of its unknowns and not others".
//! - "the first unknown under a false guard" and "the first unknown under
//!   a true guard": 2.3, "One more case ... an unknown whose presence is
//!   undetermined" by its first half, "Part: the present unknowns of one
//!   group fall into parts": the group's first-written unknown is absent
//!   and the other two are still decided; with the guard true all three
//!   are.
//! - "lists of two, three and four values": 2.3, "Decided." over lists of
//!   different lengths.
//! - "a group of three in two parts": 1, "Link: ... A link that is absent
//!   is no link", its guard a root parameter fixed before the first trial,
//!   as the case states, so a group of three falls into a part of two and
//!   a part of one.

use crate::case::Case;
use crate::design::Literal::{self, Int};

const ZERO_TO_TWO: [Literal; 3] = [Int(0), Int(1), Int(2)];

fn three(name: &'static str, text: &'static str) -> Case {
    Case::new(name, "Asm", text)
        .unknown("Asm", "a", "Asm.a", &ZERO_TO_TWO)
        .unknown("Asm", "b", "Asm.b", &ZERO_TO_TWO)
        .unknown("Asm", "c", "Asm.c", &ZERO_TO_TWO)
}

pub fn cases() -> Vec<Case> {
    vec![
        three(
            "a chain, one combination fits",
            "structure def Asm { let a : Int = {a}   let b : Int = {b}   let c : Int = {c}   \
             constraint a + 1 == b   constraint b + 1 == c }",
        )
        .equality("Asm/constraint[0]")
        .equality("Asm/constraint[1]"),
        three(
            "one decided, two not unique",
            "structure def Asm { let a : Int = {a}   let b : Int = {b}   let c : Int = {c}   \
             constraint a == 1   constraint a + b + c == 3 }",
        )
        .equality("Asm/constraint[0]")
        .equality("Asm/constraint[1]"),
        three(
            "the first unknown under a false guard",
            "structure def Asm { param on : Bool = false   \
             where on { let a : Int = {a}   constraint a + b == 2 }   \
             let b : Int = {b}   let c : Int = {c}   constraint b + 1 == c   constraint c == 2 }",
        ),
        three(
            "the first unknown under a true guard",
            "structure def Asm { param on : Bool = true   \
             where on { let a : Int = {a}   constraint a + b == 2 }   \
             let b : Int = {b}   let c : Int = {c}   constraint b + 1 == c   constraint c == 2 }",
        ),
        Case::new(
            "lists of two, three and four values",
            "Asm",
            "structure def Asm { let a : Int = {a}   let b : Int = {b}   let c : Int = {c}   \
             constraint a + b + c == 6 }",
        )
        .unknown("Asm", "a", "Asm.a", &[Int(0), Int(1)])
        .unknown("Asm", "b", "Asm.b", &ZERO_TO_TWO)
        .unknown("Asm", "c", "Asm.c", &[Int(0), Int(1), Int(2), Int(3)])
        .equality("Asm/constraint[0]"),
        three(
            "a group of three in two parts",
            "structure def Asm { param link : Bool = false   \
             let a : Int = {a}   let b : Int = {b}   let c : Int = {c}   \
             constraint a + b == 2   constraint b + c == 3 where link   constraint c == 1 }",
        )
        .guard_fixed("Asm/constraint[1]"),
    ]
}
