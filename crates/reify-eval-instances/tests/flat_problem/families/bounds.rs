//! The shape of a bound: two-sided and strict, pinned by `==`, through a
//! product, through a sum of two unknowns, an integer bounded on both
//! sides, a boolean through a dependent cell, two sides that meet at the
//! one value that fits (two plain bounds, and a product's bound against a
//! plain one), plain constraints that contradict, a strict bound on an
//! integer at a half, and a bound under each connective and through a
//! conditional: a disjunction, an implication, a negation, and a branch
//! the unknown chooses.

use reify_eval_instances::flat_problem::NotPlainBecause::OtherUnknown;

use crate::case::Case;
use crate::design::{Design, Literal::Bool, Literal::Int, Literal::Mm, Literal::Real};

pub fn cases() -> Vec<Case> {
    let mut cases = sides();
    cases.extend(connectives_and_conditionals());
    cases
}

fn connectives_and_conditionals() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a disjunction",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u <= 5mm or u >= 9mm }",
            )
            .unknown("u", "Asm.u", &[Mm(4.0), Mm(5.0), Mm(7.0), Mm(9.0), Mm(10.0)]),
        ),
        Case::stating(
            Design::new(
                "an implication",
                "Asm",
                "structure def Asm { let u : Length = {u}   \
                 constraint (u >= 6mm) implies (u <= 9mm) }",
            )
            .unknown("u", "Asm.u", &[Mm(5.0), Mm(6.0), Mm(9.0), Mm(10.0)]),
        ),
        Case::stating(
            Design::new(
                "a negation",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint not (u > 9mm)   \
                 constraint u >= 2mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(9.0), Mm(10.0)]),
        ),
        Case::stating(
            Design::new(
                "a strict bound on an integer at a half",
                "Asm",
                "structure def Asm { let n : Int = {n}   constraint n >= 5   constraint 2 * n < 11 }",
            )
            .unknown("n", "Asm.n", &[Int(4), Int(5), Int(6)]),
        ),
        Case::stating(
            Design::new(
                "a branch the unknown chooses",
                "Asm",
                "structure def Asm { let r : Real = {r}   constraint r >= 2.0   \
                 constraint (if r >= 1.0 then 1.0 else 3.0) <= 2.0 }",
            )
            .unknown("r", "Asm.r", &[Real(0.5), Real(2.0), Real(3.0)]),
        ),
    ]
}

fn sides() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "two-sided",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u >= 3mm   \
                 constraint u <= 12mm }",
            )
            .unknown("u", "Asm.u", &[Mm(2.0), Mm(3.0), Mm(7.0), Mm(12.0), Mm(13.0)]),
        ),
        Case::stating(
            Design::new(
                "strict on both sides",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u > 2mm   \
                 constraint u < 10mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(2.5), Mm(6.0), Mm(10.0), Mm(11.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "pinned by an equality",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u == 20mm }",
            )
            .unknown("u", "Asm.u", &[Mm(19.0), Mm(19.9995), Mm(20.0), Mm(20.0005), Mm(21.0)]),
        ),
        Case::stating(
            Design::new(
                "a bound through a product",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u * 2 <= 15mm   \
                 constraint u >= 1mm }",
            )
            .unknown("u", "Asm.u", &[Mm(0.5), Mm(1.0), Mm(5.0), Mm(7.5), Mm(8.0)]),
        ),
        Case::stating(
            Design::new(
                "a bound through a sum of two unknowns",
                "Asm",
                "structure def Asm { let u : Length = {u}   let v : Length = {v}   \
                 constraint u + v <= 15mm   constraint u >= 2mm   constraint v >= 2mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(12.0), Mm(13.0), Mm(14.0)])
            .unknown("v", "Asm.v", &[Mm(1.0), Mm(2.0), Mm(3.0), Mm(13.0)]),
        )
        .left_out(&["u"], "Asm/constraint[0]", OtherUnknown)
        .left_out(&["v"], "Asm/constraint[0]", OtherUnknown),
        Case::stating(
            Design::new(
                "an integer bounded on both sides",
                "Asm",
                "structure def Asm { let n : Int = {n}   constraint n >= 2   constraint 3 * n <= 15 }",
            )
            .unknown("n", "Asm.n", &[Int(1), Int(2), Int(3), Int(5), Int(6)]),
        ),
        Case::stating(
            Design::new(
                "a boolean through a dependent cell",
                "Asm",
                "structure def Asm { let on : Bool = {on}   let f = if on then 1.0 else -1.0   \
                 constraint f >= 0.0 }",
            )
            .unknown("on", "Asm.on", &[Bool(false), Bool(true)]),
        ),
        Case::stating(
            Design::new(
                "two sides that meet at the one value that fits",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u >= 5mm   \
                 constraint u <= 5mm }",
            )
            .unknown("u", "Asm.u", &[Mm(4.0), Mm(5.0), Mm(6.0)]),
        ),
        Case::stating(
            Design::new(
                "a product's bound that meets a plain one at the one value that fits",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u * 2 <= 20mm   \
                 constraint u >= 10mm }",
            )
            .unknown("u", "Asm.u", &[Mm(9.0), Mm(10.0), Mm(11.0)]),
        ),
        Case::stating(
            Design::new(
                "plain constraints that contradict",
                "Asm",
                "structure def Asm { let a : Length = {a}   constraint a >= 5mm   \
                 constraint a <= 3mm }",
            )
            .unknown("a", "Asm.a", &[Mm(2.0), Mm(3.0), Mm(4.0), Mm(5.0), Mm(6.0)]),
        ),
    ]
}
