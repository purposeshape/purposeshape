//! An unknown reaches a constraint through an argument to an instance
//! below, down to a member: `self.d.t` counts and `self.d.w` does not. A
//! sub in its braces form and its call form, a structure value made inline,
//! an argument that is an expression (`t = u * 2`), a writer's name read by
//! a constraint in a sub's braces, and two levels of nesting.

use crate::design::{Design, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(10.0), Mm(40.0)];

const PLATE: &str =
    "structure def Plate { param t : Length   param w : Length = 1mm   constraint t <= 30mm   constraint w >= 2mm }\n";

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "a sub's argument, braces form",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
                 constraint self.d.t <= 20mm   constraint self.d.w >= 2mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a sub's argument, call form, an expression",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d = Plate(t: u * 2)   \
                 constraint self.d.t <= 40mm   constraint self.d.w >= 2mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a structure value made inline",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   let d = Plate(t: u)   \
                 constraint d.t <= 20mm   constraint d.w >= 2mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "an auto written as a sub's argument",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ sub d : Plate {{ t = {{u}} }}   constraint self.d.t <= 20mm }}"
            ),
        )
        .unknown("u", "Asm/auto[d.t]", &VALUES),
        Design::new(
            "a writer's name read in a sub's braces",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   \
                 sub d : Plate {{ t = 5mm   constraint u <= 20mm }} }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "two levels of subs",
            "Asm",
            format!(
                "{PLATE}structure def Mid {{ param x : Length   param y : Length = 1mm   \
                 sub p : Plate {{ t = x }}   sub q : Plate {{ t = y }}   constraint self.p.t >= 15mm }}\n\
                 structure def Asm {{ let u : Length = {{u}}   sub m : Mid {{ x = u }} }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a part broken at the only value the owner allows",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   constraint u >= 30mm   sub d : Plate {{ t = u }} }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "an owner one level below the root",
            "Asm",
            format!(
                "{PLATE}structure def Mid {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
                 constraint u >= 30mm }}\n\
                 structure def Asm {{ sub s : Mid   constraint self.s.d.w >= 2mm }}"
            ),
        )
        .owned_by("Asm.s")
        .unknown("u", "Asm.s.u", &VALUES),
        Design::new(
            "two unknowns into one sub",
            "Asm",
            "structure def Pair { param a : Length   param b : Length   constraint a + b <= 30mm }\n\
             structure def Asm { let u : Length = {u}   let v : Length = {v}   sub p : Pair { a = u   b = v } }",
        )
        .unknown("u", "Asm.u", &VALUES)
        .unknown("v", "Asm.v", &VALUES),
    ]
}
