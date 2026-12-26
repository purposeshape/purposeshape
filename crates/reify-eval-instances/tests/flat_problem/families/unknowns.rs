//! One, two and three unknowns: two in one constraint with different
//! weights, each also flattened alone, a part short of its group; two in
//! separate groups; three, a constraint tying two of them, and three all
//! tied by one constraint, a part of three; two value places in one
//! constraint, which must not merge; and one definition's default formula
//! run at two subs, whose cells must not merge.

use reify_eval_instances::flat_problem::NotPlainBecause::OtherUnknown;

use crate::case::Case;
use crate::design::{Design, Literal::Mm};

const PLATE_W_DEFAULT: &str = "structure def Plate { param t : Length   param w : Length = t * 2   \
                               constraint w <= 30mm }\n";

pub fn cases() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "three unknowns tied by one constraint, each with its own weight",
                "Asm",
                "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
                 let c : Length = {c}   constraint a + 2 * b + 3 * c <= 12mm   \
                 constraint a >= 1mm   constraint b >= 1mm   constraint c >= 1mm }",
            )
            .unknown("a", "Asm.a", &[Mm(1.0), Mm(2.0), Mm(3.0)])
            .unknown("b", "Asm.b", &[Mm(1.0), Mm(2.0), Mm(3.0)])
            .unknown("c", "Asm.c", &[Mm(1.0), Mm(2.0), Mm(3.0)]),
        )
        .left_out(&["a"], "Asm/constraint[0]", OtherUnknown)
        .left_out(&["b"], "Asm/constraint[0]", OtherUnknown)
        .left_out(&["c"], "Asm/constraint[0]", OtherUnknown),
        Case::stating(
            Design::new(
                "two unknowns in one constraint with different weights",
                "Asm",
                "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
                 constraint a >= 2mm   constraint b >= 3mm   constraint a + 2 * b <= 30mm }",
            )
            .unknown("a", "Asm.a", &[Mm(1.0), Mm(2.0), Mm(10.0), Mm(24.0), Mm(25.0)])
            .unknown("b", "Asm.b", &[Mm(2.0), Mm(3.0), Mm(8.0), Mm(14.0), Mm(15.0)]),
        )
        .left_out(&["a"], "Asm/constraint[2]", OtherUnknown)
        .left_out(&["b"], "Asm/constraint[2]", OtherUnknown),
        Case::stating(
            Design::new(
                "unknowns in separate groups",
                "Asm",
                "structure def Asm { let u : Length = {u}   let v : Length = {v}   \
                 constraint u >= 2mm   constraint u <= 10mm   constraint v >= 5mm   \
                 constraint v <= 9mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(6.0), Mm(10.0), Mm(11.0)])
            .unknown("v", "Asm.v", &[Mm(4.0), Mm(5.0), Mm(7.0), Mm(9.0), Mm(10.0)]),
        ),
        Case::stating(
            Design::new(
                "three unknowns, a constraint tying two",
                "Asm",
                "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
                 let c : Length = {c}   constraint a + b <= 20mm   constraint a >= 2mm   \
                 constraint b >= 3mm   constraint c >= 4mm   constraint c <= 9mm }",
            )
            .unknown("a", "Asm.a", &[Mm(1.0), Mm(2.0), Mm(10.0), Mm(17.0), Mm(18.0)])
            .unknown("b", "Asm.b", &[Mm(2.0), Mm(3.0), Mm(10.0), Mm(18.0), Mm(19.0)])
            .unknown("c", "Asm.c", &[Mm(3.0), Mm(4.0), Mm(9.0), Mm(10.0)]),
        )
        .left_out(&["a"], "Asm/constraint[0]", OtherUnknown)
        .left_out(&["b"], "Asm/constraint[0]", OtherUnknown),
        Case::stating(
            Design::new(
                "two value places in one constraint",
                "Asm",
                "structure def Asm { param p : Length = 3mm   param q : Length = 5mm   \
                 let u : Length = {u}   constraint u + p * 2 <= q * 4   constraint u >= p }",
            )
            .unknown("u", "Asm.u", &[Mm(2.0), Mm(3.0), Mm(8.0), Mm(14.0), Mm(15.0)]),
        ),
        Case::stating(
            Design::new(
                "one definition's default formula run at two subs",
                "Asm",
                format!(
                    "{PLATE_W_DEFAULT}structure def Asm {{ let u : Length = {{u}}   \
                     constraint u >= 2mm   sub p : Plate {{ t = u }}   sub q : Plate {{ t = u + 5mm }}   \
                     constraint self.p.w + self.q.w <= 42mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(8.0), Mm(10.0)]),
        ),
    ]
}
