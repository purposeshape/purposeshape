//! Nesting: an inner instance decides its own unknowns from what an outer
//! candidate hands it, and the outer solve reads the answer (specification
//! 2.4, "The definition is applied from the inside out"; Part 3, C6;
//! catalogue S9). Every inner unknown that has a slot is judged at its own
//! level in every context of the levels above, and the all-`auto` program
//! is held to what each context's own program says. The family varies what
//! the inner solve answers under each outer candidate, how deep the levels
//! go, how the outer unknown is passed, and who owns an `auto` written as
//! an argument.
//!
//! - "an inner unknown decided from what the outer one feeds it": 2.4,
//!   "Under a trial of an outer candidate, an inner instance is handed
//!   values, and its own parts are answered by 2.1 to 2.3".
//! - "an inner instance with no answer whatever it is given": 2.1, "So an
//!   inner instance that has no answer whatever it is given takes the outer
//!   unknown's value away" (ruled 2026-12-09; entry
//!   `inner-part-broken-whatever-given-takes-outer-value`).
//! - "an inner solve not unique under one outer candidate": 2.1, "A cause
//!   that is another unknown whose own solve answered 'no value fits' or
//!   'not unique' is one the part's unknowns can affect": that candidate is
//!   turned down.
//! - "an objective in a sub that is there for an inner answer not unique"
//!   and "... that is there at one outer value alone": 2.1 turns a candidate
//!   down for a constraint that counts, and the sub holds none; and 2.2, "A
//!   rank that cannot compare", for its term, which has no value there for a
//!   cause the part can affect (#13325). The inner unknown is written `auto`
//!   with its list, since an objective's sense is read from its holder's
//!   problem, which is of undetermined presence in a level of its own.
//! - "two levels of nesting": 2.4 over three owners.
//! - "the outer unknown passed inside an expression": 2.2, "Used. ...
//!   passed inside an expression such as `t = u * 2`", for a constraint.
//! - "the outer unknown read in the inner instance's braces, in a sibling's
//!   value": 2.4 where nothing the inner instance is given holds the outer
//!   unknown: only a line of its braces reads it, through the value of a
//!   sibling that is given it (#13156).
//! - "an `auto` written as a sub's argument": 1, "Unknown: ... the
//!   instance that receives it decides nothing for that parameter".
//! - "two subs of one definition given different arguments" and "... given
//!   equal arguments": 2.4, "what an instance answers depends on its
//!   definition, the braces written for it and what it is given, and on
//!   nothing else". The inner unknown of a definition used twice has one
//!   slot for both instances, so it is written `auto` with its list and
//!   judged only through the outer level.

use crate::case::Case;
use crate::definition::Sense::Maximize;
use crate::design::Literal::{self, Int};

const ZERO_TO_TWO: [Literal; 3] = [Int(0), Int(1), Int(2)];

pub fn cases() -> Vec<Case> {
    [what_the_inner_solve_answers(), two_levels(), how_passed()].concat()
}

/// An inner solve that decides, has no answer, or is not unique, by what
/// the outer unknown hands it.
pub fn what_the_inner_solve_answers() -> Vec<Case> {
    vec![
        Case::new(
            "an inner unknown decided from what the outer one feeds it",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = {k}   constraint k == p * 2 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint self.a.k >= 3   constraint self.a.k <= 5 }",
        )
        .unknown("Asm", "u", "Asm.u", &[Int(0), Int(1), Int(2), Int(3)])
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(0), Int(2), Int(4), Int(6)])
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "an inner instance with no answer whatever it is given",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = {k}   \
             constraint k >= 5   constraint k <= 3   constraint k >= p }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint self.a.k >= 0 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(2), Int(4), Int(6)]),
        Case::new(
            "an inner solve not unique under one outer candidate",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = {k}   \
             constraint k == p where p != 1   constraint k >= 1 where p == 1   \
             constraint k <= 2 where p == 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint self.a.k >= 0   constraint u >= 1 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(0), Int(1), Int(2)])
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "an objective in a sub that is there for an inner answer not unique",
            "Asm",
            "structure def Goal { param t : Int   maximize t }\n\
             structure def Inner { param p : Int   pub let k : Int = auto   \
             where k > 0 { sub o : Goal { t = p } } }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             constraint u <= 1   {goal} }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .below("Asm.a.k", &ZERO_TO_TWO)
        .goal("maximize u", &["u"], Maximize),
        Case::new(
            "an objective in a sub that is there at one outer value alone",
            "Asm",
            "structure def Down { param t : Int   minimize (1 - t * 2) * (t + 1) }\n\
             structure def Inner { param p : Int   pub let k : Int = auto   \
             constraint k >= 2 where p == 0   constraint k <= 2 where p == 0   \
             where k > 0 { sub o : Down { t = p } } }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u } }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .below("Asm.a.k", &ZERO_TO_TWO),
    ]
}

/// Two levels of nesting.
pub fn two_levels() -> Vec<Case> {
    vec![
        Case::new(
            "two levels of nesting",
            "Asm",
            "structure def Leaf { param q : Int   pub let m : Int = {m}   constraint m == q + 1 }\n\
             structure def Mid { param p : Int   pub let k : Int = {k}   sub l : Leaf { q = k }   \
             constraint k == p + 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Mid { p = u }   \
             constraint self.a.l.m == 3 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(1), Int(2), Int(3)])
        .unknown("Asm.a.l", "m", "Asm.a.l.m", &[Int(2), Int(3), Int(4)])
        .equality("Asm/constraint[0]")
        .equality("Asm.a/constraint[0]")
        .equality("Asm.a.l/constraint[0]"),
    ]
}

/// The outer unknown passed in an expression or written as an argument,
/// and one definition used twice.
pub fn how_passed() -> Vec<Case> {
    vec![
        Case::new(
            "the outer unknown passed inside an expression",
            "Asm",
            "structure def Inner { param t : Int   pub let k : Int = {k}   constraint k == t + 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { t = u * 2 }   \
             constraint self.a.k == 3 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(1), Int(3), Int(5)])
        .equality("Asm/constraint[0]")
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "the outer unknown read in the inner instance's braces, in a sibling's value",
            "Asm",
            "structure def Leaf { param t : Int }\n\
             structure def Inner { pub let k : Int = {k} }\n\
             fn t_of(leaf : Leaf) -> Int { leaf.t }\n\
             structure def Asm { let u : Int = {u}   sub leaf : Leaf { t = u }   \
             sub a : Inner { constraint k == t_of(self.leaf) + 1 }   constraint self.a.k == 2 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(1), Int(2), Int(3)])
        .equality("Asm/constraint[0]")
        .equality("Asm.a/braces/constraint[0]"),
        Case::new(
            "an `auto` written as a sub's argument",
            "Asm",
            "structure def Beam { param len : Int   pub let k : Int = {k}   \
             constraint k == len + 1   constraint len >= 1 }\n\
             structure def Asm { sub a : Beam { len = {len} }   constraint self.a.k <= 2 }",
        )
        .unknown("Asm", "len", "Asm/auto[a.len]", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(1), Int(2), Int(3)])
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "two subs of one definition given different arguments",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = auto   constraint k == p + 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             sub b : Inner { p = u + 1 }   constraint self.a.k + self.b.k == 5 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .below("Asm.a.k", &[Int(1), Int(2), Int(3), Int(4)])
        .below("Asm.b.k", &[Int(1), Int(2), Int(3), Int(4)])
        .equality("Asm/constraint[0]"),
        Case::new(
            "two subs of one definition given equal arguments",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = auto   constraint k == p + 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   \
             sub b : Inner { p = u }   constraint self.a.k + self.b.k == 4 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .below("Asm.a.k", &[Int(1), Int(2), Int(3), Int(4)])
        .below("Asm.b.k", &[Int(1), Int(2), Int(3), Int(4)])
        .equality("Asm/constraint[0]"),
    ]
}
