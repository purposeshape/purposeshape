//! How a group splits into parts by the links the instance crate's
//! `group_links` reads before the first trial (specification 1, "Link"
//! and "Part"; docs/prds/solve-on-the-core.md section 5.5 step 2), end to
//! end through a real host.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, DecisionAnswer, HostAnswer, ReasonAnswer};
use reify_ir::Value;

use super::test_answers::{blocked_by, decided, ints, member, mms, solve_of};
use crate::test_host::{answers, answers_geometry_row_emptied, mm, solves};

fn no_value_fits_word(answer: &HostAnswer) -> bool {
    matches!(
        answer,
        HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. }))
    )
}

/// `solve-nesting/absent-link-splits-unknowns-into-parts`: the only link
/// between `a` and `b` is absent, so they are two parts, and `a`'s having
/// no value takes nothing from `b`. With the link present, one part.
#[test]
fn an_absent_link_splits_a_group_into_parts() {
    let model = |link: &str| {
        format!(
            "structure def S {{ param link : Bool = {link}   let a : Length = auto   \
             let b : Length = auto   constraint a >= 5mm   constraint a <= 3mm   \
             constraint b == 7mm   constraint a + b <= 100mm where link }}\n"
        )
    };
    let lists = [("S.a", mms(&[2.0, 4.0, 6.0])), ("S.b", mms(&[6.0, 7.0]))];
    let split = answers(&model("false"), "S", &lists, &["S/solves.a", "S/solves.b"]);
    assert!(no_value_fits_word(&split[0]), "{:?}", split[0]);
    assert_eq!(split[1], decided(mm(7.0)));
    let tied = answers(&model("true"), "S", &lists, &["S/solves.a", "S/solves.b"]);
    assert!(no_value_fits_word(&tied[0]), "{:?}", tied[0]);
    assert!(no_value_fits_word(&tied[1]), "{:?}", tied[1]);
}

/// The parts of the solve `answer` is, each by its unknowns' typed steps.
fn parts_of(answer: &HostAnswer) -> Vec<Vec<Vec<PathStep>>> {
    solve_of(answer)
        .parts
        .iter()
        .map(|part| part.unknowns.clone())
        .collect()
}

/// Parts made of the owner's members `parts`, by name.
fn member_parts(parts: &[&[&str]]) -> Vec<Vec<Vec<PathStep>>> {
    parts
        .iter()
        .map(|part| part.iter().map(|name| vec![member(name)]).collect())
        .collect()
}

/// A model whose only link between `a`, which no listed value fits, and
/// `b` is the term of the owner's own objective `minimize a * b`, under
/// the guard `guard`; `members` adds members after `a`'s and `b`'s.
fn owner_objective_model(guard: &str, members: &str) -> String {
    format!(
        "structure def S {{ let a : Int = auto   let b : Int = auto   \
         constraint a >= 5   constraint b <= 1   {members}   minimize a * b where {guard} }}\n"
    )
}

/// Specification 1, "Link" ("A link that is absent is no link", ruled
/// 2026-12-10, and PROPOSED: absence is judged before the first trial): a
/// term of the owner's own objective under a guard no unknown can affect
/// is read before the first trial. False, it ties nothing, so `a`'s
/// having no value takes nothing from `b`; true, it ties them.
#[test]
fn an_objective_term_of_the_owner_whose_guard_is_false_ties_nothing() {
    let model = |on: &str| owner_objective_model("on", &format!("param on : Bool = {on}"));
    let lists = [("S.a", ints(&[1, 2, 3])), ("S.b", ints(&[1, 2, 3]))];
    let split = answers(&model("false"), "S", &lists, &["S/solves.a", "S/solves.b"]);
    assert!(no_value_fits_word(&split[0]), "{:?}", split[0]);
    assert_eq!(split[1], decided(Value::Int(1)));
    let solved = solves(&model("false"), "S", &lists, &["S.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a"], &["b"]]));
    let tied = answers(&model("true"), "S", &lists, &["S/solves.a", "S/solves.b"]);
    assert!(no_value_fits_word(&tied[0]), "{:?}", tied[0]);
    assert!(no_value_fits_word(&tied[1]), "{:?}", tied[1]);
    let solved = solves(&model("true"), "S", &lists, &["S.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
}

/// Specification 1, "Link" (PROPOSED: a link whose presence an unknown
/// can affect ties every unknown that can affect it or its guard): `c`
/// can affect the guard of `minimize a * b`, so the term is not read
/// before the first trial, and ties all three into one part.
#[test]
fn an_objective_guard_of_the_owner_an_unknown_can_affect_still_ties() {
    let model = owner_objective_model("c >= 2", "let c : Int = auto   constraint c <= 1");
    let lists = [
        ("S.a", ints(&[1, 2, 3])),
        ("S.b", ints(&[1, 2, 3])),
        ("S.c", ints(&[1, 2, 3])),
    ];
    let answered = answers(
        &model,
        "S",
        &lists,
        &["S/solves.a", "S/solves.b", "S/solves.c"],
    );
    for answer in &answered {
        assert!(no_value_fits_word(answer), "{answer:?}");
    }
    let solved = solves(&model, "S", &lists, &["S.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b", "c"]]));
}

/// Requirement 3, "as for a constraint": an objective's guard read before
/// the first trial that is undefined ties its terms, and one that fails
/// blocks the solve, naming the guard by its typed steps.
#[test]
fn an_objective_guard_of_the_owner_read_before_the_first_trial_ties_when_undetermined_and_blocks_when_failed()
 {
    let lists = [("S.a", ints(&[1, 2, 3])), ("S.b", ints(&[1, 2, 3]))];
    let undefined = owner_objective_model("on", "param on : Bool");
    let solved = solves(&undefined, "S", &lists, &["S.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let failing = owner_objective_model(
        "volume(blank) > 1mm * 1mm * 1mm",
        "let blank = box(10mm, 10mm, 10mm)",
    );
    let answered =
        answers_geometry_row_emptied(&failing, "S", &lists, &["S/solves.a", "S/solves.b"]);
    let blocked = blocked_by(vec![PathStep::Guard(0)], Vec::new());
    assert_eq!(answered, vec![blocked.clone(), blocked]);
}

/// The task's counterexample, a sub's objective under `guard`: `Pair`'s
/// `minimize x * y where on`, its `on` declared `on`, fed `x = a` and
/// `y = b` by `Asm`, which writes `written` in its braces too; `members`
/// adds members to `Asm` after `a`'s and `b`'s. `a` has no listed value
/// that fits.
fn sub_objective_model(on: &str, written: &str, members: &str) -> String {
    format!(
        "structure def Pair {{ param x : Int   param y : Int   {on}   \
         minimize x * y where on }}\n\
         structure def Asm {{ let a : Int = auto   let b : Int = auto   {members}   \
         sub p : Pair {{ x = a   y = b   {written} }}   constraint a >= 5   constraint b <= 1 }}\n"
    )
}

/// Specification 1, "Link" ("A link that is absent is no link", ruled
/// 2026-12-10, and PROPOSED: absence is judged before the first trial),
/// for a term inside a sub (`solve-answers-true`'s "an objective under a
/// guard that is always false"): the only thing inside `p` that ties `x`
/// and `y` is the term, whose guard no unknown can affect. False, it ties
/// nothing, so `a`'s having no value takes nothing from `b`; true, it ties
/// them.
#[test]
fn an_objective_term_in_a_sub_whose_guard_is_false_ties_nothing() {
    let model = |on: &str| sub_objective_model(&format!("param on : Bool = {on}"), "", "");
    let lists = [("Asm.a", ints(&[1, 2, 3])), ("Asm.b", ints(&[1, 2, 3]))];
    let asked = ["Asm/solves.a", "Asm/solves.b"];
    let split = answers(&model("false"), "Asm", &lists, &asked);
    assert!(no_value_fits_word(&split[0]), "{:?}", split[0]);
    assert_eq!(split[1], decided(Value::Int(1)));
    let solved = solves(&model("false"), "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a"], &["b"]]));
    let tied = answers(&model("true"), "Asm", &lists, &asked);
    assert!(no_value_fits_word(&tied[0]), "{:?}", tied[0]);
    assert!(no_value_fits_word(&tied[1]), "{:?}", tied[1]);
    let solved = solves(&model("true"), "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
}

/// The same term under a guard the owner writes `false` in `p`'s braces:
/// what can affect the guard names `p`'s input `on`, which neither `a`
/// nor `b` moves, so the guard is still read before the first trial, and
/// the term ties nothing.
#[test]
fn an_objective_term_in_a_sub_whose_guard_its_owner_writes_false_ties_nothing() {
    let model = sub_objective_model("param on : Bool", "on = false", "");
    let lists = [("Asm.a", ints(&[1, 2, 3])), ("Asm.b", ints(&[1, 2, 3]))];
    let split = answers(&model, "Asm", &lists, &["Asm/solves.a", "Asm/solves.b"]);
    assert!(no_value_fits_word(&split[0]), "{:?}", split[0]);
    assert_eq!(split[1], decided(Value::Int(1)));
    let solved = solves(&model, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a"], &["b"]]));
}

/// Specification 1, "Link" (PROPOSED: a link whose presence an unknown
/// can affect ties every unknown that can affect it or its guard): `c`
/// writes the guard of `Pair`'s term, so the term ties all three.
#[test]
fn an_objective_guard_in_a_sub_an_unknown_can_affect_still_ties() {
    let model = sub_objective_model(
        "param on : Bool",
        "on = c >= 2",
        "let c : Int = auto   constraint c <= 1",
    );
    let lists = [
        ("Asm.a", ints(&[1, 2, 3])),
        ("Asm.b", ints(&[1, 2, 3])),
        ("Asm.c", ints(&[1, 2, 3])),
    ];
    let solved = solves(&model, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b", "c"]]));
}

/// Specification 1, "Link": `Pair`'s objective guard reads `Pair`'s own
/// unknown `k`, whose solve reads `x`, which `a` feeds. Reading that guard
/// before the first trial would read the outer solve itself, a cycle, so
/// the term is not read, and it ties `a` and `b`.
#[test]
fn an_objective_guard_in_a_sub_reading_its_own_unknown_still_ties() {
    // Written out: `sub_objective_model` fixes the guard to `where on`.
    let model = "structure def Pair { param x : Int   param y : Int   let k : Int = auto   \
         constraint k >= x   constraint k <= 3   minimize x * y where k >= 2 }\n\
         structure def Asm { let a : Int = auto   let b : Int = auto   \
         sub p : Pair { x = a   y = b }   constraint a >= 5   constraint b <= 1 }\n";
    let lists = [
        ("Asm.a", ints(&[1, 2, 3])),
        ("Asm.b", ints(&[1, 2, 3])),
        ("Asm.p.k", ints(&[1, 2, 3])),
    ];
    let answered = answers(model, "Asm", &lists, &["Asm/solves.a", "Asm/solves.b"]);
    for answer in &answered {
        assert_ne!(*answer, HostAnswer::Failed(AnswerFailure::Cycle));
        assert!(no_value_fits_word(answer), "{answer:?}");
    }
    let solved = solves(model, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
}

/// Requirement 3, "as for a constraint", inside a sub: a guard of the
/// sub's objective read before the first trial that is undefined ties its
/// terms, and one that fails blocks the solve, naming the sub's guard
/// cell by its typed steps.
#[test]
fn an_objective_guard_in_a_sub_read_before_the_first_trial_ties_when_undetermined_and_blocks_when_failed()
 {
    let lists = [("Asm.a", ints(&[1, 2, 3])), ("Asm.b", ints(&[1, 2, 3]))];
    let undefined = sub_objective_model("param on : Bool", "", "");
    let solved = solves(&undefined, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let failing = sub_objective_model(
        "param on : Bool",
        "on = volume(self.blank) > 1mm * 1mm * 1mm",
        "let blank = box(10mm, 10mm, 10mm)",
    );
    let answered =
        answers_geometry_row_emptied(&failing, "Asm", &lists, &["Asm/solves.a", "Asm/solves.b"]);
    let blocked = blocked_by(vec![member("p"), PathStep::Guard(0)], Vec::new());
    assert_eq!(answered, vec![blocked.clone(), blocked]);
}

/// What a sub's expansion into the links inside it must not split: two
/// unknowns fed into one sub stay one part where the sub's own solve ties
/// its inputs (`Inner`'s `k` reads both), or where an instance below the
/// sub reads both (`Pair2`'s `q`), whatever counts for each one alone.
#[test]
fn a_sub_still_ties_what_its_inner_solve_or_an_instance_below_it_ties() {
    let inner = "structure def Inner { param x : Int   param y : Int   let k : Int = auto   \
         constraint k >= x   constraint k >= y   constraint k <= 2 }\n\
         structure def Asm { let a : Int = auto   let b : Int = auto   \
         sub i : Inner { x = a   y = b } }\n";
    let lists = [
        ("Asm.a", ints(&[1, 2])),
        ("Asm.b", ints(&[1, 2])),
        ("Asm.i.k", ints(&[1, 2, 3])),
    ];
    let solved = solves(inner, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
    let below = "structure def Q { param u : Int   param v : Int   constraint u + v <= 3 }\n\
         structure def Pair2 { param x : Int   param y : Int   sub q : Q { u = x   v = y } }\n\
         structure def Asm { let a : Int = auto   let b : Int = auto   \
         sub p : Pair2 { x = a   y = b }   constraint a == 1   constraint b >= 2 }\n";
    let lists = [("Asm.a", ints(&[1, 2, 3])), ("Asm.b", ints(&[1, 2, 3]))];
    let solved = solves(below, "Asm", &lists, &["Asm.a"]);
    assert_eq!(parts_of(&solved[0]), member_parts(&[&["a", "b"]]));
}
