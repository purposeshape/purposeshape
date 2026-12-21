//! A candidate's part that leaves its unknown absent or unassigned
//! (contract 8): the reference's trial supposes that outcome at the
//! unknown's place, as it supposes a value, and a solved part of such a
//! part answers it. These tests assert sights and outcomes only, never a
//! read's flag: what "depended" means at a place supposed absent belongs
//! to #11412.

use reify_eval_core::Read;

use super::*;

/// Root scope r: u, a cell over "u0" = 2; over_u, a cell over u; over_u_i,
/// a cell over u and then "i0" = 7; and the probe p over u, trying
/// `[Absent]` then `[Unassigned]`, which reads u, over_u and over_u_i.
fn probe_over_u_r() -> Inputs {
    let held = members([
        (step("u"), cell([input("u0")])),
        (step("over_u"), cell([sibling("u")])),
        (step("over_u_i"), cell([sibling("u"), input("i0")])),
        (
            step("p"),
            probe(
                input("problem"),
                [sibling("u")],
                ["u", "over_u", "over_u_i"].map(sibling),
            ),
        ),
    ]);
    let candidates = [vec![Part::Absent], vec![Part::Unassigned]];
    solve_r(held, problem(candidates, 3), &[("u0", 2), ("i0", 7)])
}

/// What each read of each trial of the log `answered` saw, flags left out.
fn sights(answered: Result<Expected, Invalid>) -> Vec<Vec<Sight>> {
    match answered.map(|expected| expected.outcome) {
        Ok(Expect::Value(Out::Log(Log(trials)))) => trials
            .into_iter()
            .map(|reads| reads.into_iter().map(|saw| saw.sight).collect())
            .collect(),
        other => panic!("the probe answered {other:?}"),
    }
}

#[test]
fn a_trial_supposes_absent_or_the_failure_unassigned_where_its_candidate_leaves_the_unknown() {
    let p = at("r", &["p"]);
    let reference = probed(&probe_over_u_r(), &p);
    let [absent_trial, unassigned_trial] = reference.trials(&p) else {
        panic!("one trial per candidate")
    };
    let u = at("r", &["u"]);
    assert_eq!(supposing(absent_trial), vec![(u.clone(), Expect::Absent)]);
    assert_eq!(
        supposing(unassigned_trial),
        vec![(u, Expect::Failure(toy::unassigned()))]
    );
}

/// Under absent, each cell stops at its first term, u, adding nothing;
/// under the failure, each is blocked by its first term.
#[test]
fn a_probe_sees_absent_or_the_failure_at_the_unknown_and_each_cell_over_it_follows() {
    let blocked = Sight::Failed(Failure::BlockedBy {
        at: Ref::binding("0"),
    });
    assert_eq!(
        sights(answer(&probe_over_u_r(), &at("r", &["p"]))),
        vec![
            vec![Sight::Absent, Sight::Int(0), Sight::Int(0)],
            vec![
                Sight::Failed(toy::unassigned()),
                blocked.clone(),
                blocked
            ],
        ]
    );
}

#[test]
fn under_a_supposed_absent_a_cell_over_the_unknown_and_an_input_never_reads_the_input() {
    let p = at("r", &["p"]);
    let reference = probed(&probe_over_u_r(), &p);
    let over_u_i = at("r", &["over_u_i"]);
    for trial in reference.trials(&p) {
        assert_eq!(
            trial.reference().reads_of(&over_u_i),
            [Read::Answer(at("r", &["u"]).to_core())],
            "the first term reads absent or fails, so \"i0\" is never read"
        );
    }
}

/// Root scope r holding the solve s of the int unknown n, whose
/// constraint k is `constraint`, over `candidates`, beside the input
/// "seven" = 7.
fn solve_of_n_r(constraint: Decl, candidates: Vec<Vec<Part>>) -> Inputs {
    let held = members([
        (step("s"), solve_over(&["n"], &["k"])),
        (step("n"), solved_int(sibling_s(), 0)),
        (step("k"), constraint),
    ]);
    solve_r(held, problem(candidates, 1), &[("seven", 7)])
}

/// Under `[Unassigned]` the cell k over n is blocked, so it does not hold;
/// under `[Absent]` it reads absent, answers 0 and holds.
#[test]
fn a_solve_passes_over_an_unassigned_part_its_constraint_reads_and_decides_an_absent_one() {
    let candidates = vec![vec![Part::Unassigned], vec![Part::Absent]];
    let design = solve_of_n_r(cell([sibling("n")]), candidates);
    assert_eq!(
        answer(&design, &at("r", &["s"])),
        value(COLD_SOLVE, Out::Solution(vec![Part::Absent]))
    );
    assert_eq!(
        answer(&design, &at("r", &["n"])),
        absent(Some(SOLVED_INT))
    );
    assert_eq!(answer(&design, &at("r", &["k"])), int_of(ToyKind::Cell, 0));
}

#[test]
fn an_unassigned_part_no_constraint_reads_is_decided_and_its_solved_part_answers_the_failure() {
    let candidates = vec![vec![Part::Unassigned], vec![Part::Int(1)]];
    let design = solve_of_n_r(cell([input("seven")]), candidates);
    assert_eq!(
        answer(&design, &at("r", &["s"])),
        value(COLD_SOLVE, Out::Solution(vec![Part::Unassigned]))
    );
    assert_eq!(
        answer(&design, &at("r", &["n"])),
        Ok(Expected {
            node: Some(SOLVED_INT),
            outcome: Expect::Failure(toy::unassigned()),
        })
    );
}
