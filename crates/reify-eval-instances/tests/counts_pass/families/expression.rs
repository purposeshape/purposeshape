//! An unknown reaches a constraint by the constraint's expression: read
//! in place, through a `let`, through two `let`s, beside a constraint it
//! cannot reach, and with a second unknown in one expression.

use crate::design::{Design, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(5.0), Mm(10.0)];

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "read in place, beside a constraint it cannot reach",
            "Asm",
            "structure def Asm { param k : Length = 3mm   let u : Length = {u}   \
             constraint u * 2 <= 15mm   constraint k >= 4mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "read through a let",
            "Asm",
            "structure def Asm { let u : Length = {u}   let x = u * 2   constraint x <= 15mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "read through two lets",
            "Asm",
            "structure def Asm { let u : Length = {u}   let x = u * 2   let y = x + 1mm   \
             constraint y <= 16mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "an auto parameter of the root",
            "Asm",
            "structure def Asm { param u : Length = {u}   constraint u <= 7mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "two unknowns in one expression, a third alone",
            "Asm",
            "structure def Asm { let u : Length = {u}   let v : Length = {v}   let w : Length = {w}   \
             constraint u + v <= 15mm   constraint w >= 7mm }",
        )
        .unknown("u", "Asm.u", &VALUES)
        .unknown("v", "Asm.v", &VALUES)
        .unknown("w", "Asm.w", &VALUES),
    ]
}
