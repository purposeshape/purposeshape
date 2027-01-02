//! An unknown reaches a constraint through an argument to an instance
//! below, down to a member: `self.d.t` counts and `self.d.w` does not. A
//! sub in its braces form and its call form, a structure value made inline,
//! an argument that is an expression (`t = u * 2`), a writer's name read by
//! a constraint in a sub's braces, a member of another sub read so
//! (`self.e.t` counts and `self.e.w` does not, #13156), another sub read so as
//! a value (a function's argument), a forall block over a keyed collection,
//! each of whose entries it reads at the member it names, in the instance's own
//! body and in a sub's braces, and two levels of nesting.
//! A claim (leaf
//! ψ₄, #12087): an `auto` written by path for a parameter below a sub
//! (`sub m : Mid { leaf.t = auto }`) is the writer's unknown, its slot at the
//! writer's site (`Top/auto[m.leaf.t]`), and the leaf's `t` counts for it
//! while its `w` does not: through one level of subs, through two (over the
//! inner writer's own claim, which the outer one replaces), and through a
//! sub declared under `where`, whose guard reads an argument the claimer
//! writes. That guard holds in every trial: a guard on the path that
//! another unknown of the claim's group can affect is "not built yet", naming
//! #11864 (specification 2.8; the corpus's `TopG3`), which leaves the leaf's
//! presence, and so its problem, undetermined. A value written by path over
//! an argument an inner definition writes for the same parameter (#13149):
//! the inner argument decides nothing there, and the leaf's `t` still counts
//! for what the path is given, which a pass that dropped the parameter with
//! the argument would miss.

use crate::design::{Design, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(10.0), Mm(40.0)];

const PLATE: &str = "structure def Plate { param t : Length   param w : Length = 1mm   constraint t <= 30mm   constraint w >= 2mm }\n";

/// `PLATE` with a default for `t`, so that an instance of it needs no
/// argument where no claim is written.
const LEAF: &str = "structure def Leaf { param t : Length = 1mm   param w : Length = 1mm   constraint t <= 30mm   constraint w >= 2mm }\n";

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
            "an auto written as a sub's argument, bounded in the braces of the instance that writes it",
            "Asm",
            "structure def Pad { param h : Length = 1mm }\n\
             structure def Beam { sub pad : Pad { h = {h} }   minimize self.pad.h }\n\
             structure def Asm { sub a : Beam { constraint pad.h >= 20mm   constraint pad.h <= 30mm } }",
        )
        .owned_by("Asm.a")
        .unknown("h", "Asm.a/auto[pad.h]", &[Mm(10.0), Mm(25.0), Mm(28.0), Mm(40.0)]),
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
            "a sibling's member read in a sub's braces",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub e : Plate {{ t = u }}   \
                 sub d : Plate {{ t = 5mm   constraint self.e.t <= 20mm   \
                 constraint self.e.w >= 2mm }} }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a sibling read as a value in a sub's braces",
            "Asm",
            format!(
                "{PLATE}fn t_of(plate : Plate) -> Length {{ plate.t }}\n\
                 structure def Asm {{ let u : Length = {{u}}   sub e : Plate {{ t = u }}   \
                 sub d : Plate {{ t = 5mm   constraint t_of(self.e) <= 20mm }} }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a forall block over a keyed collection",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub ds : Keyed<Plate> {{ \
                 \"a\" => {{ t = u }} \"b\" => {{ t = 5mm }} }}   \
                 forall d in self.ds: constraint d.t <= 20mm }}"
            ),
        )
        .unknown("u", "Asm.u", &VALUES),
        Design::new(
            "a forall block in a sub's braces over a keyed collection",
            "Asm",
            format!(
                "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub ds : Keyed<Plate> {{ \
                 \"a\" => {{ t = u }} \"b\" => {{ t = 5mm }} }}   \
                 sub p : Plate {{ t = 5mm   forall d in self.ds: constraint d.t <= 20mm }} }}"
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
        Design::new(
            "a claim through one level of subs",
            "Top",
            format!(
                "{LEAF}structure def Mid {{ sub leaf : Leaf }}\n\
                 structure def Top {{ sub m : Mid {{ leaf.t = {{u}} }}   \
                 constraint self.m.leaf.t <= 20mm   constraint self.m.leaf.w >= 2mm }}"
            ),
        )
        .unknown("u", "Top/auto[m.leaf.t]", &VALUES),
        Design::new(
            "a claim through two levels of subs, over the inner writer's own",
            "Root",
            format!(
                "{LEAF}structure def Mid {{ sub leaf : Leaf }}\n\
                 structure def TopD {{ sub m : Mid {{ leaf.t = auto }} }}\n\
                 structure def Root {{ sub top : TopD {{ m.leaf.t = {{u}} }}   \
                 constraint self.top.m.leaf.w >= 2mm }}"
            ),
        )
        .unknown("u", "Root/auto[top.m.leaf.t]", &VALUES),
        Design::new(
            "a claim through a guarded sub",
            "Top",
            format!(
                "{LEAF}structure def MidG {{ param has_leaf : Bool = false   \
                 sub leaf : Leaf where has_leaf }}\n\
                 structure def Top {{ param on : Bool = true   \
                 sub m : MidG {{ has_leaf = on   leaf.t = {{u}} }}   \
                 constraint self.m.leaf.w >= 2mm }}"
            ),
        )
        .unknown("u", "Top/auto[m.leaf.t]", &VALUES),
        Design::new(
            "a value by path over an argument an inner definition writes",
            "Top",
            format!(
                "{LEAF}structure def Mid {{ param p : Length = 5mm   sub leaf : Leaf {{ t = \
                 self.p }} }}\n\
                 structure def Top {{ let u : Length = {{u}}   sub m : Mid {{ leaf.t = u }} }}"
            ),
        )
        .unknown("u", "Top.u", &VALUES),
    ]
}
