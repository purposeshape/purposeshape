//! When nothing is filed (contract 6, "When nothing is filed"), held by
//! counts. Not filing is always correct, so a rule of it broken gives no
//! stale answer: the run is filed, and found again where it should run.
//! Each test makes a solve whose run the rule files nowhere, edits an
//! input nothing reads, and asks again: the solve's body runs again and
//! gives the answer it gave before.

use reify_eval_core::{Binding, Declaration, Failure, Kind, Limit};

use crate::toy::{self, Part, Solution, Solve};

/// The failure of a toy solve none of whose candidates holds.
fn no_candidate_holds() -> Failure {
    Failure::OfKind {
        kind: Solve::ID,
        code: toy::NO_CANDIDATE_HOLDS,
    }
}

#[test]
fn a_solve_that_opens_a_view_and_never_reads_through_it_runs_again_after_an_unrelated_edit() {
    let no_constraints: [Binding; 0] = [];
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["k"])],
        no_constraints,
    );
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", solve),
            ("k", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ]),
    ));
    inputs.push(toy::named("problem", toy::ints([1, 2], 0)));

    let (runs, answer) = toy::solve_after_an_unrelated_edit(inputs, &toy::member("solve"));
    assert_eq!(
        toy::value_of::<Solution>(answer),
        Solution(vec![Part::Int(1)])
    );
    assert_eq!(
        runs, 1,
        "a run that opened a view and never read through one is filed nowhere"
    );
}

/// A solve over k whose one constraint c0 reads a call over k, the call
/// declaring a cell at each of its sites 1 to 5 under a children setting
/// of 4: under each trial the call depended on k and answers
/// `TooManyChildren`. Root holds four members, within the setting.
#[test]
fn a_solve_under_whose_trials_a_node_that_depended_has_too_many_children_runs_again_after_an_unrelated_edit()
 {
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["k"])],
        [toy::sibling(&["c0"])],
    );
    let site = |at| toy::site(&[at], false, 0, Declaration::new(toy::Cell::ID));
    let mut inputs = Vec::from(toy::root_scope(
        "root",
        toy::members([
            ("solve", solve),
            ("k", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "call",
                toy::call([toy::sibling(&["k"])], toy::input("calls")),
            ),
            ("c0", toy::cell_over([toy::sibling(&["call"])])),
        ]),
    ));
    inputs.extend([
        toy::named("problem", toy::ints(1..=2, 1)),
        toy::named("calls", toy::Calls((1..=5).map(site).collect())),
        toy::limit(Limit::ChildrenPerNode, 4),
    ]);

    let (runs, answer) = toy::solve_after_an_unrelated_edit(inputs, &toy::member("solve"));
    assert_eq!(toy::failed(answer), no_candidate_holds());
    assert_eq!(
        runs, 1,
        "a run among whose nodes that depended one answered a limit failure is filed nowhere"
    );
}

/// A solve over k whose constraint c0 reads k, then c1, which reads c0: a
/// ring under each trial, among nodes that depended on k.
#[test]
fn a_solve_under_whose_trials_nodes_that_depended_form_a_ring_runs_again_after_an_unrelated_edit() {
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
                toy::cell_over([toy::sibling(&["k"]), toy::sibling(&["c1"])]),
            ),
            ("c1", toy::cell_over([toy::sibling(&["c0"])])),
        ]),
    ));
    inputs.push(toy::named("problem", toy::ints(1..=2, 1)));

    let (runs, answer) = toy::solve_after_an_unrelated_edit(inputs, &toy::member("solve"));
    assert_eq!(toy::failed(answer), no_candidate_holds());
    assert_eq!(
        runs, 1,
        "a run among whose nodes that depended one answered \"cycle\" is filed nowhere"
    );
}
