//! What else the step holds (contract 6, "What else the step holds"): a
//! record's frame, the limit settings it was recorded under and how far
//! from the solve the nodes that depended lay. A record applies only where
//! its frame holds, so a frame that holds too little loses reuse and shows
//! no stale answer. Held by counts: each test makes a solve whose frame
//! holds again after an edit nothing reads, and the solve is found with no
//! body run.

use reify_eval_core::{
    Answer, Binding, Core, Erased, Input, InputKey, Kind, Limit, Path, Ref, Snapshot,
};

use crate::toy::{self, Part, Solution, Solve};

/// A solve at root/solve over k with one constraint c0 = k - 2, both
/// beside it in root, so that every node that depended lies at the
/// solve's own depth, 1. It answers 2.
fn a_solve_beside_its_trial_nodes() -> Vec<(InputKey, Input)> {
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["k"])],
        [toy::sibling(&["c0"])],
    );
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", solve),
            ("k", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "c0",
                toy::cell_over([toy::sibling(&["k"]), toy::constant(-2)]),
            ),
        ]),
    ));
    inputs.push(toy::named("problem", toy::ints(1..=4, 1)));
    inputs
}

/// A solve at root/solve over k with one constraint c0 = k - 2, both one
/// step below it in the scope root/s, which passes the solve along to k as
/// its binding "solve": every node that depended lies one step below the
/// solve. It answers 2.
fn a_solve_above_its_trial_nodes() -> Vec<(InputKey, Input)> {
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["s", "k"])],
        [toy::sibling(&["s", "c0"])],
    );
    let s = toy::scope("s.members").bind("solve", toy::sibling(&["solve"]));
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([("solve", solve), ("s", s)]),
    ));
    let passed_solve = Binding::Passed(Ref::binding("solve"));
    inputs.extend([
        toy::named(
            "s.members",
            toy::members([
                ("k", toy::solved_int(passed_solve, 0)),
                (
                    "c0",
                    toy::cell_over([toy::sibling(&["k"]), toy::constant(-2)]),
                ),
            ]),
        ),
        toy::named("problem", toy::ints(1..=4, 1)),
    ]);
    inputs
}

fn solved_at_two() -> Solution {
    Solution(vec![Part::Int(2)])
}

#[test]
fn a_solve_whose_trials_lie_within_the_depth_setting_is_found_after_an_unrelated_edit() {
    let mut inputs = a_solve_beside_its_trial_nodes();
    inputs.push(toy::limit(Limit::Depth, 1));

    let (runs, answer) = toy::solve_after_an_unrelated_edit(inputs, &toy::member("solve"));
    assert_eq!(toy::value_of::<Solution>(answer), solved_at_two());
    assert_eq!(
        runs, 0,
        "every node that depended lies at depth 1, within the depth setting of 1"
    );
}

#[test]
fn a_solve_whose_trial_nodes_all_lie_below_it_is_found_after_an_unrelated_edit() {
    let (runs, answer) =
        toy::solve_after_an_unrelated_edit(a_solve_above_its_trial_nodes(), &toy::member("solve"));
    assert_eq!(toy::value_of::<Solution>(answer), solved_at_two());
    assert_eq!(
        runs, 0,
        "no node that depended sits at a root: each lies one step below the solve"
    );
}

/// The body runs of the toy solve, and its answer, for a request for
/// `solve` alone on `snapshot`, ended once at rest.
fn asked(core: &mut Core, snapshot: &Snapshot, solve: &Path) -> (u64, Answer<Erased>) {
    let before = core.counters().body_runs(Solve::ID);
    let (request, events) = toy::evaluate_to_idle(core, snapshot, &[solve]);
    let answer = toy::the_answer(&events, &request, solve);
    core.end(request);
    (core.counters().body_runs(Solve::ID) - before, answer)
}

/// With the children setting unset, the solve is filed under a record at
/// the key of its first read through a view; set, the record does not
/// apply, the solve runs again and its record is filed at the same key
/// beside the first, differing only in the setting.
#[test]
fn records_made_under_two_limit_settings_at_one_key_are_each_found_under_its_own_setting() {
    let solve = toy::member("solve");
    let mut core = toy::with_every_kind().build();
    let unset = core.snapshot(a_solve_beside_its_trial_nodes());
    let set = toy::edited(&unset, [toy::limit(Limit::ChildrenPerNode, 9)]);
    let after_set = toy::edited(&set, [toy::named("unrelated", 2_i64)]);
    let after_unset = toy::edited(&unset, [toy::named("unrelated", 2_i64)]);

    let runs: Vec<u64> = [&unset, &set, &after_set, &after_unset]
        .into_iter()
        .map(|snapshot| {
            let (runs, answer) = asked(&mut core, snapshot, &solve);
            assert_eq!(toy::value_of::<Solution>(answer), solved_at_two());
            runs
        })
        .collect();
    assert_eq!(
        runs,
        [1, 1, 0, 0],
        "each setting's record is found after an edit nothing reads, under that setting"
    );
}
