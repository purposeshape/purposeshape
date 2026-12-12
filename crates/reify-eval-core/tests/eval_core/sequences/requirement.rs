//! The requirement on kinds, as the trials of a view-opener meet it:
//! "A view supposes only places that read its opener" (contract 6; for a
//! solve, the places that take its answer). A trial obeys it when each
//! place its own view supposes, where the trial's reference declares a
//! node, holds a binding that names the opener's path directly: a ref
//! relative to its declarer, or a passed binding whose walk through its
//! declarers' declarations ends at one. "Directly" is the reading taken of
//! REPORT finding 3's third bullet: a place that reaches its opener only
//! through another node does not obey it.

use super::design::{Bind, ModelPath};
use super::reference::{Reference, Trial};

/// Whether each place `trial`'s own view supposes, where the trial's
/// reference declares a node, holds a binding that names the path of
/// `opener`, the view-opener that ran the trial, directly.
pub fn obeys(trial: &Trial, opener: &ModelPath) -> bool {
    let reference = trial.reference();
    trial.supposed().all(|place| {
        reference.declared(place).is_none_or(|decl| {
            let mut bindings = decl.bindings.values();
            bindings.any(|bind| names(reference, place, bind, opener))
        })
    })
}

/// Whether `bind`, a binding of the node at `node`, names `opener`: a ref
/// relative to the node's declarer that resolves to it, or a passed
/// binding whose walk through the declarations `reference` memoised for
/// its declarers ends at such a ref, the steps still to take carried along
/// as the reference's own resolution carries them.
fn names<'r>(
    reference: &'r Reference,
    node: &ModelPath,
    bind: &'r Bind,
    opener: &ModelPath,
) -> bool {
    let (mut node, mut bind, mut steps) = (node.clone(), bind, Vec::new());
    loop {
        let Some((declarer, _)) = node.parent() else {
            return false;
        };
        match bind {
            Bind::Declarer(place) => {
                let named = place
                    .iter()
                    .chain(&steps)
                    .fold(declarer, |at, step| at.child(step.clone()));
                return named == *opener;
            }
            Bind::Passed(passed) => {
                let declared = reference.declared(&declarer);
                let Some(next) = declared.and_then(|decl| decl.bindings.get(&passed.binding))
                else {
                    return false;
                };
                steps = passed.steps.iter().chain(&steps).cloned().collect();
                bind = next;
                node = declarer;
            }
            Bind::Input(_) | Bind::Constant(_) => return false,
        }
    }
}

mod tests {
    use super::super::design::*;
    use super::super::under_r::{at, probed, r, read};
    use super::obeys;

    /// Whether each trial of the view-opener at `opener` in `design`
    /// obeys the requirement on kinds, once the reference has answered it.
    fn obeyed_per_trial(design: &Inputs, opener: &ModelPath) -> Vec<bool> {
        let reference = probed(design, opener);
        let trials = reference.trials(opener);
        assert!(!trials.is_empty(), "the view-opener ran trials");
        trials.iter().map(|trial| obeys(trial, opener)).collect()
    }

    /// The problem of the int candidates `ints`, one unknown each, with
    /// `constraints` constraints.
    fn trying(ints: &[i64], constraints: u64) -> (Key, Val) {
        let candidates = ints.iter().map(|int| vec![Part::Int(*int)]);
        (named("problem"), problem(candidates, constraints))
    }

    #[test]
    fn a_probe_whose_unknowns_are_cells_over_it_obeys_it_in_every_trial() {
        let mut g = guard(constant(flag(true)), "g.m");
        g.bindings.insert(String::from("opener"), read(&["p"]));
        let unknowns = [read(&["n"]), read(&["g", "x"])];
        let design = r(
            [
                ("n", cell([read(&["p"])])),
                ("g", g),
                ("over_n", cell([read(&["n"])])),
                (
                    "p",
                    probe(
                        input("problem"),
                        unknowns,
                        [read(&["over_n"]), read(&["g", "x"])],
                    ),
                ),
            ],
            [
                (
                    named("g.m"),
                    members([(step("x"), cell([passed("opener", [])]))]),
                ),
                (
                    named("problem"),
                    problem(
                        [
                            vec![Part::Int(2), Part::Int(3)],
                            vec![Part::Int(1), Part::Int(5)],
                        ],
                        2,
                    ),
                ),
            ],
        );
        assert_eq!(obeyed_per_trial(&design, &at(&["p"])), [true, true]);
    }

    #[test]
    fn a_probe_over_a_plain_cell_over_an_input_does_not_obey_it() {
        let design = r(
            [
                ("n", cell([input("n0")])),
                ("over_n", cell([read(&["n"])])),
                (
                    "p",
                    probe(input("problem"), [read(&["n"])], [read(&["over_n"])]),
                ),
            ],
            [(named("n0"), int(1)), trying(&[2, 3], 1)],
        );
        assert_eq!(obeyed_per_trial(&design, &at(&["p"])), [false, false]);
    }

    #[test]
    fn a_solve_over_its_own_solved_part_obeys_it() {
        let design = r(
            [
                ("s", solve(input("problem"), [read(&["n"])], [read(&["c"])])),
                ("n", solved_int(read(&["s"]), 0)),
                ("c", cell([read(&["n"]), constant(int(-2))])),
            ],
            [trying(&[0, 1, 2], 1)],
        );
        assert_eq!(obeyed_per_trial(&design, &at(&["s"])), [true, true, true]);
    }

    #[test]
    fn a_solve_whose_unknown_is_another_solve_s_solved_part_does_not_obey_it() {
        let design = r(
            [
                ("t", solve(input("t.problem"), [read(&["m"])], [])),
                ("m", solved_int(read(&["t"]), 0)),
                ("s", solve(input("problem"), [read(&["m"])], [read(&["c"])])),
                ("c", cell([read(&["m"]), constant(int(-2))])),
            ],
            [
                (named("t.problem"), problem([vec![Part::Int(0)]], 0)),
                trying(&[0, 1, 2], 1),
            ],
        );
        assert_eq!(
            obeyed_per_trial(&design, &at(&["s"])),
            [false, false, false]
        );
    }

    #[test]
    fn a_supposed_place_nothing_declares_imposes_nothing() {
        let unknowns = [read(&["n"]), read(&["ghost"])];
        let design = r(
            [
                ("n", cell([read(&["p"])])),
                ("over_n", cell([read(&["n"])])),
                (
                    "p",
                    probe(
                        input("problem"),
                        unknowns,
                        [read(&["over_n"]), read(&["ghost"])],
                    ),
                ),
            ],
            [(
                named("problem"),
                problem([vec![Part::Int(2), Part::Int(3)]], 2),
            )],
        );
        assert_eq!(obeyed_per_trial(&design, &at(&["p"])), [true]);
    }
}
