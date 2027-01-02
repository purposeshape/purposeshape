//! An unknown that reaches a sub's own `auto` by a line of the sub's braces
//! is decided with the sub's own constraints and objectives on that `auto`,
//! whatever the line reads the unknown through: an argument the braces give,
//! or the writer itself, through `self` (docs/prds/solve-on-the-core.md 5.3,
//! "As built (#13214)"). The same line in the sub's own body ties the two
//! alike, and answers the same.
//!
//! Reproduces followup:13156:1343a758e5e87996.

use reify_core::PathStep;
use reify_eval_instances::{
    DecisionAnswer, HostAnswer, ObjectiveLine, ReasonAnswer, TrialStateAnswer, TrialVerdictAnswer,
    Writer,
};
use reify_eval_source::Sense;
use reify_ir::Value;

use crate::ordered_answers::{assert_in_both_orders, candidates, decision_in_either_order, mm};
use crate::scenario_builders::path;
use crate::solving::solve_kinds;

/// The lengths, in millimetres, every unknown is tried at unless a scenario
/// says otherwise.
const TRIED: [f64; 6] = [5.0, 6.0, 7.0, 8.0, 9.0, 10.0];

/// Asserts that `source` decides each unknown `expected` names at the length
/// beside it, in millimetres, where the reference tries each at `tried`.
fn assert_decided(source: &str, tried: &[f64], expected: &[(&str, f64)]) {
    let tried: Vec<Value> = tried.iter().copied().map(mm).collect();
    let lists: Vec<(&str, &[Value])> = expected
        .iter()
        .map(|(unknown, _)| (*unknown, tried.as_slice()))
        .collect();
    let answers: Vec<(&str, HostAnswer)> = expected
        .iter()
        .map(|(unknown, value)| (*unknown, HostAnswer::Value(mm(*value))))
        .collect();
    // Shown where an assertion below fails: which source it is of.
    println!("{source}");
    assert_in_both_orders(
        source,
        "Top",
        &solve_kinds(),
        Some(&candidates(&lists)),
        &answers,
    );
}

/// `LeafU`, whose own lines hold its unknown `w` within 9 mm and choose the
/// least that fits, with `own` beside them.
fn leaf_u(own: &str) -> String {
    format!(
        "structure def LeafU {{ param t : Length = 1mm  param w : Length = auto  \
         constraint w <= 9mm  minimize w  {own} }}\n"
    )
}

/// `Top`, which wants its unknown `u` as large as it can be, from 5 mm, with
/// `sub`.
fn top(sub: &str) -> String {
    format!(
        "structure def Top {{ param u : Length = auto  constraint u >= 5mm  {sub}  maximize u }}\n"
    )
}

/// `w` is at least 1 mm more than `u` and at most 9 mm, so the largest `u` is
/// 8 mm, and the answer is the same whichever way the tie is written.
// Each tie is written `w - 1mm >= t`: in f64, 0.008 + 0.001 > 0.009, so
// `w >= t + 1mm` would turn down 8 mm.
#[test]
fn a_subs_own_bound_holds_the_outer_unknown_its_braces_tie_to_its_unknown() {
    for (own, braces) in [
        ("", "t = self.u  constraint w - 1mm >= t"),
        ("", "constraint w - 1mm >= self.u"),
        ("constraint w - 1mm >= t", "t = self.u"),
    ] {
        assert_decided(
            &format!(
                "{}{}",
                leaf_u(own),
                top(&format!("sub other : LeafU {{ {braces} }}"))
            ),
            &TRIED,
            &[("Top.u", 8.0), ("Top.other.w", 9.0)],
        );
    }
}

/// A sub's `auto` given a value under a guard is an unknown by the source, so
/// the sub's own bound on it counts for the outer unknown tied to it, whether
/// or not the guard holds. Where it holds, `w` is 10 mm, over that bound
/// whatever `u` is, and no value of `u` fits.
#[test]
fn a_subs_own_bound_counts_where_its_unknown_is_given_a_value_under_a_guard() {
    let tried = TRIED.map(mm);
    let lists: [(&str, &[Value]); 2] = [("Top.u", &tried), ("Top.other.w", &tried)];
    for (own, braces) in [
        ("", "constraint w - 1mm >= self.u"),
        ("constraint w - 1mm >= t", "t = self.u"),
    ] {
        let where_on_is = |on: bool| {
            format!(
                "{}{}",
                leaf_u(own),
                top(&format!(
                    "param on : Bool = {on}  \
                     sub other : LeafU {{ w = 10mm where self.on  {braces} }}"
                ))
            )
        };
        assert_decided(
            &where_on_is(false),
            &TRIED,
            &[("Top.u", 8.0), ("Top.other.w", 9.0)],
        );
        let mut bound = path("Top.other").steps().to_vec();
        bound.push(PathStep::Constraint(0));
        assert_eq!(
            decision_in_either_order(&where_on_is(true), &lists, "Top.u"),
            DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
                turned_down: vec![TrialVerdictAnswer {
                    constraint: bound,
                    state: TrialStateAnswer::Violated,
                }],
                inner: None,
            })
        );
    }
}

#[test]
fn a_subs_own_bound_holds_an_unknown_given_to_the_instance_that_writes_the_braces() {
    assert_decided(
        &format!(
            "{}structure def Mid {{ param p : Length = 1mm  \
             sub other : LeafU {{ constraint w - 1mm >= self.p }} }}\n{}",
            leaf_u(""),
            top("sub m : Mid { p = self.u }")
        ),
        &TRIED,
        &[("Top.u", 8.0), ("Top.m.other.w", 9.0)],
    );
}

/// The braces tie `u` to `w`, and `w` to `v`, which alone the sub's own lines
/// bound.
#[test]
fn a_subs_own_bound_holds_the_outer_unknown_through_two_unknowns_of_the_sub() {
    assert_decided(
        &format!(
            "structure def LeafV {{ param w : Length = auto  param v : Length = auto  \
             constraint v <= 9mm  minimize v  minimize w }}\n{}",
            top("sub other : LeafV { constraint w - 1mm >= self.u  constraint v >= w }")
        ),
        &TRIED,
        &[("Top.u", 8.0), ("Top.other.w", 9.0), ("Top.other.v", 9.0)],
    );
}

/// What bounds `w` is a constraint of an instance below the sub, which the
/// sub gives `w`.
#[test]
fn a_bound_in_an_instance_below_the_sub_holds_the_outer_unknown() {
    assert_decided(
        &format!(
            "structure def Q {{ param h : Length = 1mm  constraint h <= 9mm }}\n\
             structure def LeafB {{ param t : Length = 1mm  param w : Length = auto  \
             minimize w  sub inner : Q {{ h = self.w }} }}\n{}",
            top("sub other : LeafB { t = self.u  constraint w - 1mm >= t }")
        ),
        &TRIED,
        &[("Top.u", 8.0), ("Top.other.w", 9.0)],
    );
}

/// No line of `Top` itself chooses between the values of `x`: the objective on
/// the sub's unknown does, for the braces tie the two.
#[test]
fn an_objective_on_a_subs_unknown_decides_the_outer_unknown_its_braces_tie_to_it() {
    for tie in ["t = self.x  constraint w == t", "constraint w == self.x"] {
        assert_decided(
            &format!(
                "structure def LeafA {{ param t : Length = 1mm  param w : Length = auto }}\n\
                 structure def Top {{ param x : Length = auto  constraint x >= 6mm  \
                 sub other : LeafA {{ {tie}  maximize w }} }}\n"
            ),
            &[5.0, 6.0, 7.0, 8.0, 9.0],
            &[("Top.x", 9.0), ("Top.other.w", 9.0)],
        );
    }
}

/// An objective in braces is a line of the instance that writes them. So the
/// `minimize w` of `other`'s braces, used for `u` through the answer of `w`,
/// shares `maximize u`'s rank, and no value of `u` is best for both
/// (docs/solve-specification.md 2.2, "Within a rank").
#[test]
fn an_objective_in_the_braces_that_tie_conflicts_with_its_writers_opposite_one() {
    let tried = TRIED.map(mm);
    let lists: [(&str, &[Value]); 2] = [("Top.u", &tried), ("Top.other.w", &tried)];
    for tie in [
        "t = self.u  constraint w >= t + 1mm",
        "constraint w >= self.u + 1mm",
    ] {
        let source = format!(
            "structure def LeafU {{ param t : Length = 1mm  param w : Length = auto  \
             constraint w <= 9mm }}\n{}",
            top(&format!("sub other : LeafU {{ {tie}  minimize w }}"))
        );
        println!("{source}");
        assert_in_both_orders(
            &source,
            "Top",
            &solve_kinds(),
            Some(&candidates(&lists)),
            &[("Top.u", HostAnswer::Value(Value::Undef))],
        );
        let decision = decision_in_either_order(&source, &lists, "Top.u");
        let DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict {
            rank,
            mut objectives,
        }) = decision
        else {
            panic!("the objectives conflict, not {decision:?}");
        };
        assert_eq!(rank, 0);
        objectives.sort_by(|one, other| one.line.cmp(&other.line));
        assert_eq!(
            objectives,
            [
                ObjectiveLine {
                    writer: Writer::Below(vec![]),
                    line: "maximize u".into(),
                    sense: Sense::Maximize,
                    in_braces_of: None,
                },
                ObjectiveLine {
                    writer: Writer::Below(vec![]),
                    line: "minimize w".into(),
                    sense: Sense::Minimize,
                    in_braces_of: Some(path("Top.other").steps().to_vec()),
                },
            ]
        );
    }
}
