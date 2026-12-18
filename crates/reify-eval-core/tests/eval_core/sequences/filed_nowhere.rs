//! Which solve's run is filed nowhere, decided from the reference (the
//! model), never from the core under test. Contract 6, "When nothing is
//! filed": a run is not filed "if a view-opener under one of its views
//! opened a view of its own". So no store holds the answer of such a
//! warm-started solve, and a store handed to another core carries nothing
//! for it (Leo's ruling of 2026-12-17 on esc-11997-3, "Not handed"). The
//! generator draws one such shape: the nested group's outer solve drawn
//! warm (`warm_solve_draws`). This is the definition the accepted-trial
//! check leaves out by (`accepted_trial`).

use super::design::{ModelPath, Start, ToyKind};
use super::reference::{Reference, Trial};

/// Whether the solve at `solve` is warm-started and some trial of it, as
/// `reference` ran it, met a view-opener that ran trials of its own.
// TODO(#11997): check 2 and the order check leave out this shape by this definition.
pub fn warm_solve_filed_nowhere(reference: &Reference, solve: &ModelPath) -> bool {
    let warm = reference
        .declared(solve)
        .is_some_and(|decl| decl.kind == ToyKind::Solve(Start::Warm));
    let nests = |trial: &Trial| trial.reference().openers_tried().next().is_some();
    warm && reference.trials(solve).iter().any(nests)
}

mod tests {
    use super::super::design::*;
    use super::super::under_r::{at, len_k, probed, r, read};
    use super::warm_solve_filed_nowhere;

    /// The element's solve in the len/k pattern, under its first element.
    fn inner() -> ModelPath {
        at(&["elems"]).child(index(0)).child(step("inner"))
    }

    #[test]
    fn a_warm_started_solve_whose_trials_met_a_view_opener_that_opened_a_view_is_filed_nowhere() {
        let design = len_k(Start::Warm);
        let mut reference = probed(&design, &at(&["solve"]));
        reference.answer(&inner()).expect("the design is valid");
        assert!(
            !reference.trials(&at(&["solve"])).is_empty(),
            "the outer solve ran trials"
        );
        assert!(
            warm_solve_filed_nowhere(&reference, &at(&["solve"])),
            "each trial of the outer solve meets the element's solve, which runs trials of its own"
        );
        assert!(
            !reference.trials(&inner()).is_empty(),
            "the element's solve ran trials"
        );
        assert!(
            !warm_solve_filed_nowhere(&reference, &inner()),
            "the element's solve is cold, and its trials nest nothing"
        );
    }

    #[test]
    fn a_cold_solve_whose_trials_met_a_view_opener_that_opened_a_view_is_not() {
        let design = len_k(Start::Cold);
        let reference = probed(&design, &at(&["solve"]));
        let trials = reference.trials(&at(&["solve"])).iter();
        let nesting = trials.filter(|trial| trial.reference().openers_tried().next().is_some());
        assert_ne!(
            nesting.count(),
            0,
            "the outer solve's trials met the element's solve, as warm-started"
        );
        assert!(!warm_solve_filed_nowhere(&reference, &at(&["solve"])));
    }

    #[test]
    fn a_warm_started_solve_whose_trials_meet_no_view_opener_is_not() {
        let offers = |ints: &[i64]| problem(ints.iter().map(|int| vec![Part::Int(*int)]), 1);
        let design = r(
            [
                (
                    "solve",
                    warm_solve(input("problem"), [read(&["n"])], [read(&["k"])]),
                ),
                ("n", solved_int(read(&["solve"]), 0)),
                ("k", cell([read(&["n"]), constant(int(-6))])),
            ],
            [(named("problem"), offers(&[8, 6]))],
        );
        let reference = probed(&design, &at(&["solve"]));
        assert!(
            !reference.trials(&at(&["solve"])).is_empty(),
            "the solve ran trials"
        );
        assert!(!warm_solve_filed_nowhere(&reference, &at(&["solve"])));
    }
}
