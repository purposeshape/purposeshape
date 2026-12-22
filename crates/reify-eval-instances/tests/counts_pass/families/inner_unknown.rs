//! An unknown reaches a constraint through another unknown that the
//! constraint reads, by whatever that unknown's own solve is given: the
//! owner's constraint on what a child decides, and a child's guard on its
//! own unknown.

use crate::design::{Design, Literal::Mm};

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "an owner's constraint on what a child decides",
            "Asm",
            "structure def Beam { param len : Length   param k : Length = auto   constraint k == 100mm - len }\n\
             structure def Asm { let u : Length = {u}   sub a : Beam { len = u }   constraint self.a.k <= 40mm }",
        )
        .unknown("u", "Asm.u", &[Mm(50.0), Mm(70.0)])
        .inner("Asm.a.k", &[Mm(30.0), Mm(50.0)]),
        Design::new(
            "a child's constraint between what it is given and what it decides, read by the owner through a let",
            "Asm",
            "structure def Beam { param len : Length   let k : Length = auto   \
             constraint k >= len   constraint k <= len + 10mm   pub let reach = k }\n\
             structure def Asm { let u : Length = {u}   sub a : Beam { len = u }   let r = self.a.reach   \
             constraint r <= 50mm }",
        )
        .unknown("u", "Asm.u", &[Mm(40.0), Mm(55.0)])
        .inner("Asm.a.k", &[Mm(40.0), Mm(55.0)]),
    ]
}
