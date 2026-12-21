//! An unknown reaches a constraint by whether it exists: a guard on the
//! constraint, a `where` block, an `else` branch, a guard on a sub whose
//! constraint never reads the unknown, a count of a collection with a
//! forall block over it, and a branch choosing between two instances.

use crate::design::{Design, Literal::Bool, Literal::Int, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(5.0), Mm(10.0)];

pub fn designs() -> Vec<Design> {
    vec![
        Design::new(
            "a boolean unknown as a guard on a sub",
            "Asm",
            "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
             structure def Asm { let on : Bool = {on}   where on { sub fan : Fan } }",
        )
        .unknown("on", "Asm.on", &[Bool(false), Bool(true)]),
        Design::new(
            "a guard on a constraint the unknown does not read",
            "Asm",
            "structure def Asm { param k : Length = 3mm   let u : Length = {u}   \
             where u > 7mm { constraint k >= 4mm } }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a guard through a let, and its else branch",
            "Asm",
            "structure def Asm { param k : Length = 3mm   let u : Length = {u}   let big = u > 7mm   \
             where big { constraint k >= 4mm } else { constraint k <= 2mm } }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a guard on a sub whose constraint reads nothing of the unknown",
            "Asm",
            "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
             structure def Asm { let u : Length = {u}   sub fan : Fan where u < 7mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a guard two levels down",
            "Asm",
            "structure def Fan { param w : Length = 1mm   constraint w >= 2mm }\n\
             structure def Mid { param on : Bool = true   sub fan : Fan where on }\n\
             structure def Asm { let u : Length = {u}   sub m : Mid { on = u < 7mm } }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a count, with a forall block over the collection",
            "Asm",
            "structure def Vent { param w : Length = 1mm   constraint w >= 2mm }\n\
             structure def Asm { let n : Int = {n}   sub vents : List<Vent>   constraint vents.count == n   \
             forall v in vents : constraint v.w > 3mm }",
        )
        .unknown("n", "Asm.n", &[Int(1), Int(2)]),
        Design::new(
            "a branch choosing between two instances",
            "Asm",
            "structure def Plate { param t : Length   constraint t >= 2mm }\n\
             structure def Asm { let u : Length = {u}   \
             let d = if u > 7mm then Plate(t: 1mm) else Plate(t: 3mm)   constraint u >= 1mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a branch inside the constraint",
            "Asm",
            "structure def Asm { param k : Length = 3mm   let u : Length = {u}   \
             constraint (if u > 7mm then k else 1mm) <= 2mm }",
        )
        .unknown("u", "Asm.u", &VALUES),
    ]
}
