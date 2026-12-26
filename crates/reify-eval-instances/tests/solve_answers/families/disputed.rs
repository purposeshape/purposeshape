//! Cases on which the reference and the judge disagree, each kept whole
//! and judged by its own ignored test until the task that owns it settles
//! it. One line per case says what disagrees.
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
//! - "an integer beside a real: the default never ranks across it" (2.3,
//!   "Not unique ... two best candidates that differ in it are shown"; 2.2,
//!   PROPOSED, "an unknown tied to it is not unique either"): `n` and `t`
//!   are each not unique in both. The reference shows for `t` the default's
//!   value under each holding of `n`, 7.5 and 9 mm, which no candidate
//!   holds; the definition shows the listed values left, 4 and 11 mm
//!   (reading 19, which says nothing of what is shown).
//! - "a conflict after an earlier rank decided one unknown" (2.2, "A rank
//!   that cannot compare", ruled 2026-12-15, "Only a real conflict"): the
//!   answers agree, `a` 1 and `b` "objectives conflict" at rank 1. Duty 3
//!   breaks: asking the owner's summary after the decisions runs a cell
//!   body that no trial ran, the term cell of `Pull`'s objective, which
//!   reads `b` and so is worked out afresh with `b` given no value.
//! - "a flat objective below that reads an unknown left not unique": the
//!   smallest form of the last, with no rank stopped: `b` is not unique in
//!   both, and duty 3 breaks the same way.
//! - The sibling check's designs that `shared.rs` lists, each for the
//!   reason its list gives: a lone fitting value at an end of its list, as
//!   in "a lone fitting real value that is the first listed"; and "a term
//!   through a let", whose final state runs a cell body no trial ran,
//!   every unknown decided (duty 3).

use crate::case::Case;
use crate::definition::Sense::Minimize;
use crate::design::Literal::{self, Int, Mm};
use crate::families::shared;
use crate::families::shows_nothing::{NONE_FOUND_AT_ONE, ONE_TO_THREE_MM, ZERO_TO_TWO};

const ONE_TO_THREE: [Literal; 3] = [Int(1), Int(2), Int(3)];

pub fn cases() -> Vec<Case> {
    let mut cases = vec![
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
        .every_order(),
        Case::new(
            "an inner none found the outer unknown cannot affect",
            "Asm",
            "structure def Inner { pub let k : Length = {k}   constraint k >= 2mm }\n\
             structure def Asm { let u : Int = {u}   sub a : Inner   \
             constraint self.a.k <= u * 1mm   constraint u >= 1 }",
        )
        .unknown("Asm", "u", "Asm.u", &ZERO_TO_TWO)
        .unknown("Asm.a", "k", "Asm.a.k", &ONE_TO_THREE_MM),
        Case::new(
            "a lone fitting real value that is the first listed",
            "Asm",
            "structure def Asm { let x : Length = {x}   constraint x >= 0mm   constraint x <= 3mm }",
        )
        .unknown("Asm", "x", "Asm.x", &[Mm(1.0), Mm(5.0), Mm(9.0)]),
        Case::new(
            "a middle that fits but misses the `==` by half its tolerance",
            "Asm",
            "structure def Asm { let x : Length = {x}   constraint x >= 0mm   constraint x <= 2mm   \
             constraint x * (2mm - x) * 0.0005 / 1mm == 0mm }",
        )
        .unknown("Asm", "x", "Asm.x", &[Mm(-1.0), Mm(0.0), Mm(2.0), Mm(3.0)])
        .equality("Asm/constraint[2]"),
        Case::new(
            "two lone fitting reals in one part",
            "Asm",
            "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
             constraint a >= 3mm   constraint a <= 7mm   constraint b >= 3mm   constraint b <= 7mm   \
             constraint a + b <= 100mm }",
        )
        .unknown("Asm", "a", "Asm.a", &[Mm(1.0), Mm(5.0), Mm(9.0)])
        .unknown("Asm", "b", "Asm.b", &[Mm(1.0), Mm(5.0), Mm(9.0)]),
        Case::new(
            "an `==` under a guard the unknown controls",
            "Asm",
            "structure def Asm { let t : Length = {t}   constraint t >= 3mm   constraint t <= 12mm   \
             constraint t == 0mm where t > 11mm }",
        )
        .unknown("Asm", "t", "Asm.t", &[Mm(2.0), Mm(4.0), Mm(10.0), Mm(14.0)])
        .equality("Asm/constraint[2]"),
        Case::new(
            "an integer beside a real: the default never ranks across it",
            "Asm",
            "structure def Asm { let n : Int = {n}   let t : Length = {t}   \
             constraint t >= n * 3mm   constraint t <= 12mm }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2)])
        .unknown("Asm", "t", "Asm.t", &[Mm(2.0), Mm(4.0), Mm(11.0), Mm(13.0)]),
        Case::new(
            "a conflict after an earlier rank decided one unknown",
            "Asm",
            "structure def Pull { param y : Int   minimize y   maximize y }\n\
             structure def Asm { let a : Int = {a}   let b : Int = {b}   sub p : Pull { y = b }   \
             constraint a + b <= 10   {goal} }",
        )
        .unknown("Asm", "a", "Asm.a", &ONE_TO_THREE)
        .unknown("Asm", "b", "Asm.b", &ONE_TO_THREE)
        .goal("minimize a", &["a"], Minimize),
        Case::new(
            "a flat objective below that reads an unknown left not unique",
            "Asm",
            "structure def Pull { param y : Int   minimize y * 0 }\n\
             structure def Asm { let b : Int = {b}   sub p : Pull { y = b }   constraint b <= 10 }",
        )
        .unknown("Asm", "b", "Asm.b", &ONE_TO_THREE),
    ];
    cases.extend(shared::disputed_cases());
    cases
}
