//! A square root in a conditional's branch: the branch not taken at any
//! value that fits, and the branch taken at some values and not at others.
//! The root is evaluated only where its branch is taken, so its domain
//! bounds the unknown only there.

use crate::case::Case;
use crate::design::{Design, Literal::Real};

pub fn cases() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a square root in the branch not taken",
                "Asm",
                "structure def Asm { let r : Real = {r}   constraint r >= 2.0   \
                 constraint (if r >= 1.0 then r else sqrt(1.0 - r)) <= 4.0 }",
            )
            .unknown(
                "r",
                "Asm.r",
                &[Real(1.0), Real(2.0), Real(3.0), Real(4.0), Real(5.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "a square root in a branch taken at some points only",
                "Asm",
                "structure def Asm { let r : Real = {r}   constraint r >= 0.5   \
                 constraint (if r >= 1.0 then r else sqrt(1.0 - r)) <= 4.0 }",
            )
            .unknown(
                "r",
                "Asm.r",
                &[
                    Real(0.25),
                    Real(0.5),
                    Real(1.0),
                    Real(3.0),
                    Real(4.0),
                    Real(5.0),
                ],
            ),
        ),
    ]
}
