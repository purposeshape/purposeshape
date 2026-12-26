//! A constraint that cannot be evaluated, by whether the unknown can affect
//! why: left out where it cannot, turned down where the candidate itself
//! makes the gap (specification 2.1, "undetermined, where the part's
//! unknowns can affect no cause of that. Such a constraint is left out"
//! and "A candidate does not fit, and is turned down, if ... undetermined
//! for a cause that an unknown of the part can affect"). The family varies
//! where the gap starts: a root parameter with no value, an element a count
//! leaves out, a division by zero.
//!
//! - "a root parameter with no value": 2.1, left out (ruled 2026-12-08,
//!   "Decide from the rest"; the `Bracket` with `load` missing, written
//!   over an integer).
//! - "an element that is there for one count only": 2.1, turned down
//!   (ruled 2026-12-09, "Turned down": `n` = 3 for the count; entry
//!   `candidate-that-makes-the-gap-is-turned-down`).
//! - "a division by zero at one candidate": 1, "Cause ... a division by
//!   zero", one the candidate makes, turned down.
//! - "a left-out constraint still ties": 1, "Link: ... PROPOSED, and open
//!   (Part 5, point 2): a constraint that is left out (2.1) is still a
//!   link"; `a` has no value that fits, so neither has `b` (entry
//!   `left-out-constraint-still-ties`, over integers).
//! - "a link whose guard an unknown controls still ties": 1, "Link",
//!   PROPOSED: "a link whose presence an unknown can affect ties every
//!   unknown that can affect it or its guard" (Part 5, point 2, second
//!   half): `a + b <= 100 where b > 10` is absent at every listed `b` and
//!   still ties `a` and `b`, so neither has a value.

use crate::case::Case;
use crate::design::Literal::Int;

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "a root parameter with no value",
            "Bracket",
            "structure def Bracket { param load : Int   let n : Int = {n}   \
             constraint n > 1   constraint n < 3   constraint load * n <= 100 }",
        )
        .unknown(
            "Bracket",
            "n",
            "Bracket.n",
            &[Int(1), Int(2), Int(3), Int(4)],
        ),
        Case::new(
            "an element that is there for one count only",
            "M",
            "structure def Vent { param area : Length = 2mm }\n\
             structure def M { let n : Int = {n}   sub vents : List<Vent>   \
             constraint vents[2].area >= 1mm   constraint vents.count == n }",
        )
        .unknown("M", "n", "M.n", &[Int(1), Int(2), Int(3)])
        .equality("M/constraint[1]"),
        Case::new(
            "a division by zero at one candidate",
            "S",
            "structure def S { let n : Int = {n}   constraint 6 / (n - 2) >= 3 }",
        )
        .unknown("S", "n", "S.n", &[Int(1), Int(2), Int(3)]),
        Case::new(
            "a left-out constraint still ties",
            "Tie",
            "structure def Tie { param load : Int   let a : Int = {a}   let b : Int = {b}   \
             constraint a >= 5   constraint a <= 3   constraint b == 7   \
             constraint load * a * b <= 200 }",
        )
        .unknown("Tie", "a", "Tie.a", &[Int(2), Int(4), Int(6)])
        .unknown("Tie", "b", "Tie.b", &[Int(6), Int(7)])
        .equality("Tie/constraint[2]"),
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
