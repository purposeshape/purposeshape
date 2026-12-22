//! A toy solve's candidate may leave an unknown absent or unassigned
//! (contract 8): its trial supposes absent, or the failure
//! `toy::unassigned()`, at the unknown's place, as it supposes a value. Its
//! constraints are read as always, so an absent read holds and a failed
//! one does not; a solved part of such a part answers that outcome.

use reify_eval_core::{Answer, Binding, Erased, Input, InputKey, Outcome, Path};

use crate::toy::{self, Contented, Part, Solution};

/// Root scope "root": the toy solve over the unknown n, the solved int
/// part 0 of its solution, with the solved flag f reading the same part,
/// and the constraint c0, `constraint`; the problem tries `candidates`.
fn solve_over_n(constraint: Vec<Binding>, candidates: Vec<Vec<Part>>) -> Vec<(InputKey, Input)> {
    let solve = toy::sibling(&["solve"]);
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            ("solve", toy::solve_over(&["n"], &[&["c0"]])),
            ("n", toy::solved_int(solve.clone(), 0)),
            ("f", toy::solved_flag(solve, 0)),
            ("c0", toy::cell_over(constraint)),
        ]),
    );
    vec![
        members,
        root,
        toy::named("problem", toy::problem(candidates, 1)),
        toy::named("seven", 7_i64),
    ]
}

/// The answers at the solve, n and f, asked of a fresh core with the solve.
fn solved(inputs: Vec<(InputKey, Input)>) -> [Answer<Erased>; 3] {
    let mut core = toy::with_solve().build();
    let snapshot = core.snapshot(inputs);
    let (solve, n, f): (Path, Path, Path) =
        (toy::member("solve"), toy::member("n"), toy::member("f"));
    let answers = toy::answers_to(&mut core, &snapshot, &[&solve, &n, &f]);
    <[_; 3]>::try_from(answers).expect("three answers")
}

/// The cell c0 = n - 1 reads n absent first, so it adds nothing, never
/// reads -1, and answers 0, which holds.
#[test]
fn a_candidate_leaving_its_unknown_absent_holds_where_a_cell_over_it_reads_absent() {
    let constraint = vec![toy::sibling(&["n"]), toy::constant(-1)];
    let candidates = vec![vec![Part::Absent], vec![Part::Int(5)]];
    let [solution, n, _] = solved(solve_over_n(constraint, candidates));
    assert_eq!(
        toy::value_of::<Solution>(solution),
        Solution(vec![Part::Absent])
    );
    assert_eq!(n.downcast::<i64>(), Answer::Final(Outcome::Absent));
}

/// Under `[Unassigned]` the cell c0 over n reads the failure, so it is
/// blocked by n and does not hold.
#[test]
fn a_candidate_leaving_its_unknown_unassigned_fails_a_constraint_reading_it() {
    let candidates = vec![vec![Part::Unassigned], vec![Part::Int(2)]];
    let [solution, n, _] = solved(solve_over_n(vec![toy::sibling(&["n"])], candidates));
    assert_eq!(
        toy::value_of::<Solution>(solution),
        Solution(vec![Part::Int(2)])
    );
    assert_eq!(toy::value_of::<i64>(n), 2);
}

/// c0 reads only the input "seven", so `[Unassigned]` holds; each solved
/// part of it, of either type, answers the failure.
#[test]
fn a_decided_unassigned_part_answers_the_failure_unassigned_as_an_int_and_as_a_flag() {
    let candidates = vec![vec![Part::Unassigned], vec![Part::Int(2)]];
    let [solution, n, f] = solved(solve_over_n(vec![toy::input("seven")], candidates));
    assert_eq!(
        toy::value_of::<Solution>(solution),
        Solution(vec![Part::Unassigned])
    );
    assert_eq!(toy::failed(n), toy::unassigned());
    assert_eq!(toy::failed(f), toy::unassigned());
}

#[test]
fn solutions_and_problems_over_absent_unassigned_an_int_and_a_flag_have_distinct_contents() {
    let parts = [
        Part::Absent,
        Part::Unassigned,
        Part::Int(0),
        Part::Flag(false),
    ];
    let solutions: Vec<_> = parts
        .iter()
        .map(|part| Solution(vec![*part]).content())
        .collect();
    let problems: Vec<_> = parts
        .iter()
        .map(|part| toy::problem([vec![*part]], 1).content())
        .collect();
    for contents in [&solutions, &problems] {
        for (index, content) in contents.iter().enumerate() {
            assert!(
                !contents[..index].contains(content),
                "{:?} has the content of an earlier part",
                parts[index]
            );
        }
    }
}
