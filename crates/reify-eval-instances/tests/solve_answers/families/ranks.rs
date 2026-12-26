//! The second comparison of 2.2: the written objectives, rank by rank,
//! among the candidates the `==` comparison left (specification 2.2,
//! "Second, the written objectives, rank by rank"; 2.6, what ties
//! unknowns). The family varies the sense, the terms an objective splits
//! into, who wrote each objective and so its rank, how far apart an
//! earlier rank's sums are, and what stops a rank. Integers wherever the
//! shape allows, so that every sum is exact.
//!
//! - "a maximize over an integer": 2.2, "Second"; 2.3, "Decided".
//! - "rail plus post: two parts, and post still minimised": 2.6, "A term of
//!   an objective ties only the unknowns that can affect that term" (ruled
//!   2026-12-13, "Yes: post is 2 mm"): `rail` has no value that fits.
//! - "rail times post: one term ties both": 2.6, "A term that is not a sum
//!   ties every unknown of the owner that can affect it" (ruled 2026-12-15,
//!   the fifth smaller point): neither has a value.
//! - "the user's objective before the used part's": 2.2, "Before": "the
//!   user of a part before the part" (ruled 2026-12-13, "User before
//!   used"): the owner's `maximize n` chooses before `Beam`'s
//!   `minimize len`.
//! - "an earlier sum a millionth of a millimetre better decides alone":
//!   2.2, "Between ranks ... a later rank chooses only among candidates
//!   with the same value of every earlier sum" (ruled 2026-12-15, "Exact"):
//!   the owner's sums differ by far less than any tolerance, and `Beam`'s
//!   rank is not consulted between them.
//! - "a conflict after an earlier rank decided one unknown": 2.2, "A rank
//!   that cannot compare ... an unknown that has one value among the
//!   candidates left is decided, and every other unknown of the part has
//!   no value" (ruled 2026-12-15, "Only a real conflict"): the owner's
//!   `minimize a` leaves `a` one value, then `Pull`'s `minimize y` beside
//!   its `maximize y` leaves no candidate best for both, and the rank takes
//!   no value from `a`.
//! - "an objective undetermined for a cause no unknown can affect": 2.2,
//!   "A rank that cannot compare ... one of its terms cannot be evaluated
//!   under the candidates left, for a cause no unknown of the part can
//!   affect (`minimize t * load` with `load` missing)".
//! - "an objective in a sub's braces ranks as its writer's": 2.2,
//!   "Writer": "A line written in a sub's braces ... its writer is the
//!   instance that wrote the braces" (ruled 2026-12-13; entry
//!   `braces-objective-ranks-as-its-writers`): the braces' `maximize len`,
//!   written by `Asm`, before `Beam`'s own `minimize len`.
//! - "two walls of one rank, their terms added under a shared limit": 2.2,
//!   "Within a rank", PROPOSED, and Part 5, point 22: the two walls'
//!   `minimize t * rho` are one sum, least at (9, 5), where each taken
//!   alone would leave no candidate best for both (entry
//!   `pass-through-wrapper-adds-no-rank`, `AsmR`, in integers).
//! - "an objective under a guard that is always false": 1, "Link": "A link
//!   that is absent is no link" (ruled 2026-12-10), and, PROPOSED,
//!   "absence is judged before the first trial, so only a link whose
//!   presence no unknown of the group can affect can be absent":
//!   `minimize x * y where on` in a sub whose `on` is false, with `x` and
//!   `y` fed by `a` and `b`. No unknown can affect the guard, so the term
//!   ties nothing: two parts, `a` with no value that fits and `b` decided
//!   at 1 (#13048).

use crate::case::Case;
use crate::definition::Sense::{Maximize, Minimize};
use crate::design::Literal::{self, Int, Mm};

const ONE_TO_THREE: [Literal; 3] = [Int(1), Int(2), Int(3)];

const RAIL: [Literal; 2] = [Mm(1.0), Mm(2.0)];

const POST: [Literal; 3] = [Mm(2.0), Mm(3.0), Mm(4.0)];

const BEAM: &str = "structure def Beam { param len : Int   minimize len }\n";

const RAIL_AND_POST: &str = "structure def Asm { let rail : Length = {rail}   \
     let post : Length = {post}   constraint rail >= 5mm   constraint post >= 2mm   {goal} }";

pub fn cases() -> Vec<Case> {
    vec![
        Case::new(
            "a maximize over an integer",
            "Asm",
            "structure def Asm { let n : Int = {n}   constraint n <= 3   {goal} }",
        )
        .unknown("Asm", "n", "Asm.n", &[Int(1), Int(2), Int(3), Int(4)])
        .goal("maximize n", &["n"], Maximize),
        Case::new("rail plus post: two parts, and post still minimised", "Asm", RAIL_AND_POST)
            .unknown("Asm", "rail", "Asm.rail", &RAIL)
            .unknown("Asm", "post", "Asm.post", &POST)
            .goal("minimize rail + post", &["rail", "post"], Minimize),
        Case::new("rail times post: one term ties both", "Asm", RAIL_AND_POST)
            .unknown("Asm", "rail", "Asm.rail", &RAIL)
            .unknown("Asm", "post", "Asm.post", &POST)
            .goal("minimize rail * post", &["rail * post"], Minimize),
        Case::new(
            "the user's objective before the used part's",
            "Asm",
            format!(
                "{BEAM}structure def Asm {{ let n : Int = {{n}}   sub b : Beam {{ len = n }}   \
                 constraint n >= 1   {{goal}} }}"
            ),
        )
        .unknown("Asm", "n", "Asm.n", &ONE_TO_THREE)
        .goal("maximize n", &["n"], Maximize),
        Case::new(
            "an earlier sum a millionth of a millimetre better decides alone",
            "Asm",
            format!(
                "{BEAM}structure def Asm {{ let n : Int = {{n}}   sub b : Beam {{ len = n }}   \
                 constraint n >= 1   {{goal}} }}"
            ),
        )
        .unknown("Asm", "n", "Asm.n", &ONE_TO_THREE)
        .goal(
            "maximize n * 0.000001mm",
            &["n * 0.000001mm"],
            Maximize,
        ),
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
            "an objective undetermined for a cause no unknown can affect",
            "Asm",
            "structure def Asm { param load : Int   let t : Int = {t}   constraint t >= 1   {goal} }",
        )
        .unknown("Asm", "t", "Asm.t", &ONE_TO_THREE)
        .goal("minimize t * load", &["t * load"], Minimize),
        Case::new(
            "an objective in a sub's braces ranks as its writer's",
            "Asm",
            format!(
                "{BEAM}structure def Asm {{ let n : Int = {{n}}   \
                 sub b : Beam {{ len = n   maximize len }}   constraint n >= 1 }}"
            ),
        )
        .unknown("Asm", "n", "Asm.n", &ONE_TO_THREE)
        .written_by("Asm.b", 1, "Asm"),
        Case::new(
            "two walls of one rank, their terms added under a shared limit",
            "Asm",
            "structure def Wall { param rho : Int   param t : Int   minimize t * rho }\n\
             structure def Asm { let a : Int = {a}   let b : Int = {b}   \
             sub wa : Wall { rho = 2   t = a }   sub wb : Wall { rho = 3   t = b }   \
             constraint a + b >= 14 }",
        )
        .unknown("Asm", "a", "Asm.a", &[Int(5), Int(7), Int(9)])
        .unknown("Asm", "b", "Asm.b", &[Int(5), Int(7), Int(9)]),
        Case::new(
            "an objective under a guard that is always false",
            "Asm",
            "structure def Pair { param x : Int   param y : Int   param on : Bool = false   \
             minimize x * y where on }\n\
             structure def Asm { let a : Int = {a}   let b : Int = {b}   sub p : Pair { x = a   y = b }   \
             constraint a >= 5   constraint b <= 1 }",
        )
        .unknown("Asm", "a", "Asm.a", &ONE_TO_THREE)
        .unknown("Asm", "b", "Asm.b", &ONE_TO_THREE)
        .objective_guard_fixed("Asm.p", 0),
    ]
}
