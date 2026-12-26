//! Units: a length beside a dimensionless number (a `Real` factor, a
//! `Real` unknown times a length, an `Int` unknown times a length), and
//! two units of one dimension (`mm` beside `cm` and `m`) in a constraint,
//! in a parameter's default read as a value, and in a braces argument.

use crate::case::Case;
use crate::design::{Design, Literal::Int, Literal::Mm, Literal::Real};

pub fn cases() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a Real factor, a limit in cm and a bound in m",
                "Asm",
                "structure def Asm { param k : Length = 2cm   param f : Real = 2.5   \
                 let u : Length = {u}   constraint u * f <= k   constraint u >= 0.004m }",
            )
            .unknown("u", "Asm.u", &[Mm(3.0), Mm(4.0), Mm(6.0), Mm(8.0), Mm(9.0)]),
        ),
        Case::stating(
            Design::new(
                "a dimensionless unknown times a length",
                "Asm",
                "structure def Asm { param base : Length = 1cm   let r : Real = {r}   \
                 constraint r * base <= 3cm   constraint r >= 0.5 }",
            )
            .unknown(
                "r",
                "Asm.r",
                &[Real(0.25), Real(0.5), Real(2.0), Real(3.0), Real(3.5)],
            ),
        ),
        Case::stating(
            Design::new(
                "a sub's default in cm read as a value, an argument in cm",
                "Asm",
                "structure def Plate { param t : Length   param w : Length = 1.5cm   \
                 constraint t <= 30mm }\n\
                 structure def Asm { let u : Length = {u}   sub d : Plate { t = u + 1cm }   \
                 constraint u + self.d.w <= 4cm   constraint u >= 0.5cm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(4.0), Mm(5.0), Mm(12.0), Mm(20.0), Mm(25.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "an integer times a length",
                "Asm",
                "structure def Asm { let n : Int = {n}   constraint n * 4mm <= 2cm   \
                 constraint n >= 1 }",
            )
            .unknown("n", "Asm.n", &[Int(0), Int(1), Int(3), Int(5), Int(6)]),
        ),
        Case::stating(
            Design::new(
                "an equality pinning to a value in cm",
                "Asm",
                "structure def Asm { param k : Length = 1.2cm   let u : Length = {u}   \
                 constraint u == k }",
            )
            .unknown("u", "Asm.u", &[Mm(11.0), Mm(12.0), Mm(13.0)]),
        ),
    ]
}
