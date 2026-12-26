//! Trials that show nothing: an inner solve answers "none found" or a
//! failure under an outer trial, which is neither a fit nor a turning down
//! (specification 2.1, PROPOSED: "where a solve inside answers 'none found'
//! or a failure (cycle, blocked, not built yet) under a trial, for
//! something a counting constraint reads, that trial shows nothing about
//! its candidate"; Part 3, C4: "'None found' is never a wrong answer, and
//! it stays what it is one level up"). The family varies under which outer
//! candidates the inner solve shows nothing, which nothing it shows, and
//! whether anything else settles the candidate.
//!
//! An inner "none found" is an inner real unknown left to the default whose
//! run of fitting listed values reaches the last listed value (2.3, "No
//! bound on that side. ... A stretch of the default that ends only at the
//! edge of the range setting"). An inner failure is an inner unknown for
//! which no candidates are listed, which answers "not built yet" (2.7).
//!
//! - "an inner none found under one outer candidate": C4, "Unless it can
//!   settle its own answer without that candidate, it answers 'none found'
//!   too", beside a candidate that fits and one turned down: never a value
//!   chosen from the rest and never "no value fits". Every order (C5).
//! - "an inner none found under every outer candidate": C4, the same.
//! - "an inner failure under every outer candidate": C4, "or the same
//!   failure".
//! - "an inner failure the outer unknown cannot affect": 2.1, "Where a
//!   constraint that counts answers a failure for a cause no unknown of the
//!   part can affect ... the solve answers the failure 'blocked'", which
//!   C4's "or the same failure" also covers: either failure is right, and
//!   the walk counts where the two are named differently.
//! - "turned down beside an inner none found": 2.1, "A candidate does not
//!   fit, and is turned down, if a constraint that counts is violated",
//!   which a trial showing nothing elsewhere does not undo, so the one other
//!   candidate that fits is decided.
//! - "an inner none found no outer constraint reads": 2.1, "for something a
//!   counting constraint reads": the outer unknown reaches the inner
//!   instance but not its unknown, and is decided.
//! - "two different nothings": an inner "none found" under one outer
//!   candidate and an inner failure under another, C4 with C5 ("The answer
//!   depends on the problem and the solver's settings alone"): a failure
//!   inside outranks a "none found" inside (reading 2), so `u` answers the
//!   failure under every order. Released from `disputed.rs` by #13046.
//!
//! One case of this family is in `disputed.rs`: "an inner none found the
//! outer unknown cannot affect" (2.1, PROPOSED, the sentence above, which
//! does not ask whether the part can affect the inner solve).

use crate::case::Case;
use crate::design::Literal::{self, Int, Mm};

pub const ZERO_TO_TWO: [Literal; 3] = [Int(0), Int(1), Int(2)];

pub const ONE_TO_THREE_MM: [Literal; 3] = [Mm(1.0), Mm(2.0), Mm(3.0)];

/// An inner `k` pinned at 2 mm, unbounded above where `p` is 1.
pub const NONE_FOUND_AT_ONE: &str = "structure def Inner { param p : Int   pub let k : Length = {k}   \
     constraint k == 2mm where p != 1   constraint k >= 2mm where p == 1 }\n";

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "an inner none found under one outer candidate",
            "Asm",
            format!(
                "{NONE_FOUND_AT_ONE}structure def Asm {{ let u : Int = {{u}}   sub a : Inner {{ p = u }}   \
                 constraint self.a.k <= 5mm   constraint u <= 1 }}"
            ),
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM)
        .equality("Asm.a/constraint[0]")
        .every_order(),
        Case::new(
            "an inner none found under every outer candidate",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Length = {k}   \
             constraint k >= 2mm   constraint k >= p * 1mm }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint self.a.k <= 5mm }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM),
        Case::new(
            "an inner failure under every outer candidate",
            "Asm",
            "structure def Inner { param p : Int   pub let j : Int = auto   constraint j >= p }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint self.a.j >= 0 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO),
        Case::new(
            "turned down beside an inner none found",
            "Asm",
            format!(
                "{NONE_FOUND_AT_ONE}structure def Asm {{ let u : Int = {{u}}   sub a : Inner {{ p = u }}   \
                 constraint self.a.k <= 5mm   constraint u < 1 }}"
            ),
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM)
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "an inner failure the outer unknown cannot affect",
            "Asm",
            "structure def Inner { pub let j : Int = auto   constraint j >= 0 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner   constraint self.a.j >= u }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO),
        Case::new(
            "an inner none found no outer constraint reads",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Length = {k}   \
             constraint k >= 2mm   constraint p >= 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint u <= 1 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM),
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
    ]
}
