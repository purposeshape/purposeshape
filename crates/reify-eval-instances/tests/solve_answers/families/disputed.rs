//! Cases on which the reference and the judge disagree, each kept whole
//! and judged by its own ignored test (`disputed.rs` at the check's root)
//! until the task that owns it settles it. One line per case says what
//! disagrees.
//!
//! - "two different nothings" (Part 3, C4 with C5, "The answer depends on
//!   the problem and the solver's settings alone"): an inner "none found"
//!   under `u = 1` and an inner "not built yet" under `u = 2`. The reference
//!   answers what the first trial that showed nothing showed, so `u` is
//!   "none found" where 1 is tried before 2 and the failure "not built yet"
//!   where 2 is; the definition answers the failure under every order
//!   (reading 2 of the definition's readings).
//! - "an inner none found the outer unknown cannot affect" (2.1, PROPOSED,
//!   "where a solve inside answers 'none found' ... that trial shows
//!   nothing"): `u` cannot affect the inner `k`, whose solve finds none
//!   under every outer candidate, and `self.a.k <= u * 1mm` reads it. The
//!   reference leaves the constraint out and answers `u` not unique; the
//!   definition takes the trial to show nothing and answers "none found"
//!   (reading 3).
//! - "a lone fitting real value that is the first listed" (Part 5, point
//!   19, the lead's reading that only an `==` or an objective settles a
//!   real unknown; 2.3, PROPOSED, "this holds whatever other, bounded,
//!   stretches exist"): of 1, 5 and 9 mm only 1 mm fits `0mm <= x <= 3mm`.
//!   The reference keeps 1 mm decided as listed, since it brackets no
//!   stretch; the definition gives it to the default, whose stretch reaches
//!   the first listed value: "none found", no bound (readings 25 and 15).
//!   The sibling check's designs that `shared.rs` leaves out of the gate
//!   by name disagree in the same way at their own two values.
//! - "a middle that fits but misses the `==` by half its tolerance" (2.2,
//!   "Each chooses only among the candidates that the ones before it leave
//!   equally good", PROPOSED for the default; ruled "As close as
//!   possible"; "An unknown that the `==` comparison leaves with two or
//!   more separate values is not unique"): 0 and 2 mm meet the `==`
//!   exactly and fit, and 1 mm misses it by half its tolerance. The
//!   reference tries the midpoint 1 mm for fit only and decides it; the
//!   definition puts it beside 0 and 2 mm, where the `==` comparison drops
//!   it, and answers not unique, 0 and 2 mm (readings 13 and 18). The harm
//!   duty, which does not use the expected answer, also refutes 1 mm by the
//!   listed 0 mm (Part 4).
//! - "two lone fitting reals in one part" (point 19 as above): `a` and
//!   `b` each have one listed value, 5 mm, that fits by inequalities alone.
//!   The reference decides both as listed; the definition gives both to
//!   the default and answers the failure "not built yet" for several tied
//!   real unknowns (reading 25).
//! - "an `==` under a guard the unknown controls" (2.2, "An `==` is met
//!   first and never ends a stretch", ruled 2026-12-14, "By what fits"):
//!   `t == 0mm where t > 11mm` is absent at every listed value that fits.
//!   The reference's finder judges it while halving, so the stretch ends at
//!   11 mm and `t` is 7 mm; with `==` not judged it ends at 12 mm, and the
//!   definition answers 7.5 mm (recorded in the plan, 5.7, "Where the finder
//!   differs from 2.2's stretch", for gate θ₁).
//! - "an objective under a guard that is always false" (1, "Link": "A link
//!   that is absent is no link", ruled 2026-12-10): `minimize x * y where
//!   on` in a sub whose `on` is false, with `x` and `y` fed by `a` and `b`.
//!   The term is absent under every candidate and no unknown can affect its
//!   guard. The reference still ties `a` and `b` into one part, so `a`,
//!   which has no value that fits, takes `b`'s value away; the definition
//!   answers two parts, `b` decided at 1.
//! - "a term below used through an inner solve" (a fault of the judge's
//!   evidence, not of the reference): `Beam`'s `minimize k` reads `len`
//!   only through the answer of `k`'s solve. The reference uses it and
//!   decides 40 mm by most room, as the entry
//!   `default-where-an-objective-leaves-part-of-a-stretch` pins; the
//!   evidence reads the relation as the sibling check does
//!   (`counts_pass/relation.rs`, `Relations::uses_term`), which does not
//!   follow the argument `len` through `k`'s own solve to the term, so the
//!   judge sees no term and answers the middle of the stretch, 55 mm.

use crate::case::Case;
use crate::design::Literal::{Int, Mm};
use crate::families::shows_nothing::{NONE_FOUND_AT_ONE, ONE_TO_THREE_MM, ZERO_TO_TWO};

pub fn two_different_nothings() -> Case {
    Case::new(
        "two different nothings",
        "Asm",
        format!(
            "{NONE_FOUND_AT_ONE}structure def Failing {{ param p : Int   \
             where p == 2 {{ pub let j : Int = auto   constraint j >= 0 }} }}\n\
             structure def Asm {{ let u : Int = {{u}}   sub a : Inner {{ p = u }}   \
             sub b : Failing {{ p = u }}   constraint self.a.k <= 5mm }}"
        ),
    )
    .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
    .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM)
    .equality("Asm.a/constraint[0]")
    .every_order()
}

pub fn an_inner_none_found_the_outer_unknown_cannot_affect() -> Case {
    Case::new(
        "an inner none found the outer unknown cannot affect",
        "Asm",
        "structure def Inner { pub let k : Length = {k}   constraint k >= 2mm }\n\
         structure def Asm { let u : Int = {u}   sub a : Inner   \
         constraint self.a.k <= u * 1mm   constraint u >= 1 }",
    )
    .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
    .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM)
}

pub fn a_lone_fitting_real_value_that_is_the_first_listed() -> Case {
    Case::new(
        "a lone fitting real value that is the first listed",
        "Asm",
        "structure def Asm { let x : Length = {x}   constraint x >= 0mm   constraint x <= 3mm }",
    )
    .unknown("Asm", "x", "Asm.x", &[Mm(1.0), Mm(5.0), Mm(9.0)])
}

pub fn a_middle_that_fits_but_misses_the_equality() -> Case {
    Case::new(
        "a middle that fits but misses the `==` by half its tolerance",
        "Asm",
        "structure def Asm { let x : Length = {x}   constraint x >= 0mm   constraint x <= 2mm   \
         constraint x * (2mm - x) * 0.0005 / 1mm == 0mm }",
    )
    .unknown("Asm", "x", "Asm.x", &[Mm(-1.0), Mm(0.0), Mm(2.0), Mm(3.0)])
    .equality("Asm/constraint[2]")
}

pub fn two_lone_fitting_reals_in_one_part() -> Case {
    Case::new(
        "two lone fitting reals in one part",
        "Asm",
        "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
         constraint a >= 3mm   constraint a <= 7mm   constraint b >= 3mm   constraint b <= 7mm   \
         constraint a + b <= 100mm }",
    )
    .unknown("Asm", "a", "Asm.a", &[Mm(1.0), Mm(5.0), Mm(9.0)])
    .unknown("Asm", "b", "Asm.b", &[Mm(1.0), Mm(5.0), Mm(9.0)])
}

pub fn an_equality_under_a_guard_the_unknown_controls() -> Case {
    Case::new(
        "an `==` under a guard the unknown controls",
        "Asm",
        "structure def Asm { let t : Length = {t}   constraint t >= 3mm   constraint t <= 12mm   \
         constraint t == 0mm where t > 11mm }",
    )
    .unknown("Asm", "t", "Asm.t", &[Mm(2.0), Mm(4.0), Mm(10.0), Mm(14.0)])
    .equality("Asm/constraint[2]")
}

pub fn an_objective_under_a_guard_that_is_always_false() -> Case {
    Case::new(
        "an objective under a guard that is always false",
        "Asm",
        "structure def Pair { param x : Int   param y : Int   param on : Bool = false   \
         minimize x * y where on }\n\
         structure def Asm { let a : Int = {a}   let b : Int = {b}   sub p : Pair { x = a   y = b }   \
         constraint a >= 5   constraint b <= 1 }",
    )
    .unknown("Asm", "a", "Asm.a", &[Int(1), Int(2), Int(3)])
    .unknown("Asm", "b", "Asm.b", &[Int(1), Int(2), Int(3)])
    .objective_guard_fixed("Asm.p", 0)
}

pub fn a_term_below_used_through_an_inner_solve() -> Case {
    Case::new(
        "a term below used through an inner solve",
        "Asm",
        "structure def Beam { param len : Length   param k : Length = auto   \
         constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }\n\
         structure def Asm { sub a : Beam { len = {len} }   \
         constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }",
    )
    .unknown(
        "Asm",
        "len",
        "Asm/auto[a.len]",
        &[Mm(5.0), Mm(10.0), Mm(25.0), Mm(40.0), Mm(55.0), Mm(105.0)],
    )
    .below(
        "Asm.a.k",
        &[Mm(-10.0), Mm(0.0), Mm(15.0), Mm(60.0), Mm(65.0), Mm(110.0)],
    )
}
