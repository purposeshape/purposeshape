//! Seeds that prove the plumbing: one integer unknown of which one value
//! fits, under every order; two integer unknowns whose two fitting pairs
//! leave each not unique; one level of nesting, an inner unknown decided
//! from what the outer one gives it, under an outer `==` exactly one outer
//! value meets; and an integer the owner's objective chooses among those
//! that fit.

use crate::case::Case;
use crate::definition::Sense::Minimize;
use crate::design::Literal::Int;

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "one integer, one value fits",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n > 1   constraint n < 3 }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3)])
        .every_order(),
        Case::new(
            "two integers, two fitting pairs",
            "Asm",
            "structure def Asm { let a : Int = {a}   let b : Int = {b}   constraint a + b == 1 }",
        )
        .unknown("Asm", "a", "Asm.a", &[Int(0), Int(1), Int(2)])
        .unknown("Asm", "b", "Asm.b", &[Int(0), Int(1), Int(2)])
        .equality("Asm/constraint[0]"),
        Case::new(
            "an inner unknown decided from the outer one",
            "Asm",
            "structure def Inner { param p : Int   pub let k : Int = {k}   constraint k == p + 1 }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner { p = u }   constraint self.a.k == 2 }",
        )
        .unknown("Asm", "u", "Asm.u", &[Int(0), Int(1), Int(2)])
        .unknown("Asm.a", "k", "Asm.a.k", &[Int(1), Int(2), Int(3)])
        .equality("Asm/constraint[0]")
        .equality("Asm.a/constraint[0]"),
        Case::new(
            "one integer, the owner's objective chooses",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n >= 1   {goal} }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(0), Int(1), Int(2), Int(3)])
        .goal("minimize n", &["n"], Minimize),
    ]
}
