//! What an argument a path from further out replaces reads decides nothing
//! (docs/prds/solve-on-the-core.md section 5.3, #13149; Leo, 2026-12-15,
//! "The outermost line holds": "what it replaces decides nothing there").
//! So a design whose inner argument is replaced answers as the same design
//! with that argument not written: each model here is asked in both forms,
//! and one set of answers is expected of them, at the unknowns and at the
//! groups their solve is planned in.
//!
//! An argument counts still where nothing replaces it: another entry's of
//! the same definition, the other of two, and one a line under a guard is
//! written over, since then no argument holds.

use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, Unbuilt};
use reify_ir::Value;

use crate::ordered_answers::{assert_in_both_orders, candidates, mm};
use crate::planning_scenarios::planning;
use crate::scenario_builders::failed;
use crate::solving::solve_kinds;

/// Where a model's inner argument is written.
const INNER: &str = "INNER";

/// Asserts that `model`, rooted at `Top`, answers `expected` with `inner`
/// written at each [`INNER`], with the reference trying `tried` in
/// millimetres, each path asked in order and in reverse on a fresh host. An
/// unknown is named at `solves` below the instance that solves it.
fn assert_written(
    model: &str,
    inner: &str,
    tried: &[(&str, &[f64])],
    expected: &[(&str, HostAnswer)],
) {
    // Shown with a failure, whose message names only the path asked.
    println!("the inner argument is written {inner:?}");
    let values: Vec<(&str, Vec<Value>)> = tried
        .iter()
        .map(|(at, tried)| (*at, tried.iter().copied().map(mm).collect()))
        .collect();
    let lists: Vec<(&str, &[Value])> = values
        .iter()
        .map(|(at, values)| (*at, values.as_slice()))
        .collect();
    assert_in_both_orders(
        &model.replace(INNER, inner),
        "Top",
        &solve_kinds(),
        Some(&candidates(&lists)),
        expected,
    );
}

/// Asserts that `model` answers `expected` in each of `forms` of its inner
/// argument ([`assert_written`]).
fn assert_alike(
    model: &str,
    forms: [&str; 2],
    tried: &[(&str, &[f64])],
    expected: &[(&str, HostAnswer)],
) {
    for inner in forms {
        assert_written(model, inner, tried, expected);
    }
}

fn millimetres(value: f64) -> HostAnswer {
    HostAnswer::Value(mm(value))
}

fn undefined() -> HostAnswer {
    HostAnswer::Value(Value::Undef)
}

/// A leaf the value 8 mm breaks, one with no constraint, and one whose
/// constraint reads both its parameters.
const LEAVES: &str = "structure def Leaf { param t : Length = 1mm  constraint t <= 5mm }\n\
                      structure def LeafN { param t : Length = 1mm }\n\
                      structure def LeafTwo { param t : Length = 1mm  param s : Length = 1mm  \
                      constraint t + s <= 9mm }\n";

/// The unknown `x` that only 7 mm of [`TRIED`] fits, on its own
/// constraints.
const X: &str = "param x : Length = auto  constraint x >= 6mm  constraint x <= 9mm";
const TRIED: &[f64] = &[4.0, 7.0];

/// Two unknowns that each of [`THREE`] fits.
const A_AND_B: &str = "param a : Length = auto  constraint a >= 4mm  constraint a <= 6mm  param b \
                       : Length = auto  constraint b >= 4mm  constraint b <= 6mm";
const THREE: &[f64] = &[4.0, 5.0, 6.0];

/// Asserts that the unknown `x` at `at` is 7 mm in both `forms` of `model`,
/// written over [`LEAVES`].
fn assert_x_decided(model: &str, forms: [&str; 2], at: &str) {
    assert_alike(
        &format!("{LEAVES}{model}"),
        forms,
        &[(at, TRIED)],
        &[(at, millimetres(7.0))],
    );
}

/// The argument `t` an inner definition writes from its own `x`, and
/// nothing.
const T_FROM_X: [&str; 2] = ["{ t = self.x }", ""];

/// A constraint of the leaf that fails on the value written further out
/// does not turn down the unknown the replaced argument reads, whether the
/// path is one hop long or two (#13149, symptom 1).
#[test]
fn a_constraint_failing_on_the_value_written_further_out_leaves_x_decided() {
    let mid = format!("structure def MidA {{ {X}  sub leaf : Leaf INNER }}\n");
    assert_x_decided(
        &format!("{mid}structure def Top {{ sub m : MidA {{ leaf.t = 8mm }} }}\n"),
        T_FROM_X,
        "Top.m.x",
    );
    assert_x_decided(
        &format!(
            "{mid}structure def Holder {{ sub m : MidA }}\n\
             structure def Top {{ sub h : Holder {{ m.leaf.t = 8mm }} }}\n"
        ),
        T_FROM_X,
        "Top.h.m.x",
    );
}

/// The same where the leaf is declared in both arms of a `where`: the path
/// replaces what either declaration writes.
#[test]
fn a_path_through_a_sub_declared_in_two_arms_replaces_the_argument_of_each() {
    assert_x_decided(
        &format!(
            "structure def MidA {{ {X}  param flag : Bool = true  where flag {{ sub leaf : Leaf \
             INNER }} else {{ sub leaf : Leaf INNER }} }}\n\
             structure def Top {{ sub m : MidA {{ leaf.t = 8mm }} }}\n"
        ),
        T_FROM_X,
        "Top.m.x",
    );
}

/// Two entries of one keyed collection are one definition handed different
/// paths: the argument is replaced in the entry the path is written for,
/// and counts in the other, whose leaf 7 mm breaks.
#[test]
fn a_path_written_for_one_keyed_entry_replaces_nothing_in_the_other() {
    let model = format!(
        "{LEAVES}structure def MidA {{ {X}  sub leaf : Leaf INNER }}\n\
         structure def Top {{ sub xs : Keyed<MidA> {{ \"a\" => {{ leaf.t = 8mm }} \"b\" => {{ }} \
         }} }}\n"
    );
    for (inner, b) in [(T_FROM_X[0], undefined()), (T_FROM_X[1], millimetres(7.0))] {
        assert_written(
            &model,
            inner,
            &[("Top.xs[\"a\"].x", TRIED), ("Top.xs[\"b\"].x", TRIED)],
            &[
                ("Top.xs[\"a\"].x", millimetres(7.0)),
                ("Top.xs[\"b\"].x", b),
            ],
        );
    }
}

/// The solve of an unknown a replaced argument reads does not read the
/// value written further out before its first trial, so a value that
/// depends on that unknown through another instance is no `cycle` (#13149,
/// symptom 2).
#[test]
fn a_value_written_further_out_from_the_replaced_unknown_s_answer_is_no_cycle() {
    let tried: &[f64] = &[4.0, 5.0, 6.0, 7.0];
    assert_alike(
        "structure def Leaf { param t : Length = 1mm  constraint t <= 9mm }\n\
         structure def Mid { param a : Length = auto  constraint a >= 4mm  minimize a  sub leaf \
         : Leaf INNER }\n\
         structure def N { param w : Length = 1mm  param y : Length = auto  constraint y >= w + \
         1mm  minimize y }\n\
         structure def Top { sub m : Mid { leaf.t = self.n.y }  sub n : N { w = self.m.a } }\n",
        ["{ t = self.a }", ""],
        &[("Top.m.a", tried), ("Top.n.y", tried)],
        &[
            ("Top.m.a", millimetres(4.0)),
            ("Top.n.y", millimetres(5.0)),
            ("Top.m.leaf.t", millimetres(5.0)),
        ],
    );
}

/// The arguments `t` and `s` an inner definition writes from its own `a`
/// and `b`, and nothing.
const T_AND_S: [&str; 2] = ["{ t = self.a  s = self.b }", ""];

/// Unknowns only replaced arguments tie are solved apart (#13149, symptom
/// 3): each is left undefined by its three equally good candidates, and
/// neither is refused as one of several tied. The same where the outer
/// lines are `auto`, claims of their writer's.
#[test]
fn unknowns_only_replaced_arguments_tie_are_in_two_groups() {
    let mid = format!("{LEAVES}structure def Mid {{ {A_AND_B}  sub leaf : LeafTwo INNER }}\n");
    let apart = [
        ("Top.m/solves", planning(&[&["Mid.a"], &["Mid.b"]])),
        ("Top.m.a", undefined()),
        ("Top.m.b", undefined()),
    ];
    assert_alike(
        &format!("{mid}structure def Top {{ sub m : Mid {{ leaf.t = 1mm  leaf.s = 1mm }} }}\n"),
        T_AND_S,
        &[("Top.m.a", THREE), ("Top.m.b", THREE)],
        &apart,
    );
    let mut claimed = apart.to_vec();
    claimed.push(("Top.m.leaf.t", millimetres(1.0)));
    assert_alike(
        &format!("{mid}structure def Top {{ sub m : Mid {{ leaf.t = auto  leaf.s = auto }} }}\n"),
        T_AND_S,
        &[
            ("Top.m.a", THREE),
            ("Top.m.b", THREE),
            ("Top/auto[m.leaf.t]", &[1.0]),
            ("Top/auto[m.leaf.s]", &[1.0]),
        ],
        &claimed,
    );
}

/// An argument written by path is replaced by a longer path from further
/// out as one written by name is.
#[test]
fn a_longer_path_replaces_an_argument_written_by_path() {
    assert_alike(
        &format!(
            "{LEAVES}structure def MidN {{ sub leaf : LeafTwo }}\n\
             structure def Holder {{ {A_AND_B}  sub m : MidN INNER }}\n\
             structure def Top {{ sub h : Holder {{ m.leaf.t = 1mm  m.leaf.s = 1mm }} }}\n"
        ),
        ["{ leaf.t = self.a  leaf.s = self.b }", ""],
        &[("Top.h.a", THREE), ("Top.h.b", THREE)],
        &[
            ("Top.h/solves", planning(&[&["Holder.a"], &["Holder.b"]])),
            ("Top.h.a", undefined()),
            ("Top.h.b", undefined()),
        ],
    );
    assert_x_decided(
        &format!(
            "structure def MidN {{ sub leaf : Leaf }}\n\
             structure def Holder {{ {X}  sub m : MidN INNER }}\n\
             structure def Top {{ sub h : Holder {{ m.leaf.t = 8mm }} }}\n"
        ),
        ["{ leaf.t = self.x }", ""],
        "Top.h.x",
    );
}

/// One level up: what the replaced argument reads is the instance's own
/// parameter, so what the writer gives that parameter counts for nothing
/// below, and is not tied to what the writer gives by path.
#[test]
fn what_the_writer_gives_a_parameter_only_a_replaced_argument_reads_ties_nothing() {
    assert_alike(
        &format!(
            "{LEAVES}structure def Mid {{ param p : Length = 1mm  sub leaf : LeafTwo INNER }}\n\
             structure def Top {{ {A_AND_B}  sub m : Mid {{ p = self.a  leaf.t = self.b }} }}\n"
        ),
        ["{ t = self.p }", ""],
        &[("Top.a", THREE), ("Top.b", THREE)],
        &[
            ("Top/solves", planning(&[&["Top.a"], &["Top.b"]])),
            ("Top.a", undefined()),
            ("Top.b", undefined()),
        ],
    );
}

/// A reader of the replaced parameter reads the value written further out:
/// a constraint of the definition that wrote the argument, another sub it
/// gives the parameter to, and a constraint in the braces the path itself
/// is written in.
#[test]
fn what_reads_the_replaced_parameter_back_leaves_x_decided() {
    for (mid, given) in [
        (
            "sub leaf : LeafN INNER  constraint self.leaf.t <= 5mm",
            "leaf.t = 8mm",
        ),
        (
            "sub leaf : LeafN INNER  sub other : Leaf { t = self.leaf.t }",
            "leaf.t = 8mm",
        ),
        (
            "sub leaf : LeafN INNER",
            "leaf.t = 8mm  constraint leaf.t <= 5mm",
        ),
    ] {
        assert_x_decided(
            &format!(
                "structure def MidA {{ {X}  {mid} }}\n\
                 structure def Top {{ sub m : MidA {{ {given} }} }}\n"
            ),
            T_FROM_X,
            "Top.m.x",
        );
    }
}

/// Of two arguments one is replaced: `a`, which it read, is decided by its
/// own constraints alone, and `b`, which the other reads, still by the
/// leaf's, on the 4 mm written further out: 6 mm breaks it.
#[test]
fn the_argument_no_path_replaces_still_counts() {
    assert_alike(
        &format!(
            "{LEAVES}structure def Mid {{ {A_AND_B}  sub leaf : LeafTwo INNER }}\n\
             structure def Top {{ sub m : Mid {{ leaf.t = 4mm }} }}\n"
        ),
        ["{ t = self.a  s = self.b }", "{ s = self.b }"],
        &[("Top.m.a", &[4.0, 7.0]), ("Top.m.b", &[4.0, 6.0])],
        &[
            ("Top.m/solves", planning(&[&["Mid.a"], &["Mid.b"]])),
            ("Top.m.a", millimetres(4.0)),
            ("Top.m.b", millimetres(4.0)),
        ],
    );
}

/// The second of two arguments for one parameter in one braces body is
/// replaced by the first (decision D19), by the same rule.
#[test]
fn the_second_of_two_arguments_in_one_body_decides_nothing() {
    assert_x_decided(
        &format!("structure def Top {{ {X}  sub leaf : Leaf INNER }}\n"),
        ["{ t = 8mm  t = self.x }", "{ t = 8mm }"],
        "Top.x",
    );
}

/// A line under a guard replaces nothing, whether its guard holds or not:
/// no rule yet chooses among the two arguments, so the parameter is not
/// built, and what the inner one reads still counts.
#[test]
fn a_line_under_a_guard_leaves_the_inner_argument_counting() {
    for on in [true, false] {
        assert_written(
            &format!(
                "{LEAVES}structure def MidA {{ {X}  sub leaf : Leaf INNER }}\n\
                 structure def Top {{ param on : Bool = {on}  sub m : MidA {{ leaf.t = 8mm where \
                 self.on }} }}\n"
            ),
            T_FROM_X[0],
            &[("Top.m.x", TRIED)],
            &[
                (
                    "Top.m.leaf.t",
                    failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                        Unbuilt::SeveralGuardedArguments,
                    ))),
                ),
                ("Top.m.x", undefined()),
            ],
        );
    }
}
