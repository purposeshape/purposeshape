//! The reference end to end through a real host
//! (docs/prds/solve-on-the-core.md sections 5.5 and 5.6): each model's
//! answers asked in both orders on fresh debug hosts.

use reify_core::{InstancePath, PathName, PathStep};
use reify_eval_core::{Hash128, Input};
use reify_eval_instances::{
    AnswerFailure, BestPointAnswer, Class, DecisionAnswer, Edge, HostAnswer, ObjectiveLine,
    PartRanksAnswer, RankDid, RankRecord, ReasonAnswer, Registration, Settings, SettledBy, Side,
    SnapshotInputs, SolveAnswer, SolveFailure, StoppedBy, TrialStateAnswer, TrialVerdictAnswer,
    UnbuiltSolve, Writer,
};
use reify_eval_source::Sense;
use reify_ir::Value;

use crate::search::{Proposals, Search};
use crate::setting_inputs::{ReadSettings, input_key};
use crate::setting_value::SettingValue;
use crate::settings::Setting;
use crate::test_host::{
    answers, answers_beside, answers_geometry_row_emptied, answers_registered,
    answers_with_settings, at_places_in_order, mm, solves,
};

/// `value`, decided where fit and the `==` comparison left it one value.
fn decided(value: Value) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::Decided {
        value,
        notes: Vec::new(),
        settled_by: SettledBy::Pinned,
    })
}

fn not_decided(reason: ReasonAnswer) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::NotDecided(reason))
}

fn not_built_yet(kind: UnbuiltSolve) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { kind }))
}

fn mms(values: &[f64]) -> Vec<Value> {
    values.iter().copied().map(mm).collect()
}

/// `values` as integers.
fn ints(values: &[i64]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}

/// The verdict of the owner's constraint `k` at a trial, in `state`.
fn verdict_of(k: u64, state: TrialStateAnswer) -> TrialVerdictAnswer {
    TrialVerdictAnswer {
        constraint: vec![PathStep::Constraint(k)],
        state,
    }
}

/// The verdict of constraint `k` of the owner's instance `sub`, at a
/// trial, in `state`.
fn verdict_below(sub: &str, k: u64, state: TrialStateAnswer) -> TrialVerdictAnswer {
    TrialVerdictAnswer {
        constraint: vec![member(sub), PathStep::Constraint(k)],
        state,
    }
}

/// The best point holding the owner's member `unknown` at `value`, its
/// trial showing `verdicts`.
fn best_at(unknown: &str, value: Value, verdicts: Vec<TrialVerdictAnswer>) -> BestPointAnswer {
    BestPointAnswer {
        values: vec![(vec![member(unknown)], value)],
        verdicts,
    }
}

/// `Host::solve` reads the solve of the group holding an unknown through
/// its instance's planning node (leaf ζ #11842): each unknown of the group
/// with its decision, and each part with its unknowns and its ranks, none
/// for a part that uses no objective. `x` and `y` are one group and one
/// part; `z`, which nothing ties to them, is a group of its own.
#[test]
fn the_host_answers_the_solve_of_the_group_holding_an_unknown() {
    let answered = solves(
        "structure def A { let x : Length = auto   let y : Length = auto   \
         let z : Length = auto   constraint x + y == 25mm   constraint x == 20mm   \
         constraint z == 7mm }",
        "A",
        &[
            ("A.x", mms(&[10.0, 20.0])),
            ("A.y", mms(&[5.0, 15.0])),
            ("A.z", mms(&[7.0, 8.0])),
        ],
        &["A.x", "A.y", "A.z"],
    );
    let member = |name: &str| vec![PathStep::Member(PathName::new(name).expect("a name"))];
    let decided = |value: f64| DecisionAnswer::Decided {
        value: mm(value),
        notes: Vec::new(),
        settled_by: SettledBy::Pinned,
    };
    let xy = HostAnswer::Solve(SolveAnswer {
        decisions: vec![(member("x"), decided(20.0)), (member("y"), decided(5.0))],
        parts: vec![PartRanksAnswer {
            unknowns: vec![member("x"), member("y")],
            ranks: Vec::new(),
        }],
    });
    let z = HostAnswer::Solve(SolveAnswer {
        decisions: vec![(member("z"), decided(7.0))],
        parts: vec![PartRanksAnswer {
            unknowns: vec![member("z")],
            ranks: Vec::new(),
        }],
    });
    assert_eq!(answered, vec![xy.clone(), xy, z]);
}

#[test]
fn an_eq_decides_the_listed_value_that_meets_it() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x == 20mm }",
        "A",
        &[("A.x", mms(&[10.0, 20.0]))],
        &["A/solves.x", "A.x"],
    );
    assert_eq!(
        answered,
        vec![decided(mm(20.0)), HostAnswer::Value(mm(20.0))]
    );
}

/// `solve-that-finds-nothing`'s shape (PRD 5.8, leaf η #11843): 2 mm is
/// turned down by `x >= 5mm` alone, 4 mm by both, 6 mm by `x <= 3mm`
/// alone, so the best points are 2 mm and 6 mm, and "no value fits" names
/// each constraint that turned one down, with its verdict at that trial.
#[test]
fn no_listed_value_fits_names_each_constraint_that_turned_one_down() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 5mm   constraint x <= 3mm }",
        "A",
        &[("A.x", mms(&[2.0, 4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoValueFits {
            turned_down: vec![
                verdict_of(0, TrialStateAnswer::Violated),
                verdict_of(1, TrialStateAnswer::Violated),
            ],
            inner: None,
        })]
    );
}

/// `constraint-violated-at-every-value-still-counts`'s `Asm` (PRD 5.8,
/// leaf η #11843): 10 mm is turned down by `x == 20mm` and `x - x >= 1mm`,
/// 20 mm by `x - x >= 1mm` alone, so 20 mm is the best point and "no value
/// fits" names only `x - x >= 1mm`, violated at its trial.
#[test]
fn no_value_fits_names_only_the_constraints_that_turned_a_best_point_down() {
    let answered = answers(
        "structure def Asm { let x : Length = auto   constraint x == 20mm   \
         constraint x - x >= 1mm }",
        "Asm",
        &[("Asm.x", mms(&[10.0, 20.0]))],
        &["Asm/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoValueFits {
            turned_down: vec![verdict_of(1, TrialStateAnswer::Violated)],
            inner: None,
        })]
    );
}

#[test]
fn a_discrete_unknown_two_best_values_fit_is_not_unique() {
    let answered = answers(
        "structure def A { let n : Int = auto   constraint n >= 1   constraint n <= 3 }",
        "A",
        &[("A.n", vec![Value::Int(1), Value::Int(2), Value::Int(3)])],
        &["A/solves.n"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NotUnique {
            shown: Box::new([Value::Int(1), Value::Int(2)]),
        })]
    );
}

/// Fitting listed lengths that no `==` separates and no objective reads
/// are the default's to choose (specification 2.2, "Third"): the midpoint
/// of the stretch the reference halves to, 3 mm to 9 mm, settled by the
/// default with its stretch.
#[test]
fn a_real_unknown_several_listed_values_fit_is_the_defaults_to_choose() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm }",
        "A",
        &[("A.x", mms(&[2.0, 4.0, 6.0, 10.0]))],
        &["A/solves.x"],
    );
    assert_default(&answered[0], mm(6.0), (mm(3.0), mm(9.0)));
}

/// A written objective over a listed unknown is no longer "not built yet":
/// `minimize x` decides the smallest fitting value, settled by the
/// objective at rank 0.
#[test]
fn a_part_with_an_objective_is_decided_by_it() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   minimize x }",
        "A",
        &[("A.x", mms(&[4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![by_objective(
            mm(4.0),
            0,
            vec![line(&[], "minimize x", Sense::Minimize)]
        )]
    );
}

/// An unknown with no listed candidates names the search that would derive
/// them: the real one (#11848), the discrete one (#11847).
#[test]
fn an_unknown_with_no_candidates_names_the_search_that_would_derive_them() {
    let real = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm }",
        "A",
        &[],
        &["A/solves.x"],
    );
    assert_eq!(real, vec![not_built_yet(UnbuiltSolve::RealSearch)]);
    let discrete = answers(
        "structure def A { let n : Int = auto   constraint n >= 3 }",
        "A",
        &[],
        &["A/solves.n"],
    );
    assert_eq!(discrete, vec![not_built_yet(UnbuiltSolve::DiscreteSearch)]);
}

/// An unknown under a guard that does not hold is left out: its solve
/// gives it no decision, so its decision node is absent.
#[test]
fn an_unknown_under_a_false_guard_has_no_decision() {
    let answered = answers(
        "structure def A { param on : Bool = false   let x : Length = auto where on   \
         constraint x == 20mm where on   let y : Length = auto   constraint y == 2mm }",
        "A",
        &[("A.x", mms(&[20.0])), ("A.y", mms(&[2.0]))],
        &["A/solves.x", "A/solves.y"],
    );
    assert_eq!(answered, vec![HostAnswer::Absent, decided(mm(2.0))]);
}

/// An unknown under a guard that reads a root parameter with no value has
/// no decision, with that guard and its class (spec 2.3, "One more case").
#[test]
fn an_unknown_under_an_undefined_guard_is_presence_undetermined_naming_it() {
    let answered = answers(
        "structure def A { param on : Bool   let x : Length = auto where on   \
         constraint x == 20mm where on }",
        "A",
        &[("A.x", mms(&[20.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::PresenceUndetermined {
            guard: vec![PathStep::Guard(0)],
            class: Class::Partial,
            cause: vec![vec![member("on")]],
        })]
    );
}

/// Leaf η (#11843): `unknowns/undetermined-presence-in-solve-left-open`'s
/// `Asm/auto[b.len]`, under `where use_b` with `use_b` a root's parameter
/// with no value, has no decision: presence undetermined, with its guard
/// and where the guard's cause starts, `use_b`, as the reads before the
/// first trial found it.
#[test]
fn an_unknown_left_presence_undetermined_carries_where_its_guard_s_cause_starts() {
    let source = "structure def Beam { param len : Length   constraint len == 7mm }\n\
                  structure def Asm { param use_b : Bool   let x : Length = auto   \
                  constraint x == 20mm   sub b : Beam where use_b { len = auto }   \
                  constraint self.b.len == x / 2 where use_b }\n";
    let answered = answers(
        source,
        "Asm",
        &[("Asm.x", mms(&[14.0, 20.0]))],
        &[&decision_at("Asm/auto[b.len]"), "Asm/solves.x"],
    );
    let [presence, x] = answered.as_slice() else {
        unreachable!("two answers")
    };
    let HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::PresenceUndetermined {
        guard,
        class,
        cause,
    })) = presence
    else {
        panic!("presence undetermined, not {presence:?}")
    };
    assert!(matches!(guard[..], [PathStep::Guard(_)]), "{guard:?}");
    assert_eq!(*class, Class::Partial);
    assert_eq!(cause, &[vec![member("use_b")]]);
    assert_eq!(x, &decided(mm(20.0)));
}

// What is read before the first trial (D6, specification Part 5 point
// 11), and parts (specification 1, "Part"; Part 5 point 2).

/// The solve blocked at `by`, naming `constraints` as the counting
/// constraints whose failure started there (esc-11843-1).
fn blocked_by(by: Vec<PathStep>, constraints: Vec<Vec<PathStep>>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
        by,
        constraints,
    }))
}

fn member(name: &str) -> PathStep {
    PathStep::Member(reify_core::PathName::new(name).expect("an identifier"))
}

fn no_value_fits_word(answer: &HostAnswer) -> bool {
    matches!(
        answer,
        HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. }))
    )
}

/// D6 (specification Part 5 point 11): a group is given what its own
/// constraints read. `note`, which only `y`'s group reads, is given
/// `self.b.x`, which reads `x`'s solve: given per instance, `x`'s solve
/// would read itself, a cycle.
#[test]
fn a_group_is_given_only_what_its_own_constraints_read() {
    let answered = answers(
        "structure def Plate { param note : Length = 0mm   pub let x : Length = auto   \
         constraint x == 3mm   let y : Length = auto   constraint y >= note   \
         constraint y <= 9mm }\n\
         structure def Asm { sub b : Plate { note = self.b.x } }\n",
        "Asm",
        &[("Asm.b.x", mms(&[2.0, 3.0])), ("Asm.b.y", mms(&[2.0, 5.0]))],
        &["Asm.b/solves.x", "Asm.b/solves.y", "Asm.b.x", "Asm.b.y"],
    );
    assert_eq!(
        answered,
        vec![
            decided(mm(3.0)),
            decided(mm(5.0)),
            HostAnswer::Value(mm(3.0)),
            HostAnswer::Value(mm(5.0)),
        ]
    );
}

/// A given argument whose cell fails blocks the solve, naming it by its
/// typed steps below the solve's instance.
#[test]
fn a_given_argument_that_fails_blocks_the_solve_naming_it() {
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let answered = answers_geometry_row_emptied(
        "structure def Beam { param len : Length   let k : Length = auto   constraint k >= len }\n\
         structure def Asm { let blank = box(10mm, 10mm, 10mm)   \
         sub a : Beam { len = volume(self.blank) / 1mm / 1mm } }\n",
        "Asm",
        &[("Asm.a.k", mms(&[5.0]))],
        &["Asm.a.k"],
    );
    // Read before the first trial: no constraint's failure blocked it.
    assert_eq!(answered, vec![blocked_by(vec![member("len")], Vec::new())]);
}

/// `solve-braces/writer-flange-read-by-braces-constraint-is-cycle`: the
/// braces constraint reads `f`, which reads the solved `shaft_d`.
#[test]
fn a_braces_constraint_reading_a_cell_that_reads_the_unknown_is_a_cycle() {
    let answered = answers(
        "structure def Flange { param d : Length   constraint d >= 5mm }\n\
         structure def Motor { param shaft_d : Length = auto   constraint shaft_d >= 4mm   \
         constraint shaft_d <= 4mm   param mount : Flange }\n\
         structure def Rig { let f = Flange(d: self.m.shaft_d)   \
         sub m : Motor { mount = f   constraint f.d >= 5mm } }\n",
        "Rig",
        &[("Rig.m.shaft_d", mms(&[4.0]))],
        &["Rig.m.shaft_d", "Rig.f"],
    );
    let cycle = HostAnswer::Failed(AnswerFailure::Cycle);
    assert_eq!(answered, vec![cycle.clone(), cycle]);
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

/// `solve-answers/candidate-that-makes-the-gap-is-turned-down` and
/// `solve-answers/gap-cause-followed-through-let`: a candidate whose trial
/// leaves a constraint undetermined for a cause it can affect is turned
/// down; one whose gap starts at a cause it cannot affect is left out.
#[test]
fn a_gap_the_part_can_affect_turns_down_and_one_it_cannot_is_left_out() {
    const MAKES_GAP: &str = "structure def Vent { param area : Length = 2mm }\n\
        structure def M { param n : Int = auto   sub vents : List<Vent>   \
        constraint n >= 1   constraint n <= 3   constraint vents[2].area >= 1mm   \
        constraint vents.count == n }\n\
        structure def S { param n : Int = auto   constraint n >= 1   constraint n <= 3   \
        constraint 6 / (n - 2) >= 3 }\n";
    const THROUGH_LET: &str = "structure def Vent { param w : Length = 2mm }\n\
        structure def LetForm { param p : Length   param n : Int = auto   sub xs : List<Vent>   \
        constraint n >= 1   constraint n <= 4   constraint xs.count == n   \
        let y = xs[3].w + p   constraint y > 0mm }\n\
        structure def InlineForm { param p : Length   param n : Int = auto   \
        sub xs : List<Vent>   constraint n >= 1   constraint n <= 4   \
        constraint xs.count == n   constraint xs[3].w + p > 0mm }\n\
        structure def BracketLet { param load : Force   param t : Length = auto   \
        constraint t == 5mm   let stress = load / (t * 20mm)   constraint stress <= 200MPa }\n\
        structure def BracketInline { param load : Force   param t : Length = auto   \
        constraint t == 5mm   constraint load / (t * 20mm) <= 200MPa }\n";
    let ints = |values: &[i64]| values.iter().copied().map(Value::Int).collect::<Vec<_>>();
    for (source, root, unknown, list, expected) in [
        (MAKES_GAP, "M", "n", ints(&[1, 2, 3]), Value::Int(3)),
        (MAKES_GAP, "S", "n", ints(&[1, 2, 3]), Value::Int(3)),
        (
            THROUGH_LET,
            "LetForm",
            "n",
            ints(&[1, 2, 3, 4]),
            Value::Int(4),
        ),
        (
            THROUGH_LET,
            "InlineForm",
            "n",
            ints(&[1, 2, 3, 4]),
            Value::Int(4),
        ),
        (THROUGH_LET, "BracketLet", "t", mms(&[4.0, 5.0]), mm(5.0)),
        (THROUGH_LET, "BracketInline", "t", mms(&[4.0, 5.0]), mm(5.0)),
    ] {
        let at = format!("{root}.{unknown}");
        let asked = format!("{root}/solves.{unknown}");
        let answered = answers(source, root, &[(at.as_str(), list)], &[asked.as_str()]);
        assert_eq!(answered, vec![decided(expected)], "{root}");
    }
}

/// D10 (`solve-left-out/counting-constraint-that-fails-blocks-the-solve`):
/// a counting constraint that fails for a cause no unknown of the part can
/// affect blocks the solve, naming where the failure starts.
#[test]
fn a_counting_constraint_failing_for_a_cause_the_part_cannot_affect_blocks_the_solve() {
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let answered = answers_geometry_row_emptied(
        "structure def S { param x : Length = auto   let blank = box(10mm, 10mm, 10mm)   \
         constraint x >= 3mm   constraint x <= 9mm   \
         constraint x * 100mm * 1mm <= volume(blank) }\n",
        "S",
        &[("S.x", mms(&[4.0, 6.0]))],
        &["S.x"],
    );
    // The third constraint's failure blocked it, and it is named; the two
    // bounds read only `x`.
    assert_eq!(
        answered,
        vec![blocked_by(
            vec![member("blank")],
            vec![vec![PathStep::Constraint(2)]]
        )]
    );
}

/// Specification 2.1: a counting constraint that fails where the part can
/// affect where the failure starts turns the candidate down, a fault the
/// candidate causes; D10 blocks the solve only where it cannot. The last
/// constraint, present only for x above 5 mm, reads `volume(blank)`. With
/// `blank` fed by `x`, 6 mm's trial fails at `blank`, which `x` affects:
/// 6 mm is turned down and 4 mm decided. With `blank` fed by constants
/// alone, the same trial blocks the solve, naming `blank`.
#[test]
fn a_counting_constraint_failing_for_a_cause_the_candidate_affects_turns_it_down() {
    let model = |blank: &str| {
        format!(
            "structure def S {{ param x : Length = auto   let blank = {blank}   \
             constraint x >= 3mm   constraint x <= 9mm   \
             constraint x * 100mm * 1mm <= volume(blank) where x > 5mm }}\n"
        )
    };
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let listed = [("S.x", mms(&[4.0, 6.0]))];
    let caused = answers_geometry_row_emptied(
        &model("box(x, 10mm, 10mm)"),
        "S",
        &listed,
        &["S/solves.x", "S.x"],
    );
    assert_eq!(caused, vec![decided(mm(4.0)), HostAnswer::Value(mm(4.0))]);
    let outside = answers_geometry_row_emptied(
        &model("box(10mm, 10mm, 10mm)"),
        "S",
        &listed,
        &["S/solves.x"],
    );
    assert_eq!(
        outside,
        vec![blocked_by(
            vec![member("blank")],
            vec![vec![PathStep::Constraint(2)]]
        )]
    );
}

/// A guarded sub whose own constraint counts for no unknown.
const CHILD: &str = "structure def Child { param len : Length = 1mm   constraint len >= 0mm }\n";

// Reproduces followup:11840:esc-11840-2-deferred-suggestions (spec 2.1, D10).
/// A structure read of undetermined presence is judged as a verdict is: by
/// where its gap starts, not by whether the read depended on the trial.
/// `s`'s guard reads `n`, but its gap starts at `g`, a root parameter with
/// no value that `n` cannot affect, so `s` is left out and n = 2 decided.
/// Where the guard's gap starts at what `n` affects (6 / (n - 2) at
/// n = 2), that candidate is turned down and n = 3 decided.
#[test]
fn a_structure_read_of_undetermined_presence_turns_down_only_where_the_part_can_affect_its_gap() {
    let left_out = answers(
        &format!(
            "{CHILD}structure def Top {{ param g : Length   let n : Int = auto   \
             constraint n >= 2   sub s : Child where n * 1mm > g }}\n"
        ),
        "Top",
        &[("Top.n", ints(&[1, 2]))],
        &["Top/solves.n"],
    );
    assert_eq!(left_out, vec![decided(Value::Int(2))]);
    let turned_down = answers(
        &format!(
            "{CHILD}structure def Top {{ let n : Int = auto   constraint n >= 2   \
             sub s : Child where 6 / (n - 2) >= 3 }}\n"
        ),
        "Top",
        &[("Top.n", ints(&[2, 3]))],
        &["Top/solves.n"],
    );
    assert_eq!(turned_down, vec![decided(Value::Int(3))]);
}

/// The counted-collection twin of the test above: `xs`'s count reads `n`,
/// but is `n + g`, `g` a root parameter with no value, so the elements
/// read's gap starts at `g`, which `n` cannot affect. `xs` is left out
/// and n = 2 decided.
#[test]
fn an_elements_read_whose_count_the_part_cannot_affect_leaves_the_collection_out() {
    let answered = answers(
        "structure def Vent { param w : Int = 2 }\nstructure def Top { param g : Int   \
         let n : Int = auto   constraint n >= 2   sub xs : List<Vent>   \
         constraint xs.count == n + g }\n",
        "Top",
        &[("Top.n", ints(&[1, 2]))],
        &["Top/solves.n"],
    );
    assert_eq!(answered, vec![decided(Value::Int(2))]);
}

// Reproduces followup:11840:esc-11840-2-deferred-suggestions (spec 2.1, D10).
/// A structure read that fails for a cause the part cannot affect blocks
/// the solve (D10), naming where the failure starts: `s`'s guard reads `n`
/// and `volume(blank)`, and fails at `blank`, built from constants. Its
/// counterpart, a structure read failing where the part does affect it, is
/// `a_candidate_whose_trial_runs_into_the_depth_limit_is_turned_down`.
#[test]
fn a_structure_read_failing_for_a_cause_the_part_cannot_affect_blocks_the_solve() {
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let answered = answers_geometry_row_emptied(
        &format!(
            "{CHILD}structure def Top {{ let blank = box(10mm, 10mm, 10mm)   \
             let n : Int = auto   constraint n >= 2   \
             sub s : Child where n * 1mm * 1mm * 1mm > volume(blank) }}\n"
        ),
        "Top",
        &[("Top.n", ints(&[1, 2]))],
        &["Top/solves.n"],
    );
    // A structure read names no constraint.
    assert_eq!(
        answered,
        vec![blocked_by(vec![member("blank")], Vec::new())]
    );
}

/// D10 does not depend on the order the constraints are written in: with
/// a candidate (1 mm) that an earlier constraint turns down, the
/// constraint failing for a cause the part cannot affect is still read,
/// and blocks the solve whether it is written first or last.
#[test]
fn a_blocking_failure_read_after_a_violation_still_blocks_in_either_order() {
    let blocking = "constraint x * 100mm * 1mm <= volume(blank)";
    let bounds = "constraint x >= 3mm   constraint x <= 9mm";
    // The blocking constraint is named by its place as written.
    for (body, written_at) in [
        (format!("{bounds}   {blocking}"), 2),
        (format!("{blocking}   {bounds}"), 0),
    ] {
        let source = format!(
            "structure def S {{ param x : Length = auto   let blank = box(10mm, 10mm, 10mm)   \
             {body} }}\n"
        );
        // `blank` fails: the geometry member row is emptied in this test's
        // own setup (geometry-on-the-core 5.1, D26).
        let answered =
            answers_geometry_row_emptied(&source, "S", &[("S.x", mms(&[1.0]))], &["S.x"]);
        assert_eq!(
            answered,
            vec![blocked_by(
                vec![member("blank")],
                vec![vec![PathStep::Constraint(written_at)]]
            )],
            "constraints written as: {body}"
        );
    }
}

/// D10 outranks a part's answer whatever order the parts come in: `a` and
/// `b` are split by an absent link; `a`'s two listed lengths both fit, a
/// real tie the default would choose between (#11842), and `b`'s
/// counting constraint fails for a cause no unknown can affect. Every
/// part's trials run before any part is answered, so the solve is blocked
/// whether `a` or `b` is written first.
#[test]
fn a_block_in_one_part_outranks_a_real_tie_in_another_whichever_is_written_first() {
    let a = "let a : Length = auto";
    let b = "let b : Length = auto";
    for unknowns in [format!("{a}   {b}"), format!("{b}   {a}")] {
        let source = format!(
            "structure def S {{ param link : Bool = false   {unknowns}   \
             let blank = box(10mm, 10mm, 10mm)   constraint a >= 3mm   constraint a <= 9mm   \
             constraint b * 100mm * 1mm <= volume(blank)   \
             constraint a + b <= 100mm where link }}\n"
        );
        // `blank` fails: the geometry member row is emptied in this test's
        // own setup (geometry-on-the-core 5.1, D26).
        let answered = answers_geometry_row_emptied(
            &source,
            "S",
            &[("S.a", mms(&[4.0, 6.0])), ("S.b", mms(&[4.0]))],
            &["S/solves.a", "S/solves.b"],
        );
        let blocked = blocked_by(vec![member("blank")], vec![vec![PathStep::Constraint(2)]]);
        assert_eq!(
            answered,
            vec![blocked.clone(), blocked],
            "unknowns written as: {unknowns}"
        );
    }
}

// The last trial (PRD 5.5 step 6) and C4 (specification Part 3).

const NESTED: &str = "structure def Beam { param len : Length   pub let k : Length = auto   \
    constraint k == 100mm - len / 2 }\n\
    structure def Asm { let u : Length = auto   constraint u >= 10mm   \
    sub a : Beam { len = u }   constraint self.a.k <= 95mm }\n";

/// C4: the inner solve, with no candidates for `k`, answers its own
/// failure under every outer trial; each trial shows nothing, so `u`
/// answers that failure, not "no value fits".
#[test]
fn an_inner_solve_s_own_failure_under_every_trial_is_the_outer_answer() {
    let answered = answers(
        NESTED,
        "Asm",
        &[("Asm.u", mms(&[10.0, 20.0]))],
        &["Asm/solves.u"],
    );
    assert_eq!(answered, vec![not_built_yet(UnbuiltSolve::RealSearch)]);
}

// Reproduces review:11840:54e61e4a719e (spec Part 3, C4).
/// C4: u = 10 mm fits with nothing reading `k` (the guarded block is
/// absent); u = 20 mm's trial shows nothing, the inner solve answering its
/// own "not built yet" for lack of candidates for `k`. That candidate's
/// closeness is unknown, so the outer solve may not count it as not
/// fitting: `u` answers the inner failure, not `decided 10 mm`.
#[test]
fn an_inner_solve_s_own_failure_under_one_trial_is_the_outer_answer_though_another_fits() {
    let answered = answers(
        "structure def Beam { param len : Length   \
         where len > 15mm { pub let k : Length = auto   constraint k == 100mm - len / 2 } }\n\
         structure def Asm { let u : Length = auto   constraint u >= 10mm   \
         sub a : Beam { len = u }   \
         where u > 15mm { constraint self.a.k <= 95mm } }\n",
        "Asm",
        &[("Asm.u", mms(&[10.0, 20.0]))],
        &["Asm/solves.u"],
    );
    assert_eq!(answered, vec![not_built_yet(UnbuiltSolve::RealSearch)]);
}

// Reproduces followup:11840:esc-11840-2-deferred-suggestions (spec Part 3 C4, D10).
/// C4 with an inner block: under each outer trial, the inner solve of `k`
/// is blocked by `a.blank`, which fails for a cause no unknown can affect.
/// The outer solve, re-answering that failure under C4, names it below
/// `Asm`, as `a.blank`, never as `blank`, a member `Asm` does not have.
#[test]
fn an_inner_solve_s_blocked_failure_is_named_below_the_outer_solve_s_instance() {
    // `blank` fails: the geometry member row is emptied in this test's own
    // setup (geometry-on-the-core 5.1, D26).
    let answered = answers_geometry_row_emptied(
        "structure def Beam { param len : Length   let blank = box(10mm, 10mm, 10mm)   \
         pub let k : Length = auto   constraint k * len * 1mm <= volume(blank) }\n\
         structure def Asm { let u : Length = auto   constraint u >= 10mm   \
         sub a : Beam { len = u }   constraint self.a.k <= 95mm }\n",
        "Asm",
        &[("Asm.u", mms(&[10.0, 20.0])), ("Asm.a.k", mms(&[90.0]))],
        &["Asm/solves.u"],
    );
    // The inner solve's constraint that blocked it, named below `Asm` too.
    assert_eq!(
        answered,
        vec![blocked_by(
            vec![member("a"), member("blank")],
            vec![vec![member("a"), PathStep::Constraint(0)]]
        )]
    );
}

/// The check's "two different nothings" (tests/solve_answers, families
/// `shows_nothing`), `auto` written for `u` and `k`: an inner `k` pinned
/// at 2 mm, unbounded above where `p` is 1, so its solve finds none there;
/// and an inner `j`, present where `p` is 2, which nothing lists, so its
/// solve answers "not built yet" for the discrete search.
const TWO_NOTHINGS: &str = "structure def Inner { param p : Int   pub let k : Length = auto   \
    constraint k == 2mm where p != 1   constraint k >= 2mm where p == 1 }\n\
    structure def Failing { param p : Int   \
    where p == 2 { pub let j : Int = auto   constraint j >= 0 } }\n\
    structure def Asm { let u : Int = auto   sub a : Inner { p = u }   \
    sub b : Failing { p = u }   constraint self.a.k <= 5mm }\n";

// Reproduces #13046 (spec Part 3, C4 with C5; the check's reading 2).
/// C4 with C5: u = 1's trial shows an inner "none found" and u = 2's an
/// inner failure. A failure inside outranks a "none found" inside, so `u`
/// answers the failure under every order its candidates are listed in,
/// never "none found" where 1 happens to be tried before 2.
#[test]
fn two_different_nothings_answer_the_inner_failure_under_every_order_of_candidates() {
    let orders: [[i64; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let answered = answers(
            TWO_NOTHINGS,
            "Asm",
            &[("Asm.u", ints(&order)), ("Asm.a.k", mms(&[1.0, 2.0, 3.0]))],
            &["Asm/solves.u"],
        );
        assert_eq!(
            answered,
            vec![not_built_yet(UnbuiltSolve::DiscreteSearch)],
            "u listed {order:?}"
        );
    }
}

// Reproduces #13046 (the check's reading 2, "within one trial").
/// Within one trial too, a failure inside outranks a "none found" inside,
/// whichever the walk reads first. The inner `k` is unbounded above where
/// `p` is 2, and `j` is present there, so u = 2's one trial reads both an
/// inner "none found" (`k`, through `self.a.k <= 5mm`) and an inner
/// failure (`b.j`, which nothing lists). The forms differ only in the
/// order the walk meets the two: `a` declared before `b` or after it, and
/// an owner constraint reading `self.b.j` written before `self.a.k <= 5mm`,
/// after it, or not at all. Before #13046 the walk's first read decided:
/// the form reading `self.b.j` first answered the failure, the other three
/// "none found". Each answers the failure.
#[test]
fn one_trial_that_reads_an_inner_none_found_and_an_inner_failure_answers_the_failure() {
    const INNER: &str = "structure def Inner { param p : Int   pub let k : Length = auto   \
        constraint k == 2mm where p != 2   constraint k >= 2mm where p == 2 }\n\
        structure def Failing { param p : Int   \
        where p == 2 { pub let j : Int = auto   constraint j >= 0 } }\n";
    let forms = [
        "structure def Asm { let u : Int = auto   sub a : Inner { p = u }   \
         sub b : Failing { p = u }   constraint self.a.k <= 5mm }\n",
        "structure def Asm { let u : Int = auto   sub b : Failing { p = u }   \
         sub a : Inner { p = u }   constraint self.a.k <= 5mm }\n",
        "structure def Asm { let u : Int = auto   sub b : Failing { p = u }   \
         sub a : Inner { p = u }   constraint self.b.j >= 0 where u == 2   \
         constraint self.a.k <= 5mm }\n",
        "structure def Asm { let u : Int = auto   sub a : Inner { p = u }   \
         sub b : Failing { p = u }   constraint self.a.k <= 5mm   \
         constraint self.b.j >= 0 where u == 2 }\n",
    ];
    for asm in forms {
        for listed in [ints(&[2]), ints(&[0, 2])] {
            let answered = answers(
                &format!("{INNER}{asm}"),
                "Asm",
                &[
                    ("Asm.u", listed.clone()),
                    ("Asm.a.k", mms(&[1.0, 2.0, 3.0])),
                ],
                &["Asm/solves.u"],
            );
            assert_eq!(
                answered,
                vec![not_built_yet(UnbuiltSolve::DiscreteSearch)],
                "{asm} with u listed {listed:?}"
            );
        }
    }
}

// Reproduces #13046 (C4 with C5, through the default's trials).
/// The default's trials across holdings: `n` is left not unique (0 and 1
/// fit at x = 10 and 20 mm, every listed x keeping the guards false), so
/// `x` is shown by what the default takes under each holding of `n`, its
/// asks in the order the holdings were first held, which is the order the
/// candidates were tried. Between 12 and 18 mm the inner `k` is unbounded
/// above where `p` is 0, and `j`, which nothing lists, is present where
/// `p` is 1: so the finder's trial at the midpoint meets an inner "none
/// found" under n = 0 and an inner failure under n = 1. The failure
/// outranks, whichever holding is asked first: `n` and `x` answer it with
/// `n` listed 0, 1 and 1, 0.
#[test]
fn the_default_s_trials_under_two_holdings_answer_the_inner_failure_in_either_order() {
    let source = "structure def Inner { param p : Int   param q : Length   \
        pub let k : Length = auto   \
        constraint k == 2mm where not (p == 0 && q > 12mm && q < 18mm)   \
        constraint k >= 2mm where p == 0 && q > 12mm && q < 18mm }\n\
        structure def Failing { param p : Int   param q : Length   \
        where p == 1 && q > 12mm && q < 18mm { pub let j : Int = auto   constraint j >= 0 } }\n\
        structure def Asm { let n : Int = auto   let x : Length = auto   \
        constraint n >= 0   constraint n <= 1   constraint x >= 10mm   constraint x <= 20mm   \
        sub a : Inner { p = n   q = x }   sub b : Failing { p = n   q = x }   \
        constraint self.a.k <= 5mm }\n";
    for n in [ints(&[0, 1]), ints(&[1, 0])] {
        let answered = answers(
            source,
            "Asm",
            &[
                ("Asm.n", n.clone()),
                ("Asm.x", mms(&[5.0, 10.0, 20.0, 25.0])),
                ("Asm.a.k", mms(&[1.0, 2.0, 3.0])),
            ],
            &["Asm/solves.n", "Asm/solves.x"],
        );
        let failure = not_built_yet(UnbuiltSolve::DiscreteSearch);
        assert_eq!(answered, vec![failure.clone(), failure], "n listed {n:?}");
    }
}

/// Undetermined, its gap starting at the inner `a.k`, whose solve found
/// none: a "none found" is of class other.
fn gap_at_inner_k() -> TrialStateAnswer {
    TrialStateAnswer::Undetermined {
        class: Class::Other,
        starts: vec![vec![member("a"), member("k")]],
    }
}

// Reproduces #13046 (C4 with C5; PRD 5.8, C4's point).
/// The "none found" a part answers for C4 carries the point of the trial
/// it answers, values and verdicts, so the answer and its point come from
/// one trial. The inner `k`'s solve finds none where `p` is 1 (fitting 2
/// and 3 mm, a run reaching the last listed value) and where `p` is 3
/// (fitting 1 and 2 mm, a run reaching the first), and decides 2 mm where
/// `p` is 2. So u = 1's and u = 3's trials each show an inner "none
/// found", with different stops, and `u <= 1 where u < 2` is satisfied at
/// u = 1 alone, absent at u = 3. Under every order of u's list, `u`
/// answers u = 1's stop with u = 1's point: the candidate first in value
/// order, its own verdicts.
#[test]
fn a_c4_none_found_carries_the_point_of_the_trial_it_answers_under_every_order() {
    let source = "structure def Inner { param p : Int   pub let k : Length = auto   \
        constraint k == 2mm where p == 2   constraint k >= 2mm where p == 1   \
        constraint k <= 2mm where p == 3 }\n\
        structure def Asm { let u : Int = auto   sub a : Inner { p = u }   \
        constraint self.a.k <= 5mm   constraint u <= 1 where u < 2 }\n";
    let orders: [[i64; 3]; 6] = [
        [1, 2, 3],
        [1, 3, 2],
        [2, 1, 3],
        [2, 3, 1],
        [3, 1, 2],
        [3, 2, 1],
    ];
    for order in orders {
        let answered = answers(
            source,
            "Asm",
            &[("Asm.u", ints(&order)), ("Asm.a.k", mms(&[1.0, 2.0, 3.0]))],
            &["Asm/solves.u"],
        );
        assert_eq!(
            answered,
            vec![not_decided(ReasonAnswer::NoneFound {
                stopped_by: StoppedBy::RangeEdge {
                    edge: Edge::Upper,
                    missing_bound: Side::Above,
                },
                // `self.a.k <= 5mm`, which reads the inner "none found".
                tie: vec![vec![PathStep::Constraint(0)]],
                best: Some(Box::new(best_at(
                    "u",
                    Value::Int(1),
                    vec![
                        verdict_of(0, gap_at_inner_k()),
                        verdict_of(1, TrialStateAnswer::Satisfied),
                        // Inner's own, where `p` is 1: only `k >= 2mm`
                        // present, its `k` the solve that found none.
                        verdict_below("a", 0, TrialStateAnswer::Absent),
                        verdict_below("a", 1, gap_at_inner_k()),
                        verdict_below("a", 2, TrialStateAnswer::Absent),
                    ]
                ))),
            })],
            "u listed {order:?}"
        );
    }
}

// Reproduces #13046 (C4 with C5, through the default's trials).
/// The default's trials across holdings, as above, where both show an
/// inner "none found": between 12 and 18 mm the inner `k`'s solve finds
/// none where `p` is 0 (a run reaching the last listed value) and where
/// `p` is 1 (a run reaching the first). The part answers the trial whose
/// candidate is first in value order, n = 0 at the midpoint, with its
/// stop and its point: the whole candidate, `n` and `x`, and that trial's
/// own verdicts, with `n` listed 0, 1 and 1, 0.
#[test]
fn the_default_s_none_found_under_two_holdings_carries_the_point_first_in_value_order() {
    let source = "structure def Inner { param p : Int   param q : Length   \
        pub let k : Length = auto   \
        constraint k == 2mm where not (q > 12mm && q < 18mm)   \
        constraint k >= 2mm where p == 0 && q > 12mm && q < 18mm   \
        constraint k <= 2mm where p == 1 && q > 12mm && q < 18mm }\n\
        structure def Asm { let n : Int = auto   let x : Length = auto   \
        constraint n >= 0   constraint n <= 1   constraint x >= 10mm   constraint x <= 20mm   \
        sub a : Inner { p = n   q = x }   constraint self.a.k <= 5mm }\n";
    for n in [ints(&[0, 1]), ints(&[1, 0])] {
        let answered = answers(
            source,
            "Asm",
            &[
                ("Asm.n", n.clone()),
                ("Asm.x", mms(&[5.0, 10.0, 20.0, 25.0])),
                ("Asm.a.k", mms(&[1.0, 2.0, 3.0])),
            ],
            &["Asm/solves.n", "Asm/solves.x"],
        );
        let none_found = not_decided(ReasonAnswer::NoneFound {
            stopped_by: StoppedBy::RangeEdge {
                edge: Edge::Upper,
                missing_bound: Side::Above,
            },
            // `self.a.k <= 5mm`, which reads the inner "none found".
            tie: vec![vec![PathStep::Constraint(4)]],
            // The midpoint of 10 mm to 20 mm under n = 0.
            best: Some(Box::new(BestPointAnswer {
                values: vec![
                    (vec![member("n")], Value::Int(0)),
                    (vec![member("x")], mm(15.0)),
                ],
                verdicts: vec![
                    verdict_of(0, TrialStateAnswer::Satisfied),
                    verdict_of(1, TrialStateAnswer::Satisfied),
                    verdict_of(2, TrialStateAnswer::Satisfied),
                    verdict_of(3, TrialStateAnswer::Satisfied),
                    verdict_of(4, gap_at_inner_k()),
                    // Inner's own, where `p` is 0 between 12 and 18 mm.
                    verdict_below("a", 0, TrialStateAnswer::Absent),
                    verdict_below("a", 1, gap_at_inner_k()),
                    verdict_below("a", 2, TrialStateAnswer::Absent),
                ],
            })),
        });
        assert_eq!(
            answered,
            vec![none_found.clone(), none_found],
            "n listed {n:?}"
        );
    }
}

// Reproduces #13046 (C5, through the default's trials; D10).
/// Every holding's ask runs, though an earlier one showed nothing, so a
/// block in any ask ends the solve whichever holding is asked first. The
/// design is the default's trials across holdings above, with `Failing`
/// replaced by a constraint reading `blank`, whose geometry row is
/// emptied, present where n is 1 between 12 and 18 mm: its failure
/// starts at `blank`, which no unknown can affect, so the midpoint trial
/// under n = 1 blocks the solve, while under n = 0 it meets an inner
/// "none found". Before #13046 the ask under n = 0, asked first with `n`
/// listed 0, 1, answered its "none found" before the block was read.
#[test]
fn a_block_under_one_holding_outranks_a_nothing_under_another_in_either_order() {
    let source = "structure def Inner { param p : Int   param q : Length   \
        pub let k : Length = auto   \
        constraint k == 2mm where not (p == 0 && q > 12mm && q < 18mm)   \
        constraint k >= 2mm where p == 0 && q > 12mm && q < 18mm }\n\
        structure def Asm { let blank = box(10mm, 10mm, 10mm)   \
        let n : Int = auto   let x : Length = auto   \
        constraint n >= 0   constraint n <= 1   constraint x >= 10mm   constraint x <= 20mm   \
        sub a : Inner { p = n   q = x }   constraint self.a.k <= 5mm   \
        constraint x * 1mm * 1mm <= volume(blank) where n == 1 && x > 12mm && x < 18mm }\n";
    for n in [ints(&[0, 1]), ints(&[1, 0])] {
        let answered = answers_geometry_row_emptied(
            source,
            "Asm",
            &[
                ("Asm.n", n.clone()),
                ("Asm.x", mms(&[5.0, 10.0, 20.0, 25.0])),
                ("Asm.a.k", mms(&[1.0, 2.0, 3.0])),
            ],
            &["Asm/solves.n", "Asm/solves.x"],
        );
        let blocked = blocked_by(vec![member("blank")], vec![vec![PathStep::Constraint(5)]]);
        assert_eq!(answered, vec![blocked.clone(), blocked], "n listed {n:?}");
    }
}

/// With the inner `k` listed too, each outer trial runs the inner solve,
/// and the last trial agrees with the accepting one.
#[test]
fn nested_solves_decide_and_the_last_trial_agrees() {
    let answered = answers(
        NESTED,
        "Asm",
        &[
            ("Asm.u", mms(&[8.0, 20.0])),
            ("Asm.a.k", mms(&[90.0, 95.0])),
        ],
        &["Asm/solves.u", "Asm.a/solves.k", "Asm.u", "Asm.a.k"],
    );
    assert_eq!(
        answered,
        vec![
            decided(mm(20.0)),
            decided(mm(90.0)),
            HostAnswer::Value(mm(20.0)),
            HostAnswer::Value(mm(90.0)),
        ]
    );
}

// The ruled limit rule of specification 2.1.

/// Specification 2.1, ruled 2026-12-10: "A candidate whose trial runs into
/// the limit on the depth of a path is turned down like any other". Levels
/// count as `guards-and-presence/recursion-deeper-than-path-limit-fails-limit`
/// counts them: `Top` 0, `tree` 1, `tree.child` 2, `tree.child.child` 3.
/// With s = 20 mm the tree ends at level 2 (span 10 mm, no child); with
/// s = 100 mm a fourth level (span 12.5 mm) is too deep, so that candidate
/// is turned down, never the solve blocked and never a fit.
#[test]
fn a_candidate_whose_trial_runs_into_the_depth_limit_is_turned_down() {
    let answered = answers_with_settings(
        Settings {
            path_depth: Some(3),
            ..Settings::default()
        },
        "structure def Tree { param span : Length   constraint span >= 1mm   \
         sub child : Tree where span > 10mm { span = self.span / 2 } }\n\
         structure def Top { let s : Length = auto   constraint s <= 1000mm   \
         sub tree = Tree(span: s) }\n",
        "Top",
        &[("Top.s", mms(&[20.0, 100.0]))],
        &["Top/solves.s", "Top.s"],
    );
    assert_eq!(
        answered,
        vec![decided(mm(20.0)), HostAnswer::Value(mm(20.0))]
    );
}

/// The same model with 100 mm alone listed: its one candidate runs into
/// the depth limit, a structure read that names no constraint, so the
/// unknown has no value fitting, naming no constraint (leaf η #11843).
#[test]
fn a_part_turned_down_only_by_the_depth_limit_names_no_constraint() {
    let answered = answers_with_settings(
        Settings {
            path_depth: Some(3),
            ..Settings::default()
        },
        "structure def Tree { param span : Length   constraint span >= 1mm   \
         sub child : Tree where span > 10mm { span = self.span / 2 } }\n\
         structure def Top { let s : Length = auto   constraint s <= 1000mm   \
         sub tree = Tree(span: s) }\n",
        "Top",
        &[("Top.s", mms(&[100.0]))],
        &["Top/solves.s"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        })]
    );
}

// A setting's input that no load through `SettingInputs::with` sets
// (section 5.10).

/// An unknown the reference decides at 3 under any setting that lets it try
/// both values, and its decision asked at its decision node, beside a raw
/// input `input` under the key of `discrete_combinations`.
fn decided_beside_a_raw_combinations_input(input: Input) -> Vec<HostAnswer> {
    answers_beside(
        &SnapshotInputs::new().with(input_key(Setting::DiscreteCombinations), input),
        "structure def A { let n : Int = auto   constraint n == 3 }",
        "A",
        &[("A.n", vec![Value::Int(2), Value::Int(3)])],
        &["A/solves.n"],
    )
}

/// A set input of the table's value type but not of its row's shape, which
/// `SettingInputs::with` refuses, breaks the crate's invariant: the solve's
/// body panics naming the setting and its row's shape, so the host answers
/// the decision pending with that message, never decided under a value the
/// search cannot read.
#[test]
fn a_setting_input_not_of_its_row_s_shape_is_pending_naming_the_setting_and_its_shape() {
    let range = SettingValue::Range(crate::setting_value::RealRange {
        length: (0.001, 1.0),
        angle: (-1.0, 1.0),
        other: (-10.0, 10.0),
    });
    let answered = decided_beside_a_raw_combinations_input(Input::of(range, range.content()));
    let [HostAnswer::Pending(why)] = answered.as_slice() else {
        panic!("the decision is pending with the body's panic, got {answered:?}");
    };
    assert!(
        why.contains("BodyPanicked")
            && why.contains("`discrete_combinations`")
            && why.contains("Count(100000)"),
        "the panic names the setting and its row's shape, the default's: {why}"
    );
}

/// A set input that is no setting's value at all blocks the solve at the
/// setting's binding; the host's answer names no ref, so it is `blocked`.
#[test]
fn a_setting_input_that_is_no_setting_s_value_blocks_the_solve() {
    let answered = decided_beside_a_raw_combinations_input(Input::of(
        5_u64,
        Hash128::of_bytes(&5_u64.to_le_bytes()),
    ));
    assert_eq!(answered, vec![HostAnswer::Failed(AnswerFailure::Blocked)]);
}

// Scenario V1 (PRD section 10): a proposal a trial turns down is
// not the answer.

const BOUNDED: &str =
    "structure def S { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm }";

/// A stub search proposing 12 mm, outside `t <= 9mm`, then 5 mm, whatever
/// is listed.
struct TwelveThenFive;

impl Search for TwelveThenFive {
    const SETTINGS: &'static [Setting] = &[];

    fn proposals(_lists: &[Vec<Value>], _settings: &ReadSettings) -> Proposals {
        Proposals {
            candidates: vec![vec![mm(12.0)], vec![mm(5.0)]],
            stopped: None,
        }
    }
}

/// A stub search proposing 12 mm alone.
struct TwelveAlone;

impl Search for TwelveAlone {
    const SETTINGS: &'static [Setting] = &[];

    fn proposals(_lists: &[Vec<Value>], _settings: &ReadSettings) -> Proposals {
        Proposals {
            candidates: vec![vec![mm(12.0)]],
            stopped: None,
        }
    }
}

/// This crate's kinds, the solve's candidates proposed by `S`.
fn stubbed<S: Search>() -> Registration {
    crate::kinds_with::<S>(Registration::new())
}

/// V1: the stub's 12 mm is tried and turned down by `t <= 9mm`; only a
/// trial accepts, so 5 mm is the decision, never 12 mm. Proposing 12 mm
/// alone, nothing fits, naming the constraint that turned it down (the
/// reference, over the same list, would have decided 5 mm).
#[test]
fn scenario_v1() {
    let listed = [("S.t", mms(&[12.0, 5.0]))];
    let answered = answers_registered(
        stubbed::<TwelveThenFive>,
        BOUNDED,
        "S",
        &listed,
        &["S/solves.t", "S.t"],
    );
    assert_eq!(answered, vec![decided(mm(5.0)), HostAnswer::Value(mm(5.0))]);

    let answered = answers_registered(
        stubbed::<TwelveAlone>,
        BOUNDED,
        "S",
        &listed,
        &["S/solves.t"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoValueFits {
            turned_down: vec![verdict_of(1, TrialStateAnswer::Violated)],
            inner: None,
        })]
    );
}

// Leaf ζ (#11842): the written objectives, rank by rank, and the default
// (specification 2.2, "Second" and "Third"; PRD 5.7).

/// `value`, decided by the objectives' rank `rank`, whose lines are
/// `lines` (leaf η #11843).
fn by_objective(value: Value, rank: usize, lines: Vec<ObjectiveLine>) -> HostAnswer {
    HostAnswer::Decision(DecisionAnswer::Decided {
        value,
        notes: Vec::new(),
        settled_by: SettledBy::Objective { rank, lines },
    })
}

/// A line written by the instance at `steps` below the solve's owner, of
/// its own definition.
fn line(steps: &[&str], text: &str, sense: Sense) -> ObjectiveLine {
    ObjectiveLine {
        writer: Writer::Below(steps.iter().map(|step| member(step)).collect()),
        line: text.into(),
        sense,
        in_braces_of: None,
    }
}

fn rank(terms: Vec<ObjectiveLine>, did: RankDid) -> RankRecord {
    RankRecord { terms, did }
}

/// The solve `answer` is.
fn solve_of(answer: &HostAnswer) -> &SolveAnswer {
    match answer {
        HostAnswer::Solve(solve) => solve,
        other => panic!("a solve, not {other:?}"),
    }
}

/// Each part's ranks of the solve `answer` is.
fn ranks_of(answer: &HostAnswer) -> Vec<Vec<RankRecord>> {
    solve_of(answer)
        .parts
        .iter()
        .map(|part| part.ranks.clone())
        .collect()
}

/// The decision node of the unknown at `unknown`: its owner's `solves`,
/// then the unknown's own step.
fn decision_at(unknown: &str) -> String {
    let path: InstancePath = unknown.parse().expect("a path");
    let (last, owner) = path.steps().split_last().expect("an unknown's path");
    let steps = owner
        .iter()
        .cloned()
        .chain([PathStep::Solves, last.clone()])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps)
        .expect("a decision node's path")
        .to_string()
}

/// Whether `value` is a value of `expected`'s kind and dimension, within
/// `expected`'s stated tolerance of it.
fn near(value: &Value, expected: &Value) -> bool {
    let tolerance = crate::stated_tolerance(expected).expect("a real value");
    std::mem::discriminant(value) == std::mem::discriminant(expected)
        && value.dimension() == expected.dimension()
        && value
            .as_f64()
            .zip(expected.as_f64())
            .is_some_and(|(value, expected)| (value - expected).abs() <= tolerance)
}

/// `answer` decides near `value`, settled by the default with a stretch
/// whose ends are near `stretch`'s.
fn assert_default(answer: &HostAnswer, value: Value, stretch: (Value, Value)) {
    let HostAnswer::Decision(DecisionAnswer::Decided {
        value: decided,
        notes,
        settled_by: SettledBy::Default { stretch: found },
    }) = answer
    else {
        panic!("decided by the default, not {answer:?}");
    };
    assert!(near(decided, &value), "{decided:?} is not {value:?}");
    assert!(notes.is_empty(), "no note: {notes:?}");
    assert!(
        near(&found.low, &stretch.0),
        "{:?} is not {:?}",
        found.low,
        stretch.0
    );
    assert!(
        near(&found.high, &stretch.1),
        "{:?} is not {:?}",
        found.high,
        stretch.1
    );
}

// Reproduces followup:11840:esc-11840-2-deferred-suggestions (spec 2.2 "Third", shared rule 6).
/// A constructor call's `auto` is solved as the type of the parameter it
/// fills, as any unknown of that type is. `Plate(t: auto)`, `t` a length:
/// with nothing listed it waits for the real search, not the discrete one;
/// with lengths listed, the fitting ones that no `==` separates are the
/// default's to choose, the midpoint of 3 mm to 9 mm, as for a plain
/// `let x : Length = auto` with the same bounds. The same call filling an
/// `Int` parameter still waits for the discrete search.
#[test]
fn a_constructor_auto_is_solved_as_the_type_of_the_parameter_it_fills() {
    let model = "structure def Plate { param t : Length   constraint t >= 3mm }\n\
                 structure def Asm { let d = Plate(t: auto)   constraint d.t <= 9mm }\n";
    let unknown = "Asm/auto[d#0.t]";
    let unlisted = answers(model, "Asm", &[], &[unknown]);
    assert_eq!(unlisted, vec![not_built_yet(UnbuiltSolve::RealSearch)]);
    let lists = [(unknown, mms(&[2.0, 4.0, 6.0, 10.0]))];
    let answered = solves(model, "Asm", &lists, &[unknown]);
    let decision = solve_of(&answered[0]).decisions[0].1.clone();
    assert_default(&HostAnswer::Decision(decision), mm(6.0), (mm(3.0), mm(9.0)));
    let discrete = answers(
        "structure def Plate { param n : Int   constraint n >= 3 }\n\
         structure def Asm { let d = Plate(n: auto)   constraint d.n <= 9 }\n",
        "Asm",
        &[],
        &["Asm/auto[d#0.n]"],
    );
    assert_eq!(discrete, vec![not_built_yet(UnbuiltSolve::DiscreteSearch)]);
}

/// (a) `minimize t` with `t` listed: the smallest fitting value, settled by
/// the objective at rank 0, and the part's one rank narrowed.
#[test]
fn a_written_objective_decides_the_listed_value_it_prefers() {
    let source = "structure def A { let t : Length = auto   constraint t >= 3mm   \
                  constraint t <= 9mm   minimize t }";
    let lists = [("A.t", mms(&[2.0, 4.0, 6.0, 10.0]))];
    let answered = answers(source, "A", &lists, &["A/solves.t", "A.t"]);
    assert_eq!(
        answered,
        vec![
            by_objective(mm(4.0), 0, vec![line(&[], "minimize t", Sense::Minimize)]),
            HostAnswer::Value(mm(4.0))
        ]
    );
    let solved = solves(source, "A", &lists, &["A.t"]);
    assert_eq!(
        ranks_of(&solved[0]),
        vec![vec![rank(
            vec![line(&[], "minimize t", Sense::Minimize)],
            RankDid::Narrowed
        )]]
    );
}

/// (h) A discrete unknown an objective reads, its values listed, is decided
/// by it.
#[test]
fn a_discrete_unknown_an_objective_reads_is_decided_by_it() {
    let answered = answers(
        "structure def A { let n : Int = auto   constraint n >= 1   constraint n <= 3   \
         minimize n }",
        "A",
        &[("A.n", vec![Value::Int(1), Value::Int(2), Value::Int(3)])],
        &["A/solves.n"],
    );
    assert_eq!(
        answered,
        vec![by_objective(
            Value::Int(1),
            0,
            vec![line(&[], "minimize n", Sense::Minimize)]
        )]
    );
}

/// (b) `braces-objective-ranks-as-its-writers`: `sub p : PlateOwn
/// { maximize t }` over the plate's own `minimize t`; the braces line's
/// writer wrote the owner's braces, so it comes first (ruled answer 9 mm).
#[test]
fn a_braces_line_ranks_as_its_writers_before_the_owners_own() {
    let source = "structure def PlateOwn { param t : Length = auto   constraint t >= 3mm   \
                  constraint t <= 9mm   minimize t }\n\
                  structure def Asm8 { sub p : PlateOwn { maximize t } }\n";
    let lists = [("Asm8.p.t", mms(&[3.0, 6.0, 9.0]))];
    let braces = ObjectiveLine {
        writer: Writer::OwnersWriter,
        line: "maximize t".into(),
        sense: Sense::Maximize,
        in_braces_of: Some(Vec::new()),
    };
    let answered = answers(source, "Asm8", &lists, &["Asm8.p/solves.t", "Asm8.p.t"]);
    assert_eq!(
        answered,
        vec![
            by_objective(mm(9.0), 0, vec![braces.clone()]),
            HostAnswer::Value(mm(9.0))
        ]
    );
    let solved = solves(source, "Asm8", &lists, &["Asm8.p.t"]);
    assert_eq!(
        ranks_of(&solved[0]),
        vec![vec![
            rank(vec![braces], RankDid::Narrowed),
            rank(
                vec![line(&[], "minimize t", Sense::Minimize)],
                RankDid::NotReached
            ),
        ]]
    );
}

/// Leaf η (#11843): a value an objective settled carries the lines of the
/// rank that settled it. `user-objective-ranks-before-the-used-parts-own`'s
/// `Asm6`: rank 0, `maximize y` alone, settles `y` at 50 mm; rank 1, the
/// beam's `minimize len`, settles `a.len` at 50 mm.
#[test]
fn a_value_an_objective_settled_carries_the_lines_of_its_rank() {
    let source = "structure def Beam { param len : Length   constraint len >= 10mm   \
                  constraint len <= 100mm   minimize len }\n\
                  structure def Asm6 { sub a : Beam { len = auto }   let y : Length = auto   \
                  constraint y >= 0mm   constraint y <= self.a.len   constraint y <= 50mm   \
                  maximize y }\n";
    let lists = [
        ("Asm6/auto[a.len]", mms(&[10.0, 50.0, 100.0])),
        ("Asm6.y", mms(&[0.0, 50.0, 100.0])),
    ];
    let answered = answers(
        source,
        "Asm6",
        &lists,
        &["Asm6/solves.y", &decision_at("Asm6/auto[a.len]")],
    );
    assert_eq!(
        answered,
        vec![
            by_objective(mm(50.0), 0, vec![line(&[], "maximize y", Sense::Maximize)]),
            by_objective(
                mm(50.0),
                1,
                vec![line(&["a"], "minimize len", Sense::Minimize)]
            ),
        ]
    );
}

const OPPOSITE_SENSES: &str = "structure def BeamL { param len : Length   \
    constraint len >= 10mm   constraint len <= 100mm   minimize len }\n\
    structure def Peg { param h : Length   constraint h >= 0mm   constraint h <= 50mm   \
    maximize h }\n\
    structure def AsmBP { sub a : BeamL { len = auto }   sub p : Peg { h = auto }   \
    constraint self.p.h <= self.a.len   maximize self.p.h }\n\
    structure def AsmBPBare { sub a : BeamL { len = auto }   sub p : Peg { h = auto }   \
    constraint self.p.h <= self.a.len }\n";

/// The lists of `two-parts-of-opposite-sense-in-one-rank` at `root`.
fn opposite_lists(root: &str) -> [(String, Vec<Value>); 2] {
    [
        (format!("{root}/auto[a.len]"), mms(&[10.0, 50.0, 100.0])),
        (format!("{root}/auto[p.h]"), mms(&[10.0, 50.0])),
    ]
}

/// `lines` in the order of their text: a rank's lines are listed in the
/// order the walk read them, which the corpus compares as a multiset.
fn by_text(mut lines: Vec<ObjectiveLine>) -> Vec<ObjectiveLine> {
    lines.sort_by(|a, b| a.line.cmp(&b.line));
    lines
}

/// Each part's ranks of `answer`, each rank's lines [`by_text`].
fn ranks_by_text(answer: &HostAnswer) -> Vec<Vec<RankRecord>> {
    ranks_of(answer)
        .into_iter()
        .map(|ranks| {
            ranks
                .into_iter()
                .map(|record| rank(by_text(record.terms), record.did))
                .collect()
        })
        .collect()
}

/// `answer` with the lines of the rank that settled a decided value
/// [`by_text`].
fn settled_by_text(answer: HostAnswer) -> HostAnswer {
    match answer {
        HostAnswer::Decision(DecisionAnswer::Decided {
            value,
            notes,
            settled_by: SettledBy::Objective { rank, lines },
        }) => HostAnswer::Decision(DecisionAnswer::Decided {
            value,
            notes,
            settled_by: SettledBy::Objective {
                rank,
                lines: by_text(lines),
            },
        }),
        other => other,
    }
}

/// `answer` with the lines of an objectives-conflict reason [`by_text`].
fn conflict_by_text(answer: HostAnswer) -> HostAnswer {
    match answer {
        HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict {
            rank,
            objectives,
        })) => not_decided(ReasonAnswer::ObjectivesConflict {
            rank,
            objectives: by_text(objectives),
        }),
        other => other,
    }
}

/// (c) `two-parts-of-opposite-sense-in-one-rank`: AsmBP's own line ranks
/// first and settles h = 50 mm; both parts' lines share rank 1, which
/// settles len = 50 mm. AsmBPBare has no line of its own, so both parts'
/// lines are rank 0, no candidate is best for both, and both unknowns have
/// no value: objectives conflict, naming both lines.
#[test]
fn two_parts_lines_of_opposite_sense_share_a_rank_and_conflict_only_with_no_best() {
    let lists = opposite_lists("AsmBP");
    let lists: Vec<(&str, Vec<Value>)> = lists
        .iter()
        .map(|(at, values)| (at.as_str(), values.clone()))
        .collect();
    let len = decision_at("AsmBP/auto[a.len]");
    let h = decision_at("AsmBP/auto[p.h]");
    let answered = answers(OPPOSITE_SENSES, "AsmBP", &lists, &[&len, &h]);
    let answered: Vec<HostAnswer> = answered.into_iter().map(settled_by_text).collect();
    assert_eq!(
        answered,
        vec![
            by_objective(
                mm(50.0),
                1,
                vec![
                    line(&["p"], "maximize h", Sense::Maximize),
                    line(&["a"], "minimize len", Sense::Minimize),
                ]
            ),
            by_objective(
                mm(50.0),
                0,
                vec![line(&[], "maximize self.p.h", Sense::Maximize)]
            ),
        ]
    );
    let solved = solves(OPPOSITE_SENSES, "AsmBP", &lists, &["AsmBP/auto[a.len]"]);
    assert_eq!(
        ranks_by_text(&solved[0]),
        vec![vec![
            rank(
                vec![line(&[], "maximize self.p.h", Sense::Maximize)],
                RankDid::Narrowed
            ),
            rank(
                vec![
                    line(&["p"], "maximize h", Sense::Maximize),
                    line(&["a"], "minimize len", Sense::Minimize),
                ],
                RankDid::Narrowed
            ),
        ]]
    );

    let lists = opposite_lists("AsmBPBare");
    let lists: Vec<(&str, Vec<Value>)> = lists
        .iter()
        .map(|(at, values)| (at.as_str(), values.clone()))
        .collect();
    let len = decision_at("AsmBPBare/auto[a.len]");
    let h = decision_at("AsmBPBare/auto[p.h]");
    let both = vec![
        line(&["p"], "maximize h", Sense::Maximize),
        line(&["a"], "minimize len", Sense::Minimize),
    ];
    let conflict = not_decided(ReasonAnswer::ObjectivesConflict {
        rank: 0,
        objectives: both.clone(),
    });
    let answered = answers(OPPOSITE_SENSES, "AsmBPBare", &lists, &[&len, &h]);
    let answered: Vec<HostAnswer> = answered.into_iter().map(conflict_by_text).collect();
    assert_eq!(answered, vec![conflict.clone(), conflict]);
    let solved = solves(
        OPPOSITE_SENSES,
        "AsmBPBare",
        &lists,
        &["AsmBPBare/auto[a.len]"],
    );
    assert_eq!(
        ranks_by_text(&solved[0]),
        vec![vec![rank(both, RankDid::Conflict)]]
    );
}

/// (d) `objective-undetermined-under-fitting-trial`: `minimize t * load`
/// with `load` given no value; its cause starts at `load`, which `t`
/// cannot affect, so the rank is undetermined and `t` has no value.
#[test]
fn a_term_undefined_for_a_cause_the_part_cannot_affect_leaves_the_objective_undetermined() {
    let source = "structure def Bracket { param load : Force   param t : Length = auto   \
                  constraint t >= 3mm   constraint t <= 12mm   minimize t * load }";
    let lists = [("Bracket.t", mms(&[3.0, 7.5, 12.0]))];
    let objective = line(&[], "minimize t * load", Sense::Minimize);
    let answered = answers(source, "Bracket", &lists, &["Bracket/solves.t"]);
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::ObjectiveUndetermined {
            rank: 0,
            objective: objective.clone(),
            term: 0,
            text: Some("t * load".into()),
            cause: vec![vec![member("load")]],
        })]
    );
    let solved = solves(source, "Bracket", &lists, &["Bracket.t"]);
    assert_eq!(
        ranks_of(&solved[0]),
        vec![vec![rank(vec![objective], RankDid::Undetermined)]]
    );
}

/// (e) `default-is-the-middle-of-the-widest-stretch-that-fits`'s `Plain`:
/// the midpoint of 3 mm to 12 mm, within the stated tolerance, settled by
/// the default with its stretch.
#[test]
fn the_default_is_the_midpoint_of_the_stretch_that_fits() {
    let answered = answers(
        "structure def Plain { param t : Length = auto   constraint t >= 3mm   \
         constraint t <= 12mm }",
        "Plain",
        &[("Plain.t", mms(&[2.0, 3.0, 7.5, 12.0, 13.0]))],
        &["Plain/solves.t"],
    );
    assert_default(&answered[0], mm(7.5), (mm(3.0), mm(12.0)));
}

/// (e) A run of fitting values that reaches the last listed value has no
/// end the reference can see: "none found", naming the missing bound
/// above.
#[test]
fn a_run_of_fitting_values_reaching_the_last_listed_value_is_none_found_above() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm }",
        "A",
        &[("A.x", mms(&[2.0, 4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoneFound {
            stopped_by: StoppedBy::RangeEdge {
                edge: Edge::Upper,
                missing_bound: Side::Above,
            },
            tie: Vec::new(),
            // The trial that showed it: the last listed value, 6 mm, where
            // both constraints are satisfied (leaf η #11843).
            best: Some(Box::new(best_at(
                "x",
                mm(6.0),
                vec![
                    verdict_of(0, TrialStateAnswer::Satisfied),
                    verdict_of(1, TrialStateAnswer::Satisfied),
                ],
            ))),
        })]
    );
}

/// (f) `two-roots-of-an-equality-are-not-unique`: `side * side == 1`
/// leaves -1 and 1, which are not unique.
#[test]
fn two_roots_of_an_equality_are_not_unique() {
    let reals = |values: &[f64]| values.iter().copied().map(Value::Real).collect::<Vec<_>>();
    let answered = answers(
        "structure def Unit { param side : Real = auto   constraint side * side == 1 }",
        "Unit",
        &[("Unit.side", reals(&[-2.0, -1.0, 0.0, 1.0, 2.0]))],
        &["Unit/solves.side"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NotUnique {
            shown: Box::new([Value::Real(-1.0), Value::Real(1.0)]),
        })]
    );
}

// Reproduces followup:11846:stretch177-default-panic.
/// (f) The same entry's `Unit` and `UnitBounded` as the corpus lists them:
/// `side` is real and listed -2 to 2 as integers, which are numbers to the
/// default like any other, so -1 and 1 are not unique, as listed as reals.
#[test]
fn two_roots_of_an_equality_listed_as_integers_are_not_unique() {
    let source = "structure def Unit        { param side : Real = auto   constraint side * side == 1 }\n\
                  structure def UnitBounded { param side : Real = auto   constraint side * side == 1   \
                  constraint side >= -5   constraint side <= 10 }\n";
    for root in ["Unit", "UnitBounded"] {
        let unknown = format!("{root}.side");
        let decision = format!("{root}/solves.side");
        let answered = answers(
            source,
            root,
            &[(unknown.as_str(), ints(&[-2, -1, 0, 1, 2]))],
            &[decision.as_str()],
        );
        assert_eq!(
            answered,
            vec![not_decided(ReasonAnswer::NotUnique {
                shown: Box::new([Value::Real(-1.0), Value::Real(1.0)]),
            })],
            "{root}"
        );
    }
}

// Reproduces followup:11846:stretch177-default-panic.
/// `objective-reading-an-unknown-decided-below-beside-its-own-warns-rivet`:
/// `Rivet`'s real `n`, listed 5 to 105 as integers, is decided by its own
/// part: 55, the default's midpoint of the stretch 10 to 100, and the
/// unknown's value is that decision's.
#[test]
fn a_real_unknown_listed_as_integers_is_the_defaults_to_choose() {
    let source = "structure def Rivet  { param n : Real = auto   constraint n >= 10   \
                  constraint n <= 100   pub let cost = 0.5 * n }\n\
                  structure def Panel2 { sub r : Rivet   param w : Real = auto   constraint w >= 1   \
                  constraint w <= 2\n                       minimize self.r.cost * w }\n";
    let answered = answers(
        source,
        "Panel2",
        &[("Panel2.r.n", ints(&[5, 10, 55, 100, 105]))],
        &["Panel2.r/solves.n", "Panel2.r.n"],
    );
    let [decision, value] = answered.as_slice() else {
        panic!("two answers, not {answered:?}");
    };
    assert_default(
        decision,
        Value::Real(55.0),
        (Value::Real(10.0), Value::Real(100.0)),
    );
    let HostAnswer::Decision(DecisionAnswer::Decided { value: decided, .. }) = decision else {
        unreachable!("assert_default passed");
    };
    assert_eq!(value, &HostAnswer::Value(decided.clone()));
}

/// (f) The default never ranks candidates that differ in an integer: `n`
/// is not unique, and `pitch`, still open in the same part, is not unique
/// either.
#[test]
fn a_real_unknown_beside_a_discrete_one_left_not_unique_is_not_unique_too() {
    let answered = answers(
        "structure def Row { param n : Int = auto   param pitch : Length = auto   \
         constraint n >= 2   constraint n <= 4   constraint pitch >= 10mm   \
         constraint n * pitch <= 120mm }",
        "Row",
        &[
            (
                "Row.n",
                vec![
                    Value::Int(1),
                    Value::Int(2),
                    Value::Int(3),
                    Value::Int(4),
                    Value::Int(5),
                ],
            ),
            ("Row.pitch", mms(&[10.0, 20.0, 30.0, 40.0])),
        ],
        &["Row/solves.n", "Row/solves.pitch"],
    );
    for answer in &answered {
        assert!(
            matches!(
                answer,
                HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NotUnique { .. }))
            ),
            "not unique: {answer:?}"
        );
    }
}

/// (g) Two tied real unknowns that no objective reads, beside a second
/// part of the same group: the rooms search is not built yet (#12086),
/// and its failure covers every unknown of the group.
#[test]
fn several_tied_real_unknowns_are_not_built_yet_for_every_unknown_of_the_group() {
    let answered = answers(
        "structure def S { param link : Bool = false   let a : Length = auto   \
         let b : Length = auto   let c : Length = auto   constraint a >= 1mm   \
         constraint b >= 1mm   constraint a + b <= 10mm   constraint c == 5mm   \
         constraint a + c <= 100mm where link }\n",
        "S",
        &[
            ("S.a", mms(&[2.0, 4.0])),
            ("S.b", mms(&[2.0, 4.0])),
            ("S.c", mms(&[5.0, 6.0])),
        ],
        &["S/solves.a", "S/solves.b", "S/solves.c"],
    );
    let tied = not_built_yet(UnbuiltSolve::SeveralTiedRealUnknowns);
    assert_eq!(answered, vec![tied.clone(), tied.clone(), tied]);
    assert_eq!(UnbuiltSolve::SeveralTiedRealUnknowns.task(), 12086);
}

/// (i) Ordering against the settings (ι, #11845): a search stopped by
/// `discrete_combinations` claims no best, so a part with a written
/// objective answers "none found" naming the setting, with no rank run and
/// no default.
#[test]
fn a_stopped_part_with_an_objective_answers_none_found_naming_the_setting() {
    let limit = crate::SettingInputs::new()
        .with(Setting::DiscreteCombinations, SettingValue::Count(2))
        .expect("a count is the row's shape");
    let answered = answers_beside(
        &limit.snapshot_inputs(SnapshotInputs::new()),
        "structure def A { let t : Length = auto   constraint t >= 3mm   minimize t }",
        "A",
        &[("A.t", mms(&[4.0, 6.0, 8.0]))],
        &["A/solves.t"],
    );
    assert_eq!(
        answered,
        vec![not_decided(ReasonAnswer::NoneFound {
            stopped_by: StoppedBy::Setting {
                key: "discrete_combinations",
                value: 2,
            },
            tie: Vec::new(),
            // The best point the search reached: the first fitting
            // candidate tried, 4 mm, no fitting one being closer, with the
            // verdict of each counting constraint at its trial (leaf η
            // #11843).
            best: Some(Box::new(best_at(
                "t",
                mm(4.0),
                vec![verdict_of(0, TrialStateAnswer::Satisfied)],
            ))),
        })]
    );
}

/// `owner-constraint-on-child-decision-counts`: `a`'s own `k == 100mm -
/// len` holds exactly in real numbers at every listed `u`, but `100mm -
/// 60mm` is not `40mm` in floating point. A miss below the arithmetic's
/// rounding is no miss, so the `==` comparison leaves 60 mm and 70 mm and
/// `minimize u` takes 60 mm (ruled answer), not the comparison 70 mm.
#[test]
fn an_eq_missed_only_by_rounding_leaves_the_choice_to_the_objective() {
    let source = "structure def Beam { param len : Length   param k : Length = auto   \
                  constraint k == 100mm - len }\n\
                  structure def Asm { let u : Length = auto   constraint u >= 1mm   \
                  constraint u <= 99mm   minimize u   sub a : Beam { len = u }   \
                  constraint self.a.k <= 40mm }\n";
    let lists = [
        ("Asm.u", mms(&[50.0, 60.0, 70.0])),
        ("Asm.a.k", mms(&[30.0, 40.0, 50.0])),
    ];
    let answered = answers(source, "Asm", &lists, &["Asm/solves.u", "Asm.a/solves.k"]);
    assert_eq!(
        answered[0],
        by_objective(mm(60.0), 0, vec![line(&[], "minimize u", Sense::Minimize)])
    );
    assert_eq!(
        answered[1],
        HostAnswer::Decision(DecisionAnswer::Decided {
            value: mm(40.0),
            notes: Vec::new(),
            settled_by: SettledBy::Pinned,
        })
    );
}

/// `AsmH` and `AsmMid`, whose member tables differ only in what one
/// constraint reads of the child, each the sub `r` of a holder and asked
/// there after both roots, `AsmH`'s holder first (scenario H6, PRD
/// instances-on-the-core 5.8): the child's answer is the one it gives at
/// the root, where a table's content missing what its sources can affect
/// had the second holder's sub read the first's table.
#[test]
fn a_nested_child_s_answer_at_a_second_place_is_its_answer_at_the_root() {
    let source = "structure def Beam { param len : Length   param k : Length = auto   \
                  constraint k >= 0mm   constraint k <= len }\n\
                  structure def AsmH { sub a : Beam { len = auto }   \
                  constraint self.a.k == 30mm   constraint self.a.len <= 100mm }\n\
                  structure def AsmMid { sub a : Beam { len = auto }   \
                  constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }\n\
                  structure def HoldH { sub r : AsmH }\n\
                  structure def HoldMid { sub r : AsmMid }\n";
    let candidates = [
        ("AsmH/auto[a.len]", mms(&[20.0, 60.0, 120.0])),
        ("AsmH.a.k", mms(&[-10.0, 0.0, 30.0, 60.0, 130.0])),
        ("AsmMid/auto[a.len]", mms(&[5.0, 10.0, 55.0, 100.0, 105.0])),
        ("AsmMid.a.k", mms(&[-10.0, 0.0, 130.0])),
    ];
    let paths = [
        "AsmH.a/solves.k",
        "AsmMid.a/solves.k",
        "HoldH.r.a/solves.k",
        "HoldMid.r.a/solves.k",
    ];
    let found: Vec<HostAnswer> = at_places_in_order(
        source,
        &["AsmH", "AsmMid", "HoldH", "HoldMid"],
        &candidates,
        &paths,
    )
    .into_iter()
    .map(|(answer, _)| answer)
    .collect();
    assert_ne!(found[0], found[1], "the two roots decide apart: {found:?}");
    assert_eq!(found[2], found[0], "`HoldH.r.a` decides as `AsmH.a`");
    assert_eq!(found[3], found[1], "`HoldMid.r.a` decides as `AsmMid.a`");
}
