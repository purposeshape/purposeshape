//! The third comparison of 2.2, the default, over length unknowns and the
//! shapes where it may not choose (specification 2.2, "Third, the
//! default"; 2.3, "No bound on that side"). Every stretch in this family
//! has a listed value that does not fit beyond each of its ends. An `==`
//! tells apart values inside a stretch in one case alone, where it puts the
//! default's midpoint below the listed values left, which then stand; an
//! objective does only where it leaves part of one (2.2, PROPOSED, the
//! candidate left with the most room): the shapes where the reference is
//! known to read 2.2 otherwise are in `disputed.rs`. The family varies how
//! the bounds are written, what ends a stretch, how many stretches there
//! are, and what else is in the part. The answers are the ones shown to Leo with the rules where one is
//! (2.2, "Shown to Leo with these rules: 7.5 mm, 8 mm, ... 8.5 mm"; entry
//! `default-is-the-middle-of-the-widest-stretch-that-fits`).
//!
//! - "the middle of one bounded stretch": 2.2, "the midpoint of the widest
//!   unbroken stretch of values that fit" (ruled 2026-12-14, "By what
//!   fits"): `t` from 3 to 12 mm, 7.5 mm.
//! - "strict bounds give the same middle": 2.2, "Its ends need not fit, so
//!   a strict and a non-strict bound give the same default": 7.5 mm.
//! - "a bound written through a product": 2.2, "By what fits": `t > 1mm`,
//!   `t < 25mm`, `t * 2 < 30mm`, 8 mm.
//! - "a `!=` ends a stretch": 2.2, "A `!=` ends one like any other
//!   constraint" (ruled 2026-12-14, "All four stand", point 1): `t != 5mm`
//!   in 3 to 12 mm, 8.5 mm.
//! - "two widest stretches of equal width": 2.2, "Two widest stretches of
//!   equal width make the unknown not unique, and both midpoints are shown"
//!   (point 2): `t != 7.5mm` in 3 to 12 mm, 5.25 mm and 9.75 mm.
//! - "a run that reaches the last listed value": 2.3, "A stretch of the
//!   default that ends only at the edge of the range setting gives its
//!   unknown no value in the same way: 'none found'" (point 4).
//! - "an objective through a solve below leaves part of a stretch": 2.2,
//!   PROPOSED, "where the first two comparisons leave a part of a stretch
//!   that is itself an unbroken run of values, the default is the
//!   candidate left that has the most room in the stretch" (Part 5, point
//!   17; entry `default-where-an-objective-leaves-part-of-a-stretch`, with
//!   the objective written by the owner): `minimize self.a.k` reads `len`
//!   only through the answer of `k`'s own solve, leaves 10, 25 and 40 mm of
//!   the stretch 10 to 100 mm, and 40 mm has most room. The entry's own
//!   form is the next case.
//! - "a term below used through an inner solve": the entry
//!   `default-where-an-objective-leaves-part-of-a-stretch` in its own
//!   form, the objective `Beam`'s alone: `Beam`'s `minimize k` is used for
//!   `len` only through the answer of `k`'s own solve (2.2, "Used": "the
//!   answer of a solve below included"), and 40 mm has most room.
//! - "a `!=` at the middle of a stretch no listed value shows": 2.2,
//!   "Third", the midpoint of a stretch the listed values show unbroken
//!   does not fit (`t != 7.5mm`, listed 2, 4, 10 and 14 mm): no value is
//!   claimed, and the reference answers "none found" for it.
//! - "an integer beside a real: the default never ranks across it": 2.2,
//!   "The default never ranks two candidates that differ in an integer"
//!   (point 3), and PROPOSED, "an unknown tied to it is not unique either":
//!   both are not unique; the real one shows the default's value under each
//!   holding of the integer.
//! - "a real an objective reads directly and leaves two values": 2.2, "An
//!   unknown that such an objective reads directly and leaves with several
//!   values is not unique" (ruled 2026-12-14, "Only what no objective
//!   reads"), over a plain real so that the two values tie exactly.
//! - "two roots of an `==`": 2.2, "An unknown that the `==` comparison
//!   leaves with two or more separate values is not unique" (ruled
//!   2026-12-14, "Change to: remove it": `side * side == 1`), with a listed
//!   value between the roots.
//! - "a middle that fits but misses the `==` by half its tolerance": 2.2,
//!   "First" (ruled "As close as possible"), the same sentence, "An
//!   unknown that the `==` comparison leaves with two or more separate
//!   values is not unique", and PROPOSED for the default, "Each chooses
//!   only among the candidates that the ones before it leave equally
//!   good": 0 and 2 mm meet the `==` exactly and fit, and the midpoint 1 mm
//!   of the stretch they bracket fits but misses it by half its tolerance.
//!   Put beside 0 and 2 mm, the `==` comparison drops the midpoint, so they
//!   stand: not unique, 0 and 2 mm (readings 13 and 18). The harm duty,
//!   which does not use the expected answer, also refutes 1 mm by the
//!   listed 0 mm (Part 4). Released from `disputed.rs` by #13047.
//! - "two real unknowns left to the default": 2.2, "For two or more such
//!   unknowns of one part ... Until the search for it is built such a part
//!   answers the failure 'not built yet'" (ruled 2026-12-14, "Rooms,
//!   confirmed when built").

use crate::case::Case;
use crate::definition::Sense::Minimize;
use crate::design::Literal::{self, Int, Mm, Real};

/// One value below 3 mm, two inside 3 to 12 mm, one above.
const AROUND_THREE_TO_TWELVE: [Literal; 4] = [Mm(2.0), Mm(4.0), Mm(11.0), Mm(13.0)];

/// One value below 10 mm, four inside 10 to 100 mm, one above: what the
/// reference tries for `len` in both forms of the entry
/// `default-where-an-objective-leaves-part-of-a-stretch`.
const AROUND_TEN_TO_A_HUNDRED: [Literal; 6] =
    [Mm(5.0), Mm(10.0), Mm(25.0), Mm(40.0), Mm(55.0), Mm(105.0)];

/// What the reference tries for `Beam`'s `k` in both forms of that entry.
const BEAM_K: [Literal; 6] = [Mm(-10.0), Mm(0.0), Mm(15.0), Mm(60.0), Mm(65.0), Mm(110.0)];

fn one_length(name: &'static str, constraints: &str, values: &[Literal]) -> Case {
    Case::new(
        name,
        "Asm",
        format!("structure def Asm {{ let t : Length = {{t}}   {constraints} }}"),
    )
    .unknown("Asm", "t", "Asm.t", values)
}

pub fn cases() -> Vec<Case> {
    [
        bounds(),
        what_ends_a_stretch(),
        two_widest_stretches(),
        where_it_does_not_choose(),
    ]
    .concat()
}

/// One stretch, however its bounds are written, one with no bound, and
/// part of one stretch left by an objective.
pub fn bounds() -> Vec<Case> {
    vec![
        one_length(
            "the middle of one bounded stretch",
            "constraint t >= 3mm   constraint t <= 12mm",
            &AROUND_THREE_TO_TWELVE,
        ),
        one_length(
            "strict bounds give the same middle",
            "constraint t > 3mm   constraint t < 12mm",
            &AROUND_THREE_TO_TWELVE,
        ),
        one_length(
            "a bound written through a product",
            "constraint t > 1mm   constraint t < 25mm   constraint t * 2 < 30mm",
            &[Mm(1.0), Mm(4.0), Mm(12.0), Mm(20.0)],
        ),
        one_length(
            "a run that reaches the last listed value",
            "constraint t >= 3mm",
            &[Mm(2.0), Mm(4.0), Mm(8.0)],
        ),
        Case::new(
            "an objective through a solve below leaves part of a stretch",
            "Asm",
            "structure def Beam { param len : Length   pub let k : Length = auto   \
             constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }\n\
             structure def Asm { sub a : Beam { len = {len} }   \
             constraint self.a.len >= 10mm   constraint self.a.len <= 100mm   {goal} }",
        )
        .goal("minimize self.a.k", &["self.a.k"], Minimize)
        .unknown("Asm", "len", "Asm/auto[a.len]", &AROUND_TEN_TO_A_HUNDRED)
        .below("Asm.a.k", &BEAM_K),
        Case::new(
            "a term below used through an inner solve",
            "Asm",
            "structure def Beam { param len : Length   param k : Length = auto   \
             constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }\n\
             structure def Asm { sub a : Beam { len = {len} }   \
             constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }",
        )
        .unknown("Asm", "len", "Asm/auto[a.len]", &AROUND_TEN_TO_A_HUNDRED)
        .below("Asm.a.k", &BEAM_K),
    ]
}

/// A `!=` that ends a stretch, and one that breaks a stretch at its
/// middle.
pub fn what_ends_a_stretch() -> Vec<Case> {
    vec![
        one_length(
            "a `!=` ends a stretch",
            "constraint t >= 3mm   constraint t <= 12mm   constraint t != 5mm",
            &[Mm(2.0), Mm(5.0), Mm(7.0), Mm(11.0), Mm(13.0)],
        ),
        one_length(
            "a `!=` at the middle of a stretch no listed value shows",
            "constraint t >= 3mm   constraint t <= 12mm   constraint t != 7.5mm",
            &[Mm(2.0), Mm(4.0), Mm(10.0), Mm(14.0)],
        ),
    ]
}

/// Two stretches of equal width.
pub fn two_widest_stretches() -> Vec<Case> {
    vec![one_length(
        "two widest stretches of equal width",
        "constraint t >= 3mm   constraint t <= 12mm   constraint t != 7.5mm",
        &[Mm(2.0), Mm(4.0), Mm(7.5), Mm(11.0), Mm(13.0)],
    )]
}

/// The shapes where the default does not choose, or is not built.
pub fn where_it_does_not_choose() -> Vec<Case> {
    vec![
        Case::new(
            "an integer beside a real: the default never ranks across it",
            "Asm",
            "structure def Asm { let n : Int = {n}   let t : Length = {t}   \
             constraint t >= n * 3mm   constraint t <= 12mm }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2)])
        .unknown("Asm", "t", "Asm.t", &AROUND_THREE_TO_TWELVE),
        Case::new(
            "a real an objective reads directly and leaves two values",
            "Asm",
            "structure def Asm { let t : Real = {t}   constraint t >= 3.0   constraint t <= 7.0   \
             {goal} }",
        )
        .unknown(
            "Asm",
            "t",
            "Asm.t",
            &[Real(2.0), Real(4.0), Real(6.0), Real(8.0)],
        )
        .goal(
            "minimize (t - 5.0) * (t - 5.0)",
            &["(t - 5.0) * (t - 5.0)"],
            Minimize,
        ),
        Case::new(
            "two roots of an `==`",
            "Asm",
            "structure def Asm { let side : Length = {side}   constraint side * side / 1mm == 1mm }",
        )
        .unknown(
            "Asm",
            "side",
            "Asm.side",
            &[Mm(-2.0), Mm(-1.0), Mm(0.0), Mm(1.0), Mm(2.0)],
        )
        .equality("Asm/constraint[0]"),
        Case::new(
            "a middle that fits but misses the `==` by half its tolerance",
            "Asm",
            "structure def Asm { let x : Length = {x}   constraint x >= 0mm   constraint x <= 2mm   \
             constraint x * (2mm - x) * 0.0005 / 1mm == 0mm }",
        )
        .unknown("Asm", "x", "Asm.x", &[Mm(-1.0), Mm(0.0), Mm(2.0), Mm(3.0)])
        .equality("Asm/constraint[2]"),
        Case::new(
            "two real unknowns left to the default",
            "Asm",
            "structure def Asm { let a : Length = {a}   let b : Length = {b}   \
             constraint a > 0mm   constraint b > 0mm   constraint a + b < 70mm }",
        )
        .unknown("Asm", "a", "Asm.a", &[Mm(10.0), Mm(30.0), Mm(50.0)])
        .unknown("Asm", "b", "Asm.b", &[Mm(10.0), Mm(30.0), Mm(50.0)]),
    ]
}
