//! Facing a kind: scenarios 1 to 6 of the PRD's section 10. A picker r
//! leaves a branch, or stays on it, and the edit changes what lies in the
//! branch; the kind there takes, or would take, a costly step.

use std::collections::BTreeMap;

use reify_eval_core::{Budget, Builder, Declaration, Input, InputKey, Kind, Step};

use super::{branch_over_a_shape, edit_under_r, leaving_the_shape, picking};
use crate::adverse_designs::bench::{self, Design, r, r_inputs};
use crate::adverse_designs::branch::{deep_arms_over, leaving, picker_inputs, picker_members, src};
use crate::adverse_designs::kinds::{self, Changing, Element};
use crate::toy::{self, Call, Calls, Measure, Members, Solve};

/// The depths of scenario 1: the measure of the shape lies this many
/// cells below r.
const DEPTHS: [u64; 4] = [1, 2, 3, 10];

/// Scenario 1. A shape lies under a measure under a chain of cells under
/// arms/[0], which r picks. The edit turns r to arms/[1] and changes the
/// shape's side. No demanded path waits on the shape: it runs its cheap
/// part and waits at its section, and the measure and each cell of the
/// chain wait as readers of an entry that waits. No section starts for
/// the edited snapshot and no box of the new side is made, at every depth.
/// The shape's cheap part is the one body the walk started for a node no
/// demanded path waited on that nobody came for (`detailed`'s, run to its
/// end, is read by r's new answer, so a demand keeps what rests on it).
#[test]
fn a_shape_under_a_chain_under_a_picker_that_leaves_starts_no_section() {
    for depth in DEPTHS {
        let inputs = branch_over_a_shape(depth);
        let edited = edit_under_r(super::builder, &inputs, &leaving_the_shape(), unlimited());
        assert_eq!(edited.told, edited.fresh, "depth {depth}");
        let work = &edited.work;
        assert_eq!(
            work.sections, 0,
            "depth {depth}: no section starts: {work:?}"
        );
        assert_eq!(
            edited.sides,
            [2],
            "depth {depth}: no box of the new side is made"
        );
        let measures = work.runs_of(Measure::ID);
        assert_eq!(
            measures, 0,
            "depth {depth}: the measure waits unrun: {work:?}"
        );
        super::cheap_parts(work, 0, 1, 1, &format!("depth {depth}"));
    }
}

/// Scenario 2, its first half: the same edit of the side with r staying on
/// arms/[0]. The shape waits at its section, then r, demanded, comes for
/// it down the chain: the box of the new side is made once, and every
/// answer is a fresh core's. Its cheap part ran twice, and the counter
/// says so; nobody came for nothing.
#[test]
fn a_shape_under_a_chain_under_a_picker_that_stays_is_made_once() {
    for depth in DEPTHS {
        let inputs = branch_over_a_shape(depth);
        let change = [toy::named("side", 3_i64)];
        let edited = edit_under_r(super::builder, &inputs, &change, unlimited());
        assert_eq!(edited.told, edited.fresh, "depth {depth}");
        assert_eq!(edited.sides, [2, 3], "depth {depth}: the new box once");
        let work = &edited.work;
        assert_eq!(
            work.sections, 2,
            "depth {depth}: the box, then its measure: {work:?}"
        );
        super::cheap_parts(work, 1, 0, 1, &format!("depth {depth}"));
    }
}

/// The branch of contract Example 7 at `depth`: `depth` reads below r is a
/// call over the input lsrc whose run declares one costly child, given its
/// sum, and adds what the child answers; arms/[1] is over est.
fn branch_over_a_declared_child(depth: u64) -> Vec<(InputKey, Input)> {
    let mut site = toy::site(&[1], false, 0, Declaration::new(Changing::ID));
    site.argument = String::from("src");
    let call = toy::call([toy::input("lsrc")], toy::input("calls"));
    let arms = Members(deep_arms_over(depth, call));
    let named = vec![
        toy::named("d", 0_i64),
        toy::named("lsrc", 2_i64),
        toy::named("est", 3_i64),
        toy::named("calls", Calls(vec![site])),
    ];
    picking(arms, named)
}

/// Scenario 3, at depths 1 and 2. The edit turns r away from the call and changes what the
/// call reads. The call, which no demanded path waits on, runs its cheap
/// part and declares its child anew, and waits where the child's body
/// would start: the costly child's body does not run and no section
/// starts, on the core's count or on the costly kind's tally. The call's
/// cheap part, set aside there, is a cheap part nobody came for.
#[test]
fn a_costly_child_declared_under_a_picker_that_leaves_does_not_run() {
    for depth in [1, 2] {
        let inputs = branch_over_a_declared_child(depth);
        let change = [toy::named("d", 1_i64), toy::named("lsrc", 5_i64)];
        let edited = edit_under_r(super::builder, &inputs, &change, unlimited());
        assert_eq!(edited.told, edited.fresh, "depth {depth}");
        let work = &edited.work;
        let calls = work.runs_of(Call::ID);
        assert_eq!(
            calls, 1,
            "depth {depth}: the call's cheap part runs: {work:?}"
        );
        let children = work.runs_of(Changing::ID);
        assert_eq!(
            children, 0,
            "depth {depth}: the child's body does not: {work:?}"
        );
        assert_eq!(work.sections, 0, "depth {depth}: {work:?}");
        assert_eq!(
            edited.tallied, 0,
            "depth {depth}: none on the costly kind's tally"
        );
        super::cheap_parts(work, 0, 1, 1, &format!("depth {depth}"));
    }
}

/// Cells, scopes, the toy solve and the costly kind.
fn with_a_costly_solve() -> Builder {
    toy::with_solve()
        .kind::<Changing>()
        .expect("the costly kind's id is its own")
}

/// The arms r picks from, with a node that opens views: arms/[0] is part 0
/// of the solution of arms/sv, a toy solve of the input "problem" over the
/// unknown arms/u, whose one constraint is arms/k, a costly node over u.
/// Each trial runs k's body in a view of its own, and that body works in a
/// section on the costly kind's tally. arms/[1] is over est.
fn arms_over_a_solve() -> Members {
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["u"])],
        [toy::sibling(&["k"])],
    );
    Members(BTreeMap::from([
        (Step::index(0), toy::solved_int(toy::sibling(&["sv"]), 0)),
        (Step::named("sv"), solve),
        (Step::named("u"), toy::cell(&["u0"])),
        (Step::named("k"), kinds::costly(toy::sibling(&["u"]))),
        (Step::index(1), toy::cell(&["est"])),
    ]))
}

/// Scenario 4, a solve whose problem changes. The first snapshot's solve
/// tries -1, which fails its constraint, and 4, which holds, so r, on
/// arms/[0], answers 4. The edit gives the solve another problem (-2 and
/// -3 fail, 5 holds) and either turns r to the estimate or leaves it on
/// the solve. Where r leaves, the walk's look at the solve starts its
/// body, which reads the problem and opens a view; the first trial's body
/// would be another node's body starting, so the solve waits there and its
/// view closes with it: no trial body starts and no section. Where r stays
/// it comes for the solve, which runs again and tries all three. Both ways
/// r is told what a fresh core tells. The core shows no count of open
/// views, so that the view closed is held by what no longer runs in it.
/// Where r leaves, the solve's cheap part is one nobody came for; where it
/// stays, the solve's cheap part runs twice.
#[test]
fn a_solve_whose_problem_changes_under_a_picker_that_leaves_tries_nothing() {
    let named = vec![
        toy::named("d", 0_i64),
        toy::named("u0", 0_i64),
        toy::named("est", 7_i64),
        toy::named("problem", toy::ints([-1, 4], 1)),
    ];
    let inputs = picking(arms_over_a_solve(), named);
    let problem = toy::named("problem", toy::ints([-2, -3, 5], 1));
    let leaves = edit_under_r(
        with_a_costly_solve,
        &inputs,
        &[toy::named("d", 1_i64), problem.clone()],
        unlimited(),
    );
    assert_eq!(leaves.told, leaves.fresh, "r leaves");
    let work = &leaves.work;
    assert_eq!(
        work.runs_of(Solve::ID),
        1,
        "the solve's cheap part, once: {work:?}"
    );
    assert_eq!(
        work.runs_of(Changing::ID),
        0,
        "no trial body starts: {work:?}"
    );
    assert_eq!(work.sections, 0, "{work:?}");
    assert_eq!(
        leaves.tallied, 0,
        "no trial's section on the costly kind's tally"
    );
    super::cheap_parts(work, 0, 1, 1, "r leaves");
    let stays = edit_under_r(with_a_costly_solve, &inputs, &[problem], unlimited());
    assert_eq!(stays.told, stays.fresh, "r stays");
    let work = &stays.work;
    assert_eq!(work.runs_of(Changing::ID), 3, "each trial once: {work:?}");
    assert_eq!(stays.tallied, 3, "each trial's section once");
    super::cheap_parts(work, 1, 0, 1, "r stays");
}

/// A design of one r over arms/[0] = `bottom` `depth` reads below r and
/// the estimate, r demanded in both snapshots, edited by `changed`.
fn under_a_chain(
    depth: u64,
    bottom: Declaration,
    more_inputs: Vec<(InputKey, Input)>,
    changed: Vec<(InputKey, Input)>,
) -> Design {
    let mut inputs = picker_inputs(deep_arms_over(depth, bottom));
    inputs.extend(more_inputs);
    inputs.extend(r_inputs(picker_members("r")));
    Design {
        inputs,
        first: vec![vec![r("r")]],
        changed,
        second: vec![r("r")],
    }
}

/// Scenario 5. Under arms/[0], at depths 1 and 3, a node reads a count and
/// declares and reads that many elements; the edit turns r away and raises
/// the count by 10. No element body starts and no section. The node's
/// cheap part, set aside where the first element's body would start, is
/// one nobody came for.
#[test]
fn a_count_that_changes_under_a_branch_left_starts_no_element_body() {
    for depth in [1, 3] {
        let count = vec![toy::named("count", 10_i64)];
        let changed = vec![toy::named("d", 1_i64), toy::named("count", 20_i64)];
        let bottom = kinds::elements(toy::input("count"));
        let design = under_a_chain(depth, bottom, count, changed);
        let cost = bench::measure(&bench::Kinds::BENCH, bench::at(depth), &design);
        let work = &cost.work;
        assert_eq!(work.runs_of(Element::ID), 0, "depth {depth}: {work:?}");
        assert_eq!(work.sections, 0, "depth {depth}: {work:?}");
        super::cheap_parts(work, 0, 1, 1, &format!("depth {depth}"));
    }
}

/// Scenario 6, the stated limit H2 of the contract, pinned so that it is
/// known: a kind that computes in its own body, not in a section, is not
/// protected. Under arms/[0], at depths 1 and 3, an element reads src; the
/// edit turns r away and changes src. The element takes no costly step,
/// so its body is all cheap part and runs in full, its result stored,
/// though nobody comes for it; and it is not dropped. In the wide reading
/// of "cheap parts nobody came for" (Leo's Q7) it counts, and so does each
/// cell of the chain over it whose turn comes before r's new answer lets
/// the arm go: at depth 3, via1, whose turn runs its body to its end on
/// the element's new answer, but not arms/[0], which leaves the index with
/// r's new answer before its turn comes. None is set aside.
#[test]
fn a_kind_that_computes_in_its_own_body_under_a_picker_that_leaves_runs_in_full() {
    for depth in [1, 3] {
        let bottom = kinds::element(toy::input("src"));
        let design = under_a_chain(depth, bottom, vec![src()], leaving());
        let cost = bench::measure(&bench::Kinds::BENCH, bench::at(depth), &design);
        let work = &cost.work;
        assert_eq!(work.runs_of(Element::ID), 1, "depth {depth}: H2: {work:?}");
        let dropped = work.set_aside_of(Element::ID);
        assert_eq!(dropped, 0, "depth {depth}: run in full: {work:?}");
        let nobody_came_for = if depth == 1 { 1 } else { 2 };
        super::cheap_parts(work, 0, nobody_came_for, 0, &format!("depth {depth}"));
    }
}

/// No budget.
fn unlimited() -> Budget {
    Budget::unlimited()
}
