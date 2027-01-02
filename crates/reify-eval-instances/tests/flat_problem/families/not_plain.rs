//! A part holding a constraint that is not plain beside plain ones, at
//! least one design per reason: an inner solve; a count; an instance made
//! inline, behind a named function, and inside a named function's body
//! whose result is a value; a read that is not an expression (and beside
//! it the same presence read through a `let` the part cannot affect, which
//! is plain), and a named function the engine does not build, a state test
//! in its body; a guard the unknown moves, an entry the part reaches of a
//! keyed collection under a guard, a link read present and a link read
//! absent; a forall block; another unknown. In each, the plain bounds
//! leave values the constraint left out excludes.

use reify_eval_instances::flat_problem::NotPlainBecause::{
    Count, Guarded, InnerSolve, MadeInstance, NotAnExpression, OtherUnknown, OverElements,
};

use crate::case::Case;
use crate::design::{Design, Literal::Int, Literal::Mm};

pub fn cases() -> Vec<Case> {
    let mut cases = solves_counts_and_instances();
    cases.extend(reads_and_guards());
    cases
}

fn solves_counts_and_instances() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "an owner's bounds beside a constraint on what a child decides",
                "Asm",
                "structure def Beam { param len : Length   param k : Length = auto   \
                 constraint k == 100mm - len }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 20mm   \
                 constraint u <= 80mm   sub a : Beam { len = u }   constraint self.a.k <= 40mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(10.0), Mm(20.0), Mm(60.0), Mm(80.0), Mm(90.0)],
            )
            .inner(
                "Asm.a.k",
                &[Mm(90.0), Mm(80.0), Mm(40.0), Mm(20.0), Mm(10.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", InnerSolve)
        .left_out(&["u"], "Asm.a/constraint[0]", InnerSolve),
        Case::stating(
            Design::new(
                "elements and the count of a collection whose count the unknown sets",
                "Asm",
                "structure def Vent { param w : Length = 2mm }\n\
                 structure def Asm { let n : Int = {n}   sub vents : List<Vent>   \
                 constraint vents.count == n   constraint n >= 2   constraint n <= 4   \
                 constraint vents[1].w <= 5mm   constraint 2 < vents.count }",
            )
            .unknown("n", "Asm.n", &[Int(1), Int(2), Int(3), Int(4), Int(5)]),
        )
        .left_out(&["n"], "Asm/constraint[2]", Count)
        .left_out(&["n"], "Asm/constraint[3]", Count)
        .unentered(&["n"], "Asm.vents"),
        Case::stating(
            Design::new(
                "an instance made behind a named function, beside plain bounds",
                "Asm",
                "structure def Plate { param t : Length   constraint t >= 3mm }\n\
                 fn mk(v : Length) -> Plate { Plate(t: v) }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 1mm   \
                 constraint u <= 25mm   let d = mk(u)   constraint d.t <= 20mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(3.0), Mm(10.0), Mm(20.0), Mm(25.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", MadeInstance)
        .unentered(&["u"], "Asm.d/made[0,0]"),
        Case::stating(
            Design::new(
                "an instance made inline, beside plain bounds",
                "Asm",
                "structure def Plate { param t : Length   constraint t >= 3mm }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 1mm   \
                 constraint u <= 25mm   let d = Plate(t: u)   constraint d.t <= 20mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(3.0), Mm(10.0), Mm(20.0), Mm(25.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", MadeInstance)
        .unentered(&["u"], "Asm.d/made[0]"),
        Case::stating(
            Design::new(
                "an instance made inside a named function's body, its result a value, beside \
                 plain bounds",
                "Asm",
                "structure def Plate { param t : Length }\n\
                 fn thick(v : Length) -> Length { let p = Plate(t: v); p.t }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 1mm   \
                 constraint u <= 25mm   constraint thick(u) <= 20mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(3.0), Mm(10.0), Mm(20.0), Mm(25.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", MadeInstance),
    ]
}

fn reads_and_guards() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a presence read in a counting constraint",
                "Asm",
                "structure def Fan { param w : Length = 3mm }\n\
                 structure def Asm { param on : Bool = true   let u : Length = {u}   \
                 sub fan : Fan where on   constraint u >= 2mm   \
                 constraint present(self.fan) and u <= 9mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(9.0), Mm(10.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[1]", NotAnExpression),
        Case::stating(
            Design::new(
                "a named function the engine does not build, a state test in its body, beside \
                 plain bounds",
                "Asm",
                "fn known(x : Length) -> Bool { determined(x) }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 1mm   \
                 constraint u <= 25mm   constraint known(u) }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(3.0), Mm(10.0), Mm(20.0), Mm(25.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", NotAnExpression),
        Case::stating(
            Design::new(
                "a presence read through a let the part cannot affect",
                "Asm",
                "structure def Fan { param w : Length = 3mm }\n\
                 structure def Asm { param on : Bool = true   let u : Length = {u}   \
                 sub fan : Fan where on   let pf = present(self.fan)   constraint u >= 2mm   \
                 constraint u <= (if pf then 9mm else 20mm) }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(9.0), Mm(10.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "a constraint under a guard the unknown moves, beside plain bounds",
                "Asm",
                "structure def Asm { let u : Length = {u}   constraint u >= 2mm   \
                 constraint u <= 20mm   where u > 7mm { constraint u <= 12mm } }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(10.0), Mm(13.0), Mm(20.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", Guarded),
        Case::stating(
            Design::new(
                "a keyed collection under a guard, its entry given an expression of the unknown \
                 in braces and read by key, beside plain bounds",
                "Asm",
                "structure def Vent { param w : Length = 1mm }\n\
                 structure def Asm { param on : Bool = true   let u : Length = {u}   \
                 sub vents : Keyed<Vent> where on { \"a\" => { w = u * 2 } }   \
                 constraint u >= 2mm   constraint u <= 20mm   constraint vents[\"a\"].w <= 16mm }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(8.0), Mm(10.0), Mm(20.0)],
            ),
        )
        .left_out(&["u"], "Asm/constraint[2]", Guarded)
        .unentered(&["u"], "Asm.vents[\"a\"]"),
        Case::stating(
            Design::new(
                "a link the unknown cannot move, read present",
                "Asm",
                "structure def Asm { param on : Bool = true   let u : Length = {u}   \
                 constraint u >= 2mm   constraint u <= 9mm where on }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(9.0), Mm(10.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "a link the unknown cannot move, read absent",
                "Asm",
                "structure def Asm { param on : Bool = false   let u : Length = {u}   \
                 constraint u >= 2mm   constraint u <= 9mm where on }",
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(9.0), Mm(10.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "a forall block beside a plain bound",
                "Asm",
                "structure def Bar { param length : Length = 100mm }\n\
                 structure def Asm { let t : Length = {t}   constraint t >= 50mm   \
                 sub bs : List<Bar>   constraint bs.count == 2   \
                 forall b in bs: constraint b.length >= t }",
            )
            .unknown(
                "t",
                "Asm.t",
                &[Mm(40.0), Mm(50.0), Mm(80.0), Mm(100.0), Mm(110.0)],
            ),
        )
        .left_out(&["t"], "Asm/constraint[1]", OverElements),
        Case::stating(
            Design::new(
                "a forall block over a keyed collection, one entry given the unknown, beside \
                 plain bounds",
                "Asm",
                "structure def Bar { param length : Length = 100mm }\n\
                 structure def Asm { let t : Length = {t}   constraint t >= 50mm   \
                 constraint t <= 100mm   \
                 sub bs : Keyed<Bar> { \"a\" => { length = t }   \"b\" => { length = 120mm } }   \
                 forall b in self.bs: constraint b.length <= 80mm }",
            )
            .unknown(
                "t",
                "Asm.t",
                &[Mm(40.0), Mm(50.0), Mm(80.0), Mm(100.0), Mm(110.0)],
            ),
        )
        .left_out(&["t"], "Asm/constraint[2]", OverElements)
        .unentered(&["t"], "Asm.bs[\"a\"]"),
        Case::stating(
            Design::new(
                "a constraint tying two unknowns, flattened for one of them",
                "Asm",
                "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
                 constraint a >= 2mm   constraint a + b <= 20mm   constraint b >= 3mm }",
            )
            .unknown(
                "a",
                "Asm.a",
                &[Mm(1.0), Mm(2.0), Mm(10.0), Mm(17.0), Mm(18.0)],
            )
            .unknown(
                "b",
                "Asm.b",
                &[Mm(2.0), Mm(3.0), Mm(10.0), Mm(18.0), Mm(19.0)],
            ),
        )
        .left_out(&["a"], "Asm/constraint[1]", OtherUnknown)
        .left_out(&["b"], "Asm/constraint[1]", OtherUnknown),
    ]
}
