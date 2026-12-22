//! Where an undetermined verdict's gap starts: a parameter with no value
//! the unknown cannot affect, read through a `let` (the plan's `Bracket`);
//! an element read by index past a count the unknown sets (`LetForm`); and
//! a division by an expression of the unknown, named by a `let`.

use crate::design::{Design, Literal::Int, Literal::Mm};

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "a parameter with no value, through a let",
            "Bracket",
            "structure def Bracket { param load : Force   let t : Length = {t}   \
             let stress = load / (t * 20mm)   constraint stress <= 200MPa }",
        )
        .unknown("t", "Bracket.t", &[Mm(5.0), Mm(10.0)]),
        Design::new(
            "an element read past a count",
            "LetForm",
            "structure def Vent { param w : Length = 1mm }\n\
             structure def LetForm { param p : Length = 1mm   let n : Int = {n}   sub xs : List<Vent>   \
             constraint xs.count == n   let y = xs[3].w + p   constraint y > 0mm }",
        )
        .unknown("n", "LetForm.n", &[Int(3), Int(4)]),
        Design::new(
            "a division by zero named by a let",
            "Asm",
            "structure def Asm { let u : Length = {u}   let q = 10mm / (u - 5mm)   constraint q <= 3 }",
        )
        .unknown("u", "Asm.u", &[Mm(5.0), Mm(10.0)]),
    ]
}
