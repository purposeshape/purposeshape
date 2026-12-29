use reify_eval_core::{
    Budget, Builder, Core, Cx, Demand, Kind, KindId, Outcome, OutsideEngine, OutsideFailure,
    Produced, Ref, Step, Store,
};

use super::super::case::{Case, HostEvent, Opening, Then};
use super::super::design::*;
use super::super::expected::Invalid;
use super::super::faulty_logs::{FaultyProbe, TrialsReversed, faulty_design};
use super::super::mismatch::{Mismatch, MismatchKind};
use super::super::reach::{Reach, Shape};
use super::super::seen::Seen;
use super::super::under_probe::{p, three_views};
use super::super::under_r::{counts, evaluate_solve, len_k, warm_solve_meeting_no_view_opener};
use super::super::warm_draws::warm_step;
use super::{check, core_with_probe, toy_core};
use crate::toy;

/// Root scope "r" with a cell "a" over "x" and a cell "b" adding "a"
/// and "y".
fn design() -> Inputs {
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (
            named("r.m"),
            members([
                (step("a"), cell([input("x")])),
                (step("b"), cell([declarer([step("a")]), input("y")])),
            ]),
        ),
        (named("x"), int(1)),
        (named("y"), int(2)),
    ])
}

fn r(steps: &[&str]) -> ModelPath {
    path("r", steps.iter().map(|name| step(name)))
}

fn edit_x(from: usize, x: i64) -> HostEvent {
    HostEvent::Edit {
        from,
        changes: vec![(named("x"), Some(int(x)))],
    }
}

#[test]
fn answers_on_an_edited_snapshot_and_on_the_one_it_came_from_are_checked() {
    let case = Case {
        inputs: design(),
        events: vec![
            HostEvent::Evaluate {
                on: 0,
                paths: vec![r(&["a"]), r(&["b"])],
                budget: None,
                then: Then::End,
            },
            edit_x(0, 5),
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&["b"])],
                budget: None,
                then: Then::End,
            },
            HostEvent::Evaluate {
                on: 0,
                paths: vec![r(&["b"]), r(&[])],
                budget: None,
                then: Then::Leave,
            },
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.checked_on(0) > 0, "{reach:?}");
    assert!(reach.checked_on(1) > 0, "{reach:?}");
    assert_eq!(reach.answered(), 4, "a, b and the root on 0, b on 1");
    assert_eq!(reach.order_compared(), reach.answered(), "{reach:?}");
}

/// Model A of the catalogue (leaf ξ₂): root scope "r" with x = g + 1, a
/// cell over the input g and the constant 1, and y = x * 2, a cell of two
/// terms of x; nothing reads the input u.
fn model_a() -> Inputs {
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (
            named("r.m"),
            members([
                (step("x"), cell([input("g"), constant(int(1))])),
                (
                    step("y"),
                    cell([declarer([step("x")]), declarer([step("x")])]),
                ),
            ]),
        ),
        (named("g"), int(1)),
        (named("u"), int(0)),
    ])
}

fn evaluate_on(on: usize, paths: Vec<ModelPath>, then: Then) -> HostEvent {
    HostEvent::Evaluate {
        on,
        paths,
        budget: None,
        then,
    }
}

fn set(from: usize, name: &str, value: i64) -> HostEvent {
    HostEvent::Edit {
        from,
        changes: vec![(named(name), Some(int(value)))],
    }
}

#[test]
fn a_path_dropped_from_a_live_demand_and_edited_is_answered_afresh_and_checked() {
    let case = Case {
        inputs: model_a(),
        events: vec![
            evaluate_on(0, vec![r(&["x"]), r(&["y"])], Then::Leave),
            HostEvent::Replace {
                of: 0,
                paths: vec![r(&["x"])],
            },
            set(0, "g", 5),
            evaluate_on(1, vec![r(&["x"])], Then::Leave),
            evaluate_on(1, vec![r(&["y"])], Then::Leave),
            set(1, "u", 2),
            evaluate_on(2, vec![r(&["y"])], Then::End),
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.checked_on(1) > 0, "{reach:?}");
    assert!(reach.checked_on(2) > 0, "{reach:?}");
}

/// Model A: a request for x and y left live on snapshot 0 has its demand
/// replaced by x alone; then a request for `beside` is left live there, g
/// is edited from 0, and the first request on the edit demands y.
fn dropped_then_demanded_again(beside: Vec<ModelPath>) -> Case {
    Case {
        inputs: model_a(),
        events: vec![
            evaluate_on(0, vec![r(&["x"]), r(&["y"])], Then::Leave),
            HostEvent::Replace {
                of: 0,
                paths: vec![r(&["x"])],
            },
            evaluate_on(0, beside, Then::Leave),
            set(0, "g", 5),
            evaluate_on(1, vec![r(&["y"])], Then::End),
        ],
    }
}

#[test]
fn a_dropped_path_whose_read_was_edited_demanded_first_on_the_edit_is_counted() {
    let case = dropped_then_demanded_again(vec![r(&["x"])]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.checked_on(1) > 0, "{reach:?}");
    let shape = Shape::DroppedEditedDemandedAgain;
    assert!(reach.count(shape) > 0, "{reach:?}");
}

#[test]
fn a_dropped_path_another_live_request_still_keeps_is_not_counted() {
    let case = dropped_then_demanded_again(vec![r(&["y"])]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.checked_on(1) > 0, "{reach:?}");
    assert_eq!(
        reach.count(Shape::DroppedEditedDemandedAgain),
        0,
        "{reach:?}"
    );
}

/// Model A: a request for x left live, whose demand `replace` then
/// replaces, as the Evaluate at event 0 ending as `then`.
fn replaced_after(then: Then, replace: Vec<ModelPath>) -> Case {
    Case {
        inputs: model_a(),
        events: vec![
            evaluate_on(0, vec![r(&["x"])], then),
            HostEvent::Replace {
                of: 0,
                paths: replace,
            },
        ],
    }
}

#[test]
fn a_path_added_to_a_live_request_s_demand_is_told_and_checked() {
    let unreplaced = Case {
        inputs: model_a(),
        events: vec![evaluate_on(0, vec![r(&["x"])], Then::Leave)],
    };
    let before = check(&unreplaced, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let case = replaced_after(Then::Leave, vec![r(&["x"]), r(&["y"])]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(
        reach.answered(),
        before.answered() + 1,
        "y is told after the Replace and checked: {reach:?}"
    );
    assert!(
        reach.count(Shape::ReplacedDemandGainedPath) > 0,
        "{reach:?}"
    );
}

#[test]
fn replacing_the_demand_of_a_request_its_event_ended_does_nothing() {
    let unreplaced = Case {
        inputs: model_a(),
        events: vec![evaluate_on(0, vec![r(&["x"])], Then::End)],
    };
    let before = check(&unreplaced, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let case = replaced_after(Then::End, vec![r(&["y"])]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.answered(), before.answered(), "{reach:?}");
    assert_eq!(reach.count(Shape::ReplacedDemandGainedPath), 0, "{reach:?}");
}

fn driven_then_edited(then: Then) -> Case {
    Case {
        inputs: design(),
        events: vec![
            HostEvent::Drive {
                on: 0,
                paths: vec![r(&["b"])],
                turns: 0,
                then,
            },
            edit_x(0, 5),
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&["b"])],
                budget: None,
                then: Then::End,
            },
        ],
    }
}

#[test]
fn a_request_left_live_unfinished_is_answered_and_checked_after_later_events() {
    let case = driven_then_edited(Then::Leave);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.count(Shape::LeftLiveAnswer) > 0, "{reach:?}");
}

#[test]
fn a_request_ended_unfinished_is_owed_no_answer() {
    let case = driven_then_edited(Then::End);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.count(Shape::DriveZeroEnded) > 0, "{reach:?}");
}

/// Root scope "r" holding the solve s of the int unknown n and the
/// flag unknown f, whose constraints are the member m of the guard g
/// on f, the element [2] of the collection col counting n, the call p
/// over n and the cell k, n - 3, which fails the first candidate's
/// trial; beside the solve `none` of a problem with no candidate.
fn solve_design() -> Inputs {
    let s = || declarer([step("s")]);
    let unknowns = [declarer([step("n")]), declarer([step("f")])];
    let constraints = [
        declarer([step("g"), step("m")]),
        declarer([step("col"), index(2)]),
        declarer([step("p")]),
        declarer([step("k")]),
    ];
    let held = members([
        (step("s"), solve(input("problem"), unknowns, constraints)),
        (step("n"), solved_int(s(), 0)),
        (step("f"), solved_flag(s(), 1)),
        (step("g"), guard(declarer([step("f")]), "g.m")),
        (step("col"), collection(declarer([step("n")]), input("el"))),
        (step("p"), call([declarer([step("n")])], input("calls"))),
        (step("k"), cell([declarer([step("n")]), input("minus")])),
        (step("none"), solve(input("empty"), [], [])),
    ]);
    let candidates = [(2, false), (3, true)].map(|(n, f)| vec![Part::Int(n), Part::Flag(f)]);
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (named("g.m"), members([(step("m"), cell([input("one")]))])),
        (named("el"), declaration(cell([]))),
        (
            named("calls"),
            calls_value([site(&[1], false, 0, cell([]))]),
        ),
        (named("minus"), int(-3)),
        (named("one"), int(1)),
        (named("problem"), problem(candidates, 4)),
        (named("empty"), problem([], 0)),
    ])
}

fn evaluate(paths: Vec<ModelPath>, budget: Option<u64>) -> HostEvent {
    HostEvent::Evaluate {
        on: 0,
        paths,
        budget,
        then: Then::End,
    }
}

/// Two requests opened together on `design`, r/b in both demands, at two
/// priorities: the first asks for r/a too, and the second within `budget`
/// paths.
fn together_for_b(second_on: usize, budget: Option<u64>) -> HostEvent {
    HostEvent::Together {
        first: Opening {
            on: 0,
            paths: vec![(r(&["b"]), 0), (r(&["a"]), 0)],
            budget: None,
        },
        second: Opening {
            on: second_on,
            paths: vec![(r(&["b"]), 2)],
            budget,
        },
        then: Then::End,
    }
}

fn reach_of(events: Vec<HostEvent>) -> Reach {
    let case = Case {
        inputs: design(),
        events,
    };
    check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
}

#[test]
fn two_requests_opened_together_are_each_checked_and_their_shapes_counted() {
    let on_one = reach_of(vec![together_for_b(0, None)]);
    assert_eq!(on_one.checked_on(0), 3, "a and b to one, b to the other");
    for (shape, count) in [
        (Shape::TogetherSharedPath, 1),
        (Shape::TogetherAtTwoPriorities, 1),
        (Shape::TogetherOnAnEdit, 0),
        (Shape::OneOfTwoEndedByBudget, 0),
    ] {
        assert_eq!(on_one.count(shape), count, "{shape:?}: {on_one:?}");
    }

    let on_an_edit = reach_of(vec![edit_x(0, 5), together_for_b(1, None)]);
    assert!(on_an_edit.checked_on(1) > 0, "{on_an_edit:?}");
    for (shape, count) in [
        (Shape::TogetherOnAnEdit, 1),
        (Shape::Inherited, 1),
        (Shape::TogetherSharedPath, 0),
    ] {
        assert_eq!(on_an_edit.count(shape), count, "{shape:?}: {on_an_edit:?}");
    }
}

/// b alone needs three paths: r, r/b and r/a. r is worked out as the first
/// request is opened, and r/a for that request's own demand of it, before
/// b reads it. So the second request, for b, is charged for r/b alone: it
/// is answered within one path, below the least a fresh core needs, which
/// is no mismatch, and is ended within none, the first being answered.
#[test]
fn a_request_beside_another_may_be_answered_below_what_its_demand_needs_alone() {
    let within = reach_of(vec![together_for_b(0, Some(1))]);
    assert_eq!(within.count(Shape::AnsweredWithinBudget), 1, "{within:?}");
    assert_eq!(within.count(Shape::OneOfTwoEndedByBudget), 0, "{within:?}");

    let below = reach_of(vec![together_for_b(0, Some(0))]);
    assert_eq!(below.count(Shape::EndedByBudget), 1, "{below:?}");
    assert_eq!(below.count(Shape::OneOfTwoEndedByBudget), 1, "{below:?}");
}

/// A request left live and given no turn waits while a second is opened
/// and ended.
#[test]
fn a_request_ended_while_another_waits_is_counted() {
    let drive = |then| HostEvent::Drive {
        on: 0,
        paths: vec![r(&["b"])],
        turns: 0,
        then,
    };
    let reach = reach_of(vec![drive(Then::Leave), drive(Then::End)]);
    assert_eq!(reach.count(Shape::EndedWhileAnotherWaits), 1, "{reach:?}");
    let alone = reach_of(vec![drive(Then::End)]);
    assert_eq!(alone.count(Shape::EndedWhileAnotherWaits), 0, "{alone:?}");
}

#[test]
fn a_solve_over_a_cell_a_guard_a_collection_and_a_call_is_checked_and_each_trial_shape_counted() {
    let paths = vec![r(&["s"]), r(&["n"]), r(&["f"]), r(&["none"])];
    let case = Case {
        inputs: solve_design(),
        events: vec![evaluate(paths, None)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shapes = [
        Shape::SolveValue,
        Shape::SolveFoundNoCandidate,
        Shape::SolvedPart,
        Shape::TrialReachedCell,
        Shape::TrialReachedGuard,
        Shape::TrialReachedCollection,
        Shape::TrialReachedCall,
        Shape::TrialChangedGuard,
        Shape::TrialChangedCount,
    ];
    for shape in shapes {
        assert!(reach.count(shape) > 0, "{shape:?}: {reach:?}");
    }
}

/// Root scope "r" holding the probe p over the unknown u, a cell over
/// "u0" = 2, trying u = 1, then u left absent, then unassigned, and
/// reading u, a cell over u and "i0" = 7, and the element [0] of the
/// collection col counting u; beside the toy solve s over the solved int
/// part n, trying n left unassigned, then absent, then 2, whose
/// constraint is the cell k over n. k is blocked under the failure and
/// holds under absent, so s decides its second candidate.
fn unassigned_parts_design() -> Inputs {
    let held = members([
        (step("u"), cell([input("u0")])),
        (step("over_u_i"), cell([declarer([step("u")]), input("i0")])),
        (step("col"), collection(declarer([step("u")]), input("el"))),
        (
            step("p"),
            probe(
                input("probe_problem"),
                [declarer([step("u")])],
                [
                    declarer([step("u")]),
                    declarer([step("over_u_i")]),
                    declarer([step("col"), index(0)]),
                ],
            ),
        ),
        (
            step("s"),
            solve(
                input("problem"),
                [declarer([step("n")])],
                [declarer([step("k")])],
            ),
        ),
        (step("n"), solved_int(declarer([step("s")]), 0)),
        (step("k"), cell([declarer([step("n")])])),
    ]);
    let probed = [
        vec![Part::Int(1)],
        vec![Part::Absent],
        vec![Part::Unassigned],
    ];
    let solved = [
        vec![Part::Unassigned],
        vec![Part::Absent],
        vec![Part::Int(2)],
    ];
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (named("el"), declaration(cell([input("i0")]))),
        (named("u0"), int(2)),
        (named("i0"), int(7)),
        (named("probe_problem"), problem(probed, 3)),
        (named("problem"), problem(solved, 1)),
    ])
}

/// The check judges the flags against the reference's trace as it always
/// does; this test asserts none of them by itself.
#[test]
fn a_probe_and_a_solve_supposing_absent_and_the_failure_are_checked_and_each_shape_counted() {
    let paths = vec![r(&["p"]), r(&["s"]), r(&["n"])];
    let case = Case {
        inputs: unassigned_parts_design(),
        events: vec![evaluate(paths, None)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shapes = [
        Shape::ProbeTrialSupposedAbsent,
        Shape::ProbeTrialSupposedUnassigned,
        Shape::SolveTrialSupposedAbsent,
        Shape::SolveTrialSupposedUnassigned,
    ];
    for shape in shapes {
        assert!(reach.count(shape) > 0, "{shape:?}: {reach:?}");
    }
}

/// Root scope "r" holding the solve s of the int unknown n over the
/// candidates n = 1 and n = 4, whose one constraint is the cell k:
/// `k`.
fn one_unknown_solve(k: Decl) -> Inputs {
    let held = members([
        (
            step("s"),
            solve(
                input("problem"),
                [declarer([step("n")])],
                [declarer([step("k")])],
            ),
        ),
        (step("n"), solved_int(declarer([step("s")]), 0)),
        (step("k"), k),
    ]);
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (named("minus"), int(-3)),
        (
            named("problem"),
            problem([1, 4].map(|n| vec![Part::Int(n)]), 1),
        ),
    ])
}

#[test]
fn a_solve_whose_trials_reach_their_own_solve_is_checked() {
    let case = Case {
        inputs: one_unknown_solve(cell([declarer([step("s")])])),
        events: vec![evaluate(vec![r(&["s"]), r(&["k"]), r(&["n"])], None)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.count(Shape::Cycle) > 0, "{reach:?}");
    assert!(reach.count(Shape::BlockedBy) > 0, "{reach:?}");
}

/// On a cold store the snapshot resolves r and r/s, and each of the two
/// trials r, r/k and the supposed r/n: eight paths, which a budget of
/// seven cannot hold and one of eight does. Found in the store after an
/// unrelated edit, the solve resolves r and r/s, and r in the view that
/// checks what its trials rested on: three paths, which a budget of
/// three holds, though a fresh reference resolves eight.
#[test]
fn a_budgeted_request_for_a_solve_is_judged_with_the_trials_resolutions() {
    let k = cell([declarer([step("n")]), input("minus")]);
    for (budget, shape) in [(7, Shape::EndedByBudget), (8, Shape::AnsweredWithinBudget)] {
        let case = Case {
            inputs: one_unknown_solve(k.clone()),
            events: vec![evaluate(vec![r(&["s"])], Some(budget))],
        };
        let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
        assert_eq!(reach.count(shape), 1, "budget {budget}: {reach:?}");
    }
    let case = Case {
        inputs: one_unknown_solve(k),
        events: vec![
            evaluate(vec![r(&["s"])], None),
            HostEvent::Edit {
                from: 0,
                changes: vec![(named("unrelated"), Some(int(1)))],
            },
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&["s"])],
                budget: Some(3),
                then: Then::End,
            },
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::AnsweredWithinBudget), 1, "{reach:?}");
}

/// Root scope "r" holding the solve s of the int unknown n over the
/// candidates n = 1 and n = 4, whose one constraint is the cell k: n,
/// the cell z and the input "w" added. z adds the member v, 2, of the
/// guard g on the input "flag", then n, so it reads n only while "flag"
/// reads true; it reads false, and "w" reads -3, so the solve is n = 4.
fn solve_resting_on_z_and_w() -> Inputs {
    let held = members([
        (
            step("s"),
            solve(
                input("problem"),
                [declarer([step("n")])],
                [declarer([step("k")])],
            ),
        ),
        (step("n"), solved_int(declarer([step("s")]), 0)),
        (
            step("k"),
            cell([declarer([step("n")]), declarer([step("z")]), input("w")]),
        ),
        (
            step("z"),
            cell([declarer([step("g"), step("v")]), declarer([step("n")])]),
        ),
        (step("g"), guard(input("flag"), "g.m")),
    ]);
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (
            named("g.m"),
            members([(step("v"), cell([constant(int(2))]))]),
        ),
        (named("flag"), flag(false)),
        (named("w"), int(-3)),
        (
            named("problem"),
            problem([1, 4].map(|n| vec![Part::Int(n)]), 1),
        ),
    ])
}

/// The solve of `solve_resting_on_z_and_w` evaluated, then evaluated
/// again on the snapshot `changes` make of it.
fn solve_after_edit(changes: Vec<(Key, Option<Val>)>) -> Reach {
    let case = Case {
        inputs: solve_resting_on_z_and_w(),
        events: vec![
            evaluate(vec![r(&["s"])], None),
            HostEvent::Edit { from: 0, changes },
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&["s"]), r(&["n"])],
                budget: None,
                then: Then::End,
            },
        ],
    };
    check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
}

/// Root scope "r" holding a warm-started solve s of the int unknown n over
/// the candidates n = 0, 1 and 2, whose one constraint is the cell k, n
/// plus the input "off" set to `off`.
fn warm_solve_over_off(off: i64) -> Inputs {
    let read = |name: &str| declarer([step(name)]);
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (
            named("r.m"),
            members([
                (
                    step("s"),
                    warm_solve(input("problem"), [read("n")], [read("k")]),
                ),
                (step("n"), solved_int(read("s"), 0)),
                (step("k"), cell([read("n"), input("off")])),
            ]),
        ),
        (named("off"), int(off)),
        (
            named("problem"),
            problem((0..3).map(|n| vec![Part::Int(n)]), 1),
        ),
    ])
}

/// The warm-started solve answers n = 1 cold with "off" at -1; with "off"
/// at 0 it tries n = 1 first, which holds, though the cold solve answers
/// n = 0; with "off" back at -1, beside an input nothing reads, the first
/// answer is found again. Each is checked, the solved part against the
/// solution handed to the reference, and each shape counted.
#[test]
fn a_warm_started_solve_varied_and_found_again_after_a_revert_is_checked_and_counted() {
    let demand = || vec![r(&["s"]), r(&["n"])];
    let on = |on| HostEvent::Evaluate {
        on,
        paths: demand(),
        budget: None,
        then: Then::End,
    };
    let reverted = HostEvent::Edit {
        from: 1,
        changes: vec![
            (named("off"), Some(int(-1))),
            (named("unread"), Some(int(1))),
        ],
    };
    let case = Case {
        inputs: warm_solve_over_off(-1),
        events: vec![on(0), set(0, "off", 0), on(1), reverted, on(2)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let counts = [
        (Shape::WarmSolveVaried, 1),
        (Shape::WarmSolveFoundAgain, 1),
        (Shape::HandedWarmSolveRead, 3),
    ];
    for (shape, count) in counts {
        assert_eq!(reach.count(shape), count, "{shape:?}: {reach:?}");
    }
}

/// Shrunk from seed 38 of G0 with warm-started solves (leaf π, step-12):
/// the outer solve of a nested group, warm-started, runs cold on snapshot
/// 0, given nothing, and claims its result deterministic; on snapshot 1,
/// where the inner solve answers otherwise, it starts from snapshot 0's
/// solution. A core asked latest first, handed only the warm results not
/// claimed deterministic, warm-started snapshot 0 from snapshot 1's answer
/// and answered n otherwise: the order check is handed every result of
/// the warm kinds, the cold first one included. The fault was the test
/// bed's, not the core's.
#[rustfmt::skip]
#[test]
fn a_warm_solve_that_ran_cold_first_is_handed_to_the_order_check() {
    let case = Case {
        inputs: inputs([
            (root("r0"), declaration(scope("s7"))),
            (named("f6"), flag(true)),
            (named("nest.held7"), members([(step("c"), cell([declarer([step("k")]), input("nest.offset5")])), (step("inner"), solve(input("nest.problem6"), [declarer([step("k")])], [declarer([step("c")])])), (step("k"), solved_int(declarer([step("inner")]), 0))])),
            (named("nest.members11"), members([(step("d"), scope("nest.held7")), (step("defer"), cell([declarer([step("n")]), declarer([step("d"), step("k")]), input("nest.offset9")])), (step("n"), solved_int(declarer([step("solve")]), 0)), (step("solve"), warm_solve(input("nest.problem10"), [declarer([step("n")])], [declarer([step("defer")])]))])),
            (named("nest.offset5"), int(-2)),
            (named("nest.offset9"), int(-4)),
            (named("nest.problem10"), problem([vec![Part::Int(2)], vec![Part::Int(4)]], 1)),
            (named("nest.problem6"), problem([vec![Part::Int(1)], vec![Part::Int(2)]], 1)),
            (named("s7"), members([(step("m1"), guard(input("f6"), "s9"))])),
            (named("s9"), members([(reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), scope("nest.members11"))])),
        ]),
        events: vec![
            HostEvent::Evaluate { on: 0, paths: vec![path("r0", [step("m1"), reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), step("n")])], budget: None, then: Then::End },
            HostEvent::Edit { from: 0, changes: vec![(named("nest.offset5"), Some(int(0)))] },
            HostEvent::Evaluate { on: 1, paths: vec![path("r0", [step("m1"), reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), step("solve")])], budget: None, then: Then::End },
        ],
    };
    if let Err(mismatch) = check(&case, &toy_core) { panic!("{mismatch}") }
}

/// With "w" at 0, k reads another content for the input w, which its
/// trials rested on: the solve runs again, and is n = 1.
#[test]
fn an_edit_to_an_input_a_trial_read_beside_the_unknown_is_counted_as_a_member_changed() {
    let reach = solve_after_edit(vec![(named("w"), Some(int(0)))]);
    assert_eq!(reach.count(Shape::RestedOnMemberChanged), 1, "{reach:?}");
    assert_eq!(reach.count(Shape::RestedOnUnchanged), 0, "{reach:?}");
    assert_eq!(
        reach.count(Shape::RestedOnMemberCameToDepend),
        0,
        "{reach:?}"
    );
    assert_eq!(reach.count(Shape::SolveFoundInStore), 0, "{reach:?}");
}

/// An input nothing reads: the trials rested on the same members, and
/// the solve is found in the store.
#[test]
fn an_edit_outside_what_the_trials_read_is_counted_unchanged_and_found_in_the_store() {
    let reach = solve_after_edit(vec![(named("unrelated"), Some(int(1)))]);
    assert_eq!(reach.count(Shape::RestedOnUnchanged), 1, "{reach:?}");
    assert_eq!(reach.count(Shape::RestedOnMemberChanged), 0, "{reach:?}");
    assert_eq!(
        reach.count(Shape::RestedOnMemberCameToDepend),
        0,
        "{reach:?}"
    );
    assert_eq!(reach.count(Shape::SolveFoundInStore), 1, "{reach:?}");
}

/// With "flag" true, z, a member while it read only the absent v,
/// reads n under each trial: the solve runs again, and is n = 1.
#[test]
fn an_edit_after_which_a_member_reads_the_unknown_is_counted_as_a_member_come_to_depend() {
    let reach = solve_after_edit(vec![(named("flag"), Some(flag(true)))]);
    assert_eq!(
        reach.count(Shape::RestedOnMemberCameToDepend),
        1,
        "{reach:?}"
    );
    assert_eq!(reach.count(Shape::RestedOnUnchanged), 0, "{reach:?}");
    assert_eq!(reach.count(Shape::SolveFoundInStore), 0, "{reach:?}");
}

/// Root scope "r" over "r.m", holding a scope per entry of `arguments`
/// over the one members source "shared.m", each binding "argument" to
/// its value. "shared.m" holds the solve s of the int unknown n over
/// the candidates 0 to 10, whose one constraint is the cell k: n, the
/// passed argument and -10. So an instance binding 5 solves n = 5, and
/// one binding 2 solves n = 8.
fn sibling_instances(arguments: &[(&str, i64)]) -> Inputs {
    let instances = arguments.iter().map(|(name, argument)| {
        let mut instance = scope("shared.m");
        let bound = constant(int(*argument));
        instance.bindings.insert(String::from("argument"), bound);
        (step(name), instance)
    });
    let k = cell([
        declarer([step("n")]),
        passed("argument", []),
        constant(int(-10)),
    ]);
    let shared = members([
        (
            step("s"),
            solve(
                input("problem"),
                [declarer([step("n")])],
                [declarer([step("k")])],
            ),
        ),
        (step("n"), solved_int(declarer([step("s")]), 0)),
        (step("k"), k),
    ]);
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), members(instances)),
        (named("shared.m"), shared),
        (
            named("problem"),
            problem((0..=10).map(|n| vec![Part::Int(n)]), 1),
        ),
    ])
}

#[test]
fn a_solve_at_a_sibling_instance_declared_otherwise_is_counted_after_an_earlier_request() {
    let on_one_snapshot = Case {
        inputs: sibling_instances(&[("a1", 5), ("a2", 2)]),
        events: vec![
            evaluate(vec![r(&["a1", "s"])], None),
            evaluate(vec![r(&["a2", "s"])], None),
        ],
    };
    let reach = check(&on_one_snapshot, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shape = Shape::SolveAtSiblingDeclaredOtherwise;
    assert_eq!(reach.count(shape), 1, "on one snapshot: {reach:?}");
    let across_an_edit = Case {
        inputs: sibling_instances(&[("a1", 5), ("a2", 2)]),
        events: vec![
            evaluate(vec![r(&["a1", "s"])], None),
            HostEvent::Edit {
                from: 0,
                changes: vec![(named("unrelated"), Some(int(1)))],
            },
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&["a2", "s"])],
                budget: None,
                then: Then::End,
            },
        ],
    };
    let reach = check(&across_an_edit, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(shape), 1, "across an edit: {reach:?}");
}

/// One request demands both: they run concurrently, so neither lookup
/// meets the other's record.
#[test]
fn sibling_instances_demanded_in_one_request_are_not_counted() {
    let case = Case {
        inputs: sibling_instances(&[("a1", 5), ("a2", 2)]),
        events: vec![evaluate(vec![r(&["a1", "s"]), r(&["a2", "s"])], None)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shape = Shape::SolveAtSiblingDeclaredOtherwise;
    assert_eq!(reach.count(shape), 0, "{reach:?}");
}

#[test]
fn a_sibling_instance_declared_alike_is_not_counted() {
    let case = Case {
        inputs: sibling_instances(&[("a1", 5), ("a3", 5)]),
        events: vec![
            evaluate(vec![r(&["a1", "s"])], None),
            evaluate(vec![r(&["a3", "s"])], None),
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shape = Shape::SolveAtSiblingDeclaredOtherwise;
    assert_eq!(reach.count(shape), 0, "{reach:?}");
}

#[test]
fn a_ring_is_counted_at_its_nodes_and_at_a_path_that_waited_on_it() {
    let case = Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("a"), cell([declarer([step("b")])])),
                    (step("b"), cell([declarer([step("a")])])),
                    (step("c"), cell([declarer([step("c"), step("x")])])),
                ]),
            ),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![r(&["a"]), r(&["b"]), r(&["c", "x"])],
            budget: None,
            then: Then::End,
        }],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(reach.count(Shape::Cycle) > 0, "{reach:?}");
    assert!(reach.count(Shape::CycleThroughStructure) > 0, "{reach:?}");
}

#[test]
fn limit_failures_a_cell_blocked_by_one_and_an_edit_of_a_limit_are_counted() {
    let case = Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("c"), collection(input("two"), input("e"))),
                    (step("p"), picker(input("one"), declarer([step("c")]))),
                ]),
            ),
            (named("two"), int(2)),
            (named("one"), int(1)),
            (named("e"), declaration(cell([]))),
            (depth_limit(), bound(1)),
        ]),
        events: vec![
            HostEvent::Evaluate {
                on: 0,
                paths: vec![r(&["p"]), path("r", [step("c"), index(0)])],
                budget: None,
                then: Then::End,
            },
            HostEvent::Edit {
                from: 0,
                changes: vec![(children_limit(), Some(bound(1)))],
            },
            HostEvent::Evaluate {
                on: 1,
                paths: vec![r(&[]), r(&["p"])],
                budget: None,
                then: Then::End,
            },
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shapes = [
        Shape::TooDeep,
        Shape::BlockedByLimit,
        Shape::LimitEdited,
        Shape::TooManyChildren,
    ];
    for shape in shapes {
        assert!(reach.count(shape) > 0, "{shape:?}: {reach:?}");
    }
}

#[test]
fn a_call_its_children_in_a_loop_and_on_each_branch_are_counted() {
    let calls = calls_value([
        site(&[1], true, 0, cell([])),
        site(&[2], false, 1, cell([])),
    ]);
    let over = |flag| when(call([input("x")], input("k")), input(flag));
    let case = Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([(step("p"), over("on")), (step("q"), over("off"))]),
            ),
            (named("k"), calls),
            (named("x"), int(3)),
            (named("on"), flag(true)),
            (named("off"), flag(false)),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![
                r(&["p"]),
                path("r", [step("p"), call_step(&[1], Some(0))]),
                path("r", [step("p"), call_step(&[2], None)]),
                path("r", [step("q"), call_step(&[1], Some(0))]),
            ],
            budget: None,
            then: Then::End,
        }],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    let shapes = [
        (Shape::CallValue, 1),
        (Shape::BodyDeclaredChild, 2),
        (Shape::ChildDeclaredInLoop, 1),
        (Shape::ChildOnTakenBranch, 2),
        (Shape::ChildOnUntakenBranch, 1),
    ];
    for (shape, count) in shapes {
        assert_eq!(reach.count(shape), count, "{shape:?}: {reach:?}");
    }
}

/// Root scope "r1" whose one member is a call over "i2" with two
/// looping sites, the second declaring a call: demanding the first
/// site's child, with `budget`, as G0 found at seed 1362.
fn child_demanded_before_its_call_ran(budget: u64) -> Case {
    let sites = calls_value([
        site(&[2, 7], true, -2, cell([constant(int(0)), input("i4")])),
        site(&[1], true, 2, call([constant(int(0))], input("k9"))),
    ]);
    Case {
        inputs: inputs([
            (root("r1"), declaration(scope("s7"))),
            (named("i2"), int(0)),
            (named("k8"), sites),
            (
                named("s7"),
                members([(step("m0"), call([input("i2")], input("k8")))]),
            ),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![path("r1", [step("m0"), call_step(&[2, 7], Some(0))])],
            budget: Some(budget),
            then: Then::End,
        }],
    }
}

/// The child is answered once r1, its call and the child are resolved.
/// The call is dropped once it has declared the child, so its second
/// child is never resolved, and a budget of three is enough.
#[test]
fn a_child_demanded_before_its_call_ran_is_answered_within_the_paths_up_to_it() {
    let case = child_demanded_before_its_call_ran(3);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::AnsweredWithinBudget), 1, "{reach:?}");
}

/// `child_demanded_before_its_call_ran`'s design with a member cell
/// "m1" reading the call's first child: demanding the cell, with
/// `budget`.
fn cell_reading_a_child_before_its_call_ran(budget: u64) -> Case {
    let mut case = child_demanded_before_its_call_ran(budget);
    let reader = cell([declarer([step("m0"), call_step(&[2, 7], Some(0))])]);
    let Some(Val::Members(members)) = case.inputs.get_mut(&named("s7")) else {
        unreachable!("the design's root scope holds its members at s7")
    };
    members.insert(step("m1"), reader);
    let HostEvent::Evaluate { paths, .. } = &mut case.events[0] else {
        unreachable!("the case evaluates once")
    };
    *paths = vec![path("r1", [step("m1")])];
    case
}

/// The cell is answered once r1, the cell, the call and its first
/// child are resolved. The call is dropped once it has declared the
/// child, so its second child is never resolved, and a budget of four
/// is enough while one of three is not (found while tightening the
/// budget check).
#[test]
fn a_cell_reading_a_child_before_its_call_ran_is_answered_within_the_paths_up_to_it() {
    let case = cell_reading_a_child_before_its_call_ran(4);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::AnsweredWithinBudget), 1, "{reach:?}");
    let case = cell_reading_a_child_before_its_call_ran(3);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::EndedByBudget), 1, "{reach:?}");
}

#[test]
fn a_child_whose_own_paths_exceed_the_budget_ends_the_first_request() {
    let case = child_demanded_before_its_call_ran(2);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::EndedByBudget), 1, "{reach:?}");
}

/// Root scope "r": a call "m0" over "i" whose one site [1] declares a
/// plain cell, a cell "m2" reading the cell "m3" and then the call, and
/// "m3", a cell over "i". One request for m0's child and m2, with
/// `budget`.
fn dropped_and_wanted_again(budget: u64) -> Case {
    let m2 = cell([declarer([step("m3")]), declarer([step("m0")])]);
    Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("m0"), call([input("i")], input("k"))),
                    (step("m2"), m2),
                    (step("m3"), cell([input("i")])),
                ]),
            ),
            (named("i"), int(1)),
            (named("k"), calls_value([site(&[1], false, 0, cell([]))])),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![path("r", [step("m0"), call_step(&[1], None)]), r(&["m2"])],
            budget: Some(budget),
            then: Then::End,
        }],
    }
}

/// What a toy core counts answering `case`'s one request with no
/// budget: the paths it resolved and the call bodies it started.
fn resolved_and_call_runs_unbounded(case: &Case) -> (u64, u64) {
    let HostEvent::Evaluate { paths, .. } = &case.events[0] else {
        unreachable!("the case evaluates once")
    };
    let mut core = toy_core(
        Store::default(),
        &toy::World::default(),
        &toy::Faults::default(),
    );
    let snapshot = core.snapshot(to_core(&case.inputs));
    let demand = Demand::of(paths.iter().map(ModelPath::to_core));
    let request = core.evaluate(&snapshot, demand, Budget::unlimited());
    core.run();
    core.end(request);
    let counters = core.counters();
    (counters.paths_resolved(), counters.body_runs(toy::Call::ID))
}

/// The reference resolves five paths: r, m0, its child, m2 and m3. The
/// core reaches m0's child before m2 reads m0, so it drops m0 there and
/// resolves it again for m2: six, with m0's body run twice. So a budget
/// of five may end the request, and one of six answers it.
#[test]
fn a_call_dropped_and_wanted_again_in_one_request_needs_one_resolution_more() {
    assert_eq!(
        resolved_and_call_runs_unbounded(&dropped_and_wanted_again(5)),
        (6, 2),
        "this test's premise moved, not the budget check: it needs the core's order \
         of work to reach m0's child, dropping m0, before m2 reads m0"
    );
    let case = dropped_and_wanted_again(5);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::EndedByBudget), 1, "{reach:?}");
    let case = dropped_and_wanted_again(6);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::AnsweredWithinBudget), 1, "{reach:?}");
}

/// Root cell "c" over two inputs, evaluated with `budgets` in turn.
fn sum_of_two_within(budgets: &[Option<u64>]) -> Case {
    let evaluate = |budget| HostEvent::Evaluate {
        on: 0,
        paths: vec![path("c", [])],
        budget,
        then: Then::End,
    };
    Case {
        inputs: inputs([
            (root("c"), declaration(cell([input("a"), input("b")]))),
            (named("a"), int(2)),
            (named("b"), int(3)),
        ]),
        events: budgets.iter().copied().map(evaluate).collect(),
    }
}

#[test]
fn a_request_the_core_ends_by_its_budget_is_owed_no_answer() {
    let case = sum_of_two_within(&[Some(0)]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::EndedByBudget), 1, "{reach:?}");
    assert_eq!(reach.answered(), 0, "{reach:?}");
}

#[test]
fn a_request_within_its_budget_is_answered() {
    let case = sum_of_two_within(&[Some(1)]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::AnsweredWithinBudget), 1, "{reach:?}");
    assert_eq!(reach.checked_on(0), 1, "{reach:?}");
}

#[test]
fn a_request_after_a_budget_end_on_the_same_snapshot_is_answered_and_checked() {
    let case = sum_of_two_within(&[Some(0), None]);
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::EndedByBudget), 1, "{reach:?}");
    assert_eq!(reach.checked_on(0), 1, "{reach:?}");
}

/// Registered in place of the toy cell: reads its binding "extra",
/// which the reference's cell never reads, then runs the toy cell.
struct OverReadingCell;

impl Kind for OverReadingCell {
    type Out = i64;
    const ID: KindId = toy::Cell::ID;
    const VERSION: u32 = toy::Cell::VERSION;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _ = cx.read::<i64>(&Ref::binding("extra")).await;
        <toy::Cell as Kind>::run(cx).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_core_resolving_paths_the_demand_does_not_need_is_reported_against_the_budget() {
    let over_reading = decl(
        ToyKind::Cell,
        [("0", input("y")), ("extra", declarer([step("a")]))],
    );
    let case = Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([(step("a"), cell([input("x")])), (step("b"), over_reading)]),
            ),
            (named("x"), int(1)),
            (named("y"), int(2)),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![r(&["b"])],
            budget: Some(2),
            then: Then::End,
        }],
    };
    let expected = Mismatch::Budget {
        event: 0,
        snapshot: 0,
        budget: 2,
        needed: 2,
        least: 2,
        ended: true,
    };
    assert_eq!(
        check(&case, &with_cell_kind::<OverReadingCell>),
        Err(expected)
    );
}

/// Registered in place of the toy cell: answers 0 whatever it binds.
struct ZeroCell;

impl Kind for ZeroCell {
    type Out = i64;
    const ID: KindId = toy::Cell::ID;
    const VERSION: u32 = toy::Cell::VERSION;

    async fn run(_cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(Outcome::of(0))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Registered in place of the toy cell: fails outside the inputs.
struct OutsideCell;

impl Kind for OutsideCell {
    type Out = i64;
    const ID: KindId = toy::Cell::ID;
    const VERSION: u32 = toy::Cell::VERSION;

    async fn run(_cx: &Cx) -> Produced<i64> {
        Produced::Outside(OutsideFailure::OutOfMemory { resource: "test" })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core of `K` and scopes on `store`; it has no kernel, so no world.
fn with_cell_kind<K: Kind>(store: Store, _: &toy::World, _: &toy::Faults) -> Core {
    Builder::new()
        .kind::<K>()
        .and_then(|builder| builder.kind::<toy::Scope>())
        .expect("the kind ids are distinct")
        .on_store(store)
        .build()
}

fn sum_of_two() -> Case {
    Case {
        inputs: inputs([
            (root("c"), declaration(cell([input("a"), input("b")]))),
            (named("a"), int(2)),
            (named("b"), int(3)),
        ]),
        events: vec![
            edit_x(0, 1),
            HostEvent::Evaluate {
                on: 1,
                paths: vec![path("c", [])],
                budget: None,
                then: Then::End,
            },
        ],
    }
}

#[test]
fn a_cell_that_answers_zero_is_reported_against_the_reference() {
    let found = check(&sum_of_two(), &with_cell_kind::<ZeroCell>);
    let expected = Mismatch::Reference {
        event: 1,
        snapshot: 1,
        path: path("c", []),
        core: Box::new(Seen::Int(0)),
        reference: Box::new(Seen::Int(5)),
    };
    assert_eq!(found, Err(expected));
}

/// A pending answer is the request's answer at its path, recorded and
/// never compared with the reference (contract 9, as ruled, esc-10574-4):
/// the core gave the path up for a failure that does not follow from the
/// inputs, so no reference meaning speaks for it.
#[test]
fn a_pending_answer_is_recorded_and_never_compared_with_the_reference() {
    let found = check(&sum_of_two(), &with_cell_kind::<OutsideCell>);
    let reach = found.unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::PendingTold), 1, "{reach:?}");
    assert_eq!(reach.answered(), 0, "a pending answer is no final answered");
}

/// Root scope "r" with the one member "a" declared `a`, and an
/// Evaluate of "a".
fn evaluate_a(a: Decl) -> Case {
    Case {
        inputs: inputs([
            (root("r"), declaration(scope("r.m"))),
            (named("r.m"), members([(step("a"), a)])),
        ]),
        events: vec![HostEvent::Evaluate {
            on: 0,
            paths: vec![r(&["a"])],
            budget: None,
            then: Then::End,
        }],
    }
}

#[test]
fn an_answer_on_a_case_the_reference_cannot_judge_is_reported_invalid() {
    let mut case = evaluate_a(cell([input("big"), input("big")]));
    case.inputs.insert(named("big"), int(i64::MAX));
    let found = check(&case, &with_cell_kind::<ZeroCell>);
    let expected = Mismatch::Invalid {
        event: 0,
        snapshot: 0,
        invalid: Invalid::Overflow { path: r(&["a"]) },
    };
    assert_eq!(found, Err(expected));
}

/// A resource that counts the cells run on its core.
struct Ran(i64);

/// Registered in place of the toy cell: reads its term "0", so that
/// cells over different terms are different results in the store, then
/// answers how many cells ran on its core before it, so its answer
/// depends on the order of requests.
struct CountingCell;

impl Kind for CountingCell {
    type Out = i64;
    const ID: KindId = toy::Cell::ID;
    const VERSION: u32 = toy::Cell::VERSION;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _ = cx.read::<i64>(&Ref::binding("0")).await;
        let before = cx
            .exclusive(|ran: &mut Ran, _| {
                ran.0 += 1;
                ran.0 - 1
            })
            .await;
        Produced::Deterministic(Outcome::of(before))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn counting_core(store: Store, world: &toy::World, faults: &toy::Faults) -> Core {
    let mut core = with_cell_kind::<CountingCell>(store, world, faults);
    core.add_resource(|| (Ran(0), OutsideEngine::none()));
    core
}

#[test]
fn an_answer_that_depends_on_the_order_of_requests_is_reported_at_its_model_path() {
    let evaluate = |name| HostEvent::Evaluate {
        on: 0,
        paths: vec![path(name, [])],
        budget: None,
        then: Then::End,
    };
    let case = Case {
        inputs: inputs([
            (root("c0"), declaration(cell([]))),
            (root("c1"), declaration(cell([input("one")]))),
            (named("one"), int(1)),
        ]),
        events: vec![evaluate("c0"), evaluate("c1")],
    };
    let expected = Mismatch::Order {
        snapshot: 0,
        path: path("c1", []),
        session: Box::new(Seen::Int(1)),
        fresh: Box::new(Seen::Int(0)),
    };
    assert_eq!(check(&case, &counting_core), Err(expected));
}

#[test]
fn an_answer_that_depends_on_history_is_reported_by_the_fresh_core_check() {
    let case = Case {
        inputs: inputs([
            (root("c0"), declaration(cell([]))),
            (root("c1"), declaration(cell([input("one")]))),
            (named("one"), int(1)),
        ]),
        events: vec![
            HostEvent::Drive {
                on: 0,
                paths: vec![path("c0", [])],
                turns: 1,
                then: Then::End,
            },
            HostEvent::Evaluate {
                on: 0,
                paths: vec![path("c1", [])],
                budget: None,
                then: Then::End,
            },
        ],
    };
    let expected = Mismatch::Fresh {
        snapshot: 0,
        path: path("c1", []),
        session: Box::new(Seen::Int(1)),
        fresh: Box::new(Seen::Int(0)),
    };
    assert_eq!(check(&case, &counting_core), Err(expected));
}

/// Root scope r shaped like the on-trial root: the unknowns n and f, cells
/// over the probe p, which read their opener; the guard g on f passing p
/// down as "opener", over x, a cell over the opener, and m, a cell over x
/// and the constant 1; list, a collection counting n of cells one less
/// than their count; over_input, a cell over "i0" = 7; and p over n, f and
/// g/x, trying (2, true, 1) and (a flag, false, 2), reading list/[1], g/m,
/// g/x and over_input.
fn on_trial_design() -> Inputs {
    let opener = || declarer([step("p")]);
    let mut g = guard(declarer([step("f")]), "g.m");
    g.bindings.insert(String::from("opener"), opener());
    let g_members = members([
        (step("x"), cell([passed("opener", [])])),
        (step("m"), cell([declarer([step("x")]), constant(int(1))])),
    ]);
    let less_one = cell([passed("count", []), constant(int(-1))]);
    let unknowns = [
        declarer([step("n")]),
        declarer([step("f")]),
        declarer([step("g"), step("x")]),
    ];
    let constraints = [
        declarer([step("list"), index(1)]),
        declarer([step("g"), step("m")]),
        declarer([step("g"), step("x")]),
        declarer([step("over_input")]),
    ];
    let candidates = [
        vec![Part::Int(2), Part::Flag(true), Part::Int(1)],
        vec![Part::Flag(true), Part::Flag(false), Part::Int(2)],
    ];
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (
            named("r.m"),
            members([
                (step("n"), cell([opener()])),
                (step("f"), cell([opener()])),
                (step("g"), g),
                (
                    step("list"),
                    collection(declarer([step("n")]), input("elem")),
                ),
                (step("over_input"), cell([input("i0")])),
                (step("p"), probe(input("problem"), unknowns, constraints)),
            ]),
        ),
        (named("g.m"), g_members),
        (named("elem"), declaration(less_one)),
        (named("i0"), int(7)),
        (named("problem"), problem(candidates, 4)),
    ])
}

/// The shapes of the edited-snapshot comparison.
const EDITED_TRIAL_SHAPES: [Shape; 5] = [
    Shape::EditedTrialCountOnTrial,
    Shape::EditedTrialGuardOnTrial,
    Shape::EditedTrialSupposedBelowAbsentParent,
    Shape::EditedTrialSupposedOtherType,
    Shape::EditedTrialReadDidNotDepend,
];

/// What a run of the on-trial design reached, the probe told on the
/// snapshots `on`, each in a request of its own, after the edit setting
/// "i0" to 9 from snapshot 0.
fn probe_told_on(on: &[usize]) -> Reach {
    let mut events = vec![HostEvent::Edit {
        from: 0,
        changes: vec![(named("i0"), Some(int(9)))],
    }];
    events.extend(
        on.iter()
            .map(|on| evaluate_on(*on, vec![r(&["p"])], Then::End)),
    );
    let case = Case {
        inputs: on_trial_design(),
        events,
    };
    check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
}

#[test]
fn a_probe_s_single_view_trials_are_compared_with_their_edited_snapshots_and_each_shape_counted() {
    let reach = probe_told_on(&[0, 1]);
    for shape in EDITED_TRIAL_SHAPES {
        assert!(reach.count(shape) > 0, "{shape:?}: {reach:?}");
    }
}

#[test]
fn a_probe_told_twice_on_one_snapshot_is_compared_once_and_on_two_snapshots_on_each() {
    let once = probe_told_on(&[0, 0]);
    let on_each = probe_told_on(&[0, 1]);
    for shape in EDITED_TRIAL_SHAPES {
        assert_eq!(
            once.count(shape),
            1,
            "{shape:?}: compared once on snapshot 0"
        );
        assert_eq!(
            on_each.count(shape),
            2,
            "{shape:?}: compared on snapshot 0 and on its edit"
        );
    }
}

#[test]
fn a_probe_log_that_contradicts_the_edited_snapshot_is_reported_by_the_comparison_ahead_of_check_1()
{
    let case = Case {
        inputs: faulty_design(),
        events: vec![evaluate_on(0, vec![r(&["p"])], Then::End)],
    };
    let faulty = check(&case, &core_with_probe::<FaultyProbe<TrialsReversed>>);
    let mismatch = faulty.expect_err("each trial's reads are logged under the other candidate");
    assert_eq!(
        mismatch.kind(),
        MismatchKind::EditedSnapshot,
        "the comparison, which shares no rule with the core, reports first: {mismatch}"
    );
}

#[test]
fn a_probe_s_nested_trials_are_compared_and_each_nesting_shape_counted() {
    let case = Case {
        inputs: three_views(true),
        events: vec![evaluate_on(0, vec![p()], Then::End)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    for shape in [
        Shape::EditedTrialThreeViewsDeep,
        Shape::EditedTrialReachedFollower,
        Shape::EditedTrialReachedDeferredFromTwoViews,
        Shape::EditedTrialAnswerStayed,
        Shape::EditedTrialLoopAccepted,
    ] {
        assert!(reach.count(shape) > 0, "{shape:?}: {reach:?}");
    }
}

/// G0 at seed 215 of REIFY_EVAL_CORE_SEQUENCES=256, shrunk. A toy shape
/// whose "side" reads absent answers absent. The store keeps that result
/// while the snapshot's index entry answered from its key is open (contract
/// 5.5; since #11996 by key), but it holds no box, and the kernel census
/// counted it as one. At seed 215 itself, an edit had removed the shape's
/// side input.
#[rustfmt::skip]
#[test]
fn g0_case_from_seed_215() {
    let case = Case {
        inputs: inputs([
            (root("r0"), declaration(scope("s7"))),
            (named("s7"), members([(step("m0"), decl(ToyKind::Shape(Claim::Deterministic), []))])),
        ]),
        events: vec![
            HostEvent::Evaluate { on: 0, paths: vec![path("r0", [step("m0")])], budget: None, then: Then::End },
            HostEvent::Trim,
        ],
    };
    if let Err(mismatch) = check(&case, &toy_core) { panic!("{mismatch}") }
}

/// G0 at seed 955 of REIFY_EVAL_CORE_SEQUENCES=1000, shrunk. A warm node of
/// tolerance 1 at target 0, on an edit of it at target 1 and tolerance 0,
/// each wanted by one of two requests live at once. Both runs start before
/// either answers, so each is given nothing and answers cold, 0 and 1. A
/// core asked for the same two answers one after the other starts the
/// second from the first, and may answer 1 at target 0. That is check 2's
/// core, whose own order of asking is no part of G0 (contract 11), so it is
/// handed what the two runs answered, though each claims to be
/// deterministic.
#[test]
fn g0_case_from_seed_955() {
    let (node, reader) = (warm_step("node"), warm_step("reader"));
    let opening = |on, at: &Step| Opening::at_the_lowest(on, &[path("r0", [at.clone()])], None);
    let of_one = members([(node.clone(), decl(ToyKind::Warm, [("target", input("i4"))]))]);
    let case = Case {
        inputs: inputs([
            (root("r0"), declaration(scope("s7"))),
            (named("i2"), int(0)),
            (named("i4"), int(1)),
            (
                named("s7"),
                members([
                    (node.clone(), warm(input("i2"), 1)),
                    (reader.clone(), cell([declarer([node.clone()])])),
                ]),
            ),
        ]),
        events: vec![
            HostEvent::Edit {
                from: 0,
                changes: vec![(named("s7"), Some(of_one))],
            },
            HostEvent::Together {
                first: opening(0, &reader),
                second: opening(1, &node),
                then: Then::End,
            },
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(reach.count(Shape::HandedColdWarmResult), 2, "{reach:?}");
}

/// Probe E1 of esc-11251-7 through the whole session: the len/k pattern
/// with its outer solve warm-started, offering len 1 alone, then an edit
/// offering 3, 2, 1, the solve demanded on both snapshots. Each trial of
/// the outer solve meets the element's solve, which opens a view of its
/// own, so its run is filed nowhere and no store carries its answer
/// (contract 6, "When nothing is filed"): a fresh core asked the later
/// snapshot first starts it cold and answers 2 where the session answered
/// last time's 1. Check 2 and the order check leave out its answer on each
/// snapshot, and count it (contract 11; Leo's ruling of 2026-12-17 on
/// esc-11997-3).
#[test]
fn a_warm_started_solve_filed_nowhere_is_left_out_of_check_2_and_the_order_check_and_counted() {
    let mut inputs = len_k(Start::Warm);
    inputs.insert(named("len.problem"), counts(&[1]));
    let edit = HostEvent::Edit {
        from: 0,
        changes: vec![(named("len.problem"), Some(counts(&[3, 2, 1])))],
    };
    let case = Case {
        inputs,
        events: vec![evaluate_solve(0), edit, evaluate_solve(1)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    for shape in [
        Shape::FreshCheckLeftOutFiledNowhere,
        Shape::OrderCheckLeftOutFiledNowhere,
    ] {
        assert_eq!(
            reach.count(shape),
            2,
            "{shape:?}: the solve's answer on each snapshot: {reach:?}"
        );
    }
    assert_eq!(
        reach.count(Shape::FiledWarmSolveComparedByBothChecks),
        0,
        "the one warm-started solve is filed nowhere"
    );
}

/// The warm-started solve over n with k = n - 6, trying 8 then 6, edited
/// to try 6 then 8, demanded on both snapshots. Its trials meet no
/// view-opener, so its run is filed (contract 6) and a store carries its
/// answer: check 2 and the order check compare it on both snapshots and
/// leave nothing out.
#[test]
fn a_warm_started_solve_that_is_filed_is_compared_by_check_2_and_the_order_check() {
    let edit = HostEvent::Edit {
        from: 0,
        changes: vec![(named("problem"), Some(counts(&[6, 8])))],
    };
    let case = Case {
        inputs: warm_solve_meeting_no_view_opener(),
        events: vec![evaluate_solve(0), edit, evaluate_solve(1)],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert_eq!(
        reach.count(Shape::WarmSolveVaried),
        1,
        "the later snapshot tries last time's 8 first, where a cold solve answers 6"
    );
    assert_eq!(
        reach.count(Shape::FiledWarmSolveComparedByBothChecks),
        2,
        "the solve's answer on each snapshot: {reach:?}"
    );
    for shape in [
        Shape::FreshCheckLeftOutFiledNowhere,
        Shape::OrderCheckLeftOutFiledNowhere,
    ] {
        assert_eq!(reach.count(shape), 0, "{shape:?}: {reach:?}");
    }
}

/// The len/k pattern of probe E1, its outer solve warm-started, offering
/// len 1 alone, then an edit offering 3, 2, 1, each request demanding len,
/// a reader of the outer solve, and never the solve. Check 2 and the order
/// check leave len out: it is worked out from the solve's answer, which no
/// store carries (contract 6, "When nothing is filed"). Check 1 compares
/// it on each snapshot, so no answer is compared by no check (Leo's ruling
/// of 2026-12-17 on esc-11997-3). The count of answers check 2 left out at
/// which check 1 compared nothing is what shows len compared: the session
/// adds the solve to each demand, so a count of what check 1 compared on a
/// snapshot is above zero by the solve's own comparison.
#[test]
fn a_reader_of_a_warm_started_solve_filed_nowhere_is_compared_by_check_1() {
    let mut inputs = len_k(Start::Warm);
    inputs.insert(named("len.problem"), counts(&[1]));
    let edit = HostEvent::Edit {
        from: 0,
        changes: vec![(named("len.problem"), Some(counts(&[3, 2, 1])))],
    };
    let case = Case {
        inputs,
        events: vec![
            evaluate_on(0, vec![r(&["len"])], Then::End),
            edit,
            evaluate_on(1, vec![r(&["len"])], Then::End),
        ],
    };
    let reach = check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    assert!(
        reach.count(Shape::FreshCheckLeftOutFiledNowhere) > 0,
        "len is worked out from the solve's answer: {reach:?}"
    );
    assert_eq!(
        reach.compared_by_no_check(),
        0,
        "check 1 compared len on each snapshot check 2 left it out on: {reach:?}"
    );
}

/// A place that reads a warm-started solve filed nowhere through a
/// declaration or a passed binding (`ck`, and the element's `k`, `q` and
/// solve) is worked out from that solve's answer (`filed_nowhere`), so demanding it
/// alone makes the session ask for the solve too: the core tells it, the
/// reference is handed it (`warm_told`), and check 1 compares the place
/// against the answer the core gave, not against a cold run of the solve.
#[test]
fn a_place_reading_a_warm_started_solve_filed_nowhere_through_a_declaration_asks_for_the_solve() {
    for demanded in [
        vec![r(&["ck"])],
        vec![element_place("k")],
        vec![element_place("q")],
        vec![element_place("inner")],
        vec![element_place("k"), element_place("inner")],
    ] {
        let mut inputs = len_k(Start::Warm);
        inputs.insert(named("len.problem"), counts(&[1]));
        let edit = HostEvent::Edit {
            from: 0,
            changes: vec![(named("len.problem"), Some(counts(&[3, 2, 1])))],
        };
        let case = Case {
            inputs,
            events: vec![
                evaluate_on(0, demanded.clone(), Then::End),
                edit,
                evaluate_on(1, demanded.clone(), Then::End),
            ],
        };
        let reach = check(&case, &toy_core)
            .unwrap_or_else(|mismatch| panic!("demanding {demanded:?}: {mismatch}"));
        assert!(
            reach.count(Shape::FreshCheckLeftOutFiledNowhere) > 0,
            "demanding {demanded:?}, the place is worked out from the solve's answer: {reach:?}"
        );
        assert_eq!(
            reach.compared_by_no_check(),
            0,
            "demanding {demanded:?}: {reach:?}"
        );
    }
}

/// The place `step` under the len/k pattern's first element.
fn element_place(step_name: &str) -> ModelPath {
    r(&["elems"]).child(index(0)).child(step(step_name))
}
