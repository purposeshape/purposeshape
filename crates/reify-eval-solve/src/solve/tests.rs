//! The reference end to end through a real host
//! (docs/prds/solve-on-the-core.md sections 5.5 and 5.6): each model's
//! answers asked in both orders on fresh debug hosts.

use reify_core::{PathName, PathStep};
use reify_eval_core::{Hash128, Input};
use reify_eval_instances::{
    AnswerFailure, Class, DecisionAnswer, HostAnswer, PartRanksAnswer, ReasonAnswer, Registration,
    Settings, SettledBy, SnapshotInputs, SolveAnswer, SolveFailure, UnbuiltSolve,
};
use reify_ir::Value;

use crate::search::{Proposals, Search};
use crate::setting_inputs::{ReadSettings, input_key};
use crate::setting_value::SettingValue;
use crate::settings::Setting;
use crate::test_host::{
    answers, answers_beside, answers_geometry_row_emptied, answers_registered,
    answers_with_settings, mm, solves,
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
            turned_down: vec![vec![PathStep::Constraint(0)], vec![PathStep::Constraint(1)]],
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

/// Two fitting listed lengths that no `==` separates are the default's to
/// choose, which leaf ζ (#11842) builds.
#[test]
fn a_real_unknown_two_best_values_fit_is_not_built_yet_for_the_default() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm }",
        "A",
        &[("A.x", mms(&[4.0, 6.0]))],
        &["A/solves.x", "A.x"],
    );
    let default = not_built_yet(UnbuiltSolve::WrittenObjectiveOrDefault);
    assert_eq!(answered, vec![default.clone(), default]);
    assert_eq!(UnbuiltSolve::WrittenObjectiveOrDefault.task(), 11842);
}

#[test]
fn a_part_with_an_objective_is_not_built_yet_for_the_objective() {
    let answered = answers(
        "structure def A { let x : Length = auto   constraint x >= 3mm   minimize x }",
        "A",
        &[("A.x", mms(&[4.0, 6.0]))],
        &["A/solves.x"],
    );
    assert_eq!(
        answered,
        vec![not_built_yet(UnbuiltSolve::WrittenObjectiveOrDefault)]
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
        })]
    );
}

// What is read before the first trial (D6, specification Part 5 point
// 11), and parts (specification 1, "Part"; Part 5 point 2).

fn blocked_by(by: Vec<PathStep>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked { by }))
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
    assert_eq!(answered, vec![blocked_by(vec![member("len")])]);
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
    assert_eq!(answered, vec![blocked_by(vec![member("blank")])]);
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
    assert_eq!(outside, vec![blocked_by(vec![member("blank")])]);
}

/// D10 does not depend on the order the constraints are written in: with
/// a candidate (1 mm) that an earlier constraint turns down, the
/// constraint failing for a cause the part cannot affect is still read,
/// and blocks the solve whether it is written first or last.
#[test]
fn a_blocking_failure_read_after_a_violation_still_blocks_in_either_order() {
    let blocking = "constraint x * 100mm * 1mm <= volume(blank)";
    let bounds = "constraint x >= 3mm   constraint x <= 9mm";
    for body in [
        format!("{bounds}   {blocking}"),
        format!("{blocking}   {bounds}"),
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
            vec![blocked_by(vec![member("blank")])],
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
        let blocked = blocked_by(vec![member("blank")]);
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
            turned_down: vec![vec![PathStep::Constraint(1)]],
            inner: None,
        })]
    );
}
