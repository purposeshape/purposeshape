//! An unknown reaches a constraint through a named function's body, and
//! through a function value, where everything the unit reads counts.

use crate::design::{Design, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(10.0), Mm(40.0)];

const PLATE: &str =
    "structure def Plate { param t : Length   param w : Length = 1mm   constraint t <= 30mm   constraint w >= 2mm }\n";

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "a named function of a value",
            "Asm",
            "fn twice(x : Length) -> Length { x * 2 }\n\
             structure def Asm { let u : Length = {u}   constraint twice(u) <= 30mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a named function ignoring its argument",
            "Asm",
            "fn five(x : Length) -> Length { 5mm }\n\
             structure def Asm { let u : Length = {u}   constraint five(u) <= 30mm   constraint u <= 30mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a constructor wrapped in a named function",
            "Asm",
            format!(
                "{PLATE}fn mk(v : Length) -> Plate {{ Plate(t: v) }}\n\
                 structure def Asm {{ let u : Length = {{u}}   let d = mk(u)   \
                 constraint d.t <= 20mm   constraint d.w >= 2mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a function value making an instance",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   let mk = |v : Length| Plate(t: v)   \
                 let d = mk(u)   constraint u <= 20mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
    ]
}
