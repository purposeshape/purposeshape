//! Which solve's run is filed nowhere, decided from the reference (the
//! model), never from the core under test. Contract 6, "When nothing is
//! filed": a run is not filed "if a view-opener under one of its views
//! opened a view of its own". So no store holds the answer of such a
//! warm-started solve, and a store handed to another core carries nothing
//! for it (Leo's ruling of 2026-12-17 on esc-11997-3, "Not handed"). The
//! generator draws one such shape: the nested group's outer solve drawn
//! warm (`warm_solve_draws`). Check 2, the order check (`session`) and the
//! accepted-trial check (`accepted_trial`) all leave out by this one
//! definition: an answer worked out from such a solve's answer (contract
//! 6, "When nothing is filed"; contract 11, G0, as Leo's ruling of
//! 2026-12-17 on esc-11997-3 states it).

use std::collections::BTreeSet;

use super::dependence::{Seeds, depended};
use super::design::{ModelPath, Start, ToyKind};
use super::reference::{Reference, Trial};
use super::trials_rested_on::RestedOn;

/// Whether the solve at `solve` is warm-started and some trial of it, as
/// `reference` ran it, met a view-opener that ran trials of its own.
pub fn warm_solve_filed_nowhere(reference: &Reference, solve: &ModelPath) -> bool {
    let warm = reference
        .declared(solve)
        .is_some_and(|decl| decl.kind == ToyKind::Solve(Start::Warm));
    let nests = |trial: &Trial| trial.reference().openers_tried().next().is_some();
    warm && reference.trials(solve).iter().any(nests)
}

/// Whether the answer at `path`, as `reference` works it out, is worked out
/// from an answer no store can carry: `path` is a warm-started solve filed
/// nowhere (`warm_solve_filed_nowhere`), or its answer depended on one by
/// the reference's rule of dependence (`dependence`: through what its work
/// reached, its parent, its declaration or a declarer it read a passed
/// binding through), or it is a view-opener among whose trials' members
/// (`RestedOn`) is such an answer. Each member is answered outside the
/// trials first, so that a solve only a trial reached is judged too.
pub fn worked_out_from_an_answer_in_no_store(reference: &mut Reference, path: &ModelPath) -> bool {
    worked_out_from_answers_in_no_store(reference, std::slice::from_ref(path)).contains(path)
}

/// The places among `paths` for which `worked_out_from_an_answer_in_no_store`
/// holds, decided together, so that what the answers reached is judged once
/// for all of them.
pub fn worked_out_from_answers_in_no_store(
    reference: &mut Reference,
    paths: &[ModelPath],
) -> BTreeSet<ModelPath> {
    for path in paths {
        let _judged_by_the_case_check = reference.answer(path);
    }
    let openers = openers_with_their_members_answered(reference);
    let worked_out_from = worked_out_from_solves(reference, &openers, filed_nowhere(reference));
    paths
        .iter()
        .filter(|path| worked_out_from.contains(*path))
        .cloned()
        .collect()
}

/// The warm-started solves filed nowhere (`warm_solve_filed_nowhere`) that
/// some answer at `paths` is worked out from, by the same rule as
/// `worked_out_from_answers_in_no_store`, leaving out those among `paths`.
/// A session that demands `paths` asks for these too, so that the core
/// tells each and check 1 is handed it.
pub fn unstored_solves_worked_out_into(
    reference: &mut Reference,
    paths: &[ModelPath],
) -> Vec<ModelPath> {
    for path in paths {
        let _judged_by_the_case_check = reference.answer(path);
    }
    let openers = openers_with_their_members_answered(reference);
    let solves = filed_nowhere(reference);
    solves
        .into_iter()
        .filter(|solve| !paths.contains(solve))
        .filter(|solve| {
            let worked_out_from =
                worked_out_from_solves(reference, &openers, BTreeSet::from([solve.clone()]));
            paths.iter().any(|path| worked_out_from.contains(path))
        })
        .collect()
}

/// Every place `reference` answered that is a warm-started solve filed
/// nowhere.
fn filed_nowhere(reference: &Reference) -> BTreeSet<ModelPath> {
    reference
        .paths_answered()
        .filter(|place| warm_solve_filed_nowhere(reference, place))
        .cloned()
        .collect()
}

/// The places worked out from the answers at `solves`: what depended on
/// them (`dependence`), and each of `openers` among whose trials' members
/// is such a place, and so on to a fixed point.
fn worked_out_from_solves(
    reference: &mut Reference,
    openers: &[ModelPath],
    solves: BTreeSet<ModelPath>,
) -> BTreeSet<ModelPath> {
    let mut seeds = Seeds {
        supposed: solves,
        openers: BTreeSet::new(),
    };
    let mut worked_out_from = BTreeSet::new();
    while !seeds.supposed.is_empty() {
        worked_out_from = depended(&*reference, &seeds);
        let resting: Vec<ModelPath> = openers
            .iter()
            .filter(|opener| !worked_out_from.contains(*opener))
            .filter(|opener| {
                RestedOn::of(reference, opener).is_some_and(|rested_on| {
                    rested_on
                        .member_nodes()
                        .any(|node| worked_out_from.contains(node))
                })
            })
            .cloned()
            .collect();
        if resting.is_empty() {
            break;
        }
        seeds.supposed.extend(resting);
    }
    worked_out_from
}

/// The view-openers `reference` has run trials of, once each node member
/// of what their trials rested on is answered outside the trials too, and
/// so on for the openers those answers ran.
fn openers_with_their_members_answered(reference: &mut Reference) -> Vec<ModelPath> {
    let mut judged = BTreeSet::new();
    loop {
        let openers: Vec<ModelPath> = reference
            .openers_tried()
            .map(|(opener, _)| opener.clone())
            .filter(|opener| !judged.contains(opener))
            .collect();
        if openers.is_empty() {
            return judged.into_iter().collect();
        }
        for opener in openers {
            let members: Vec<ModelPath> = RestedOn::of(reference, &opener)
                .map(|rested_on| rested_on.member_nodes().cloned().collect())
                .unwrap_or_default();
            for member in &members {
                let _judged_by_the_case_check = reference.answer(member);
            }
            judged.insert(opener);
        }
    }
}

mod tests {
    use super::super::design::*;
    use super::super::reference::Reference;
    use super::super::under_r::{
        at, len_k, len_k_beside, probed, read, warm_solve_meeting_no_view_opener,
    };
    use super::{warm_solve_filed_nowhere, worked_out_from_an_answer_in_no_store};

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
        let design = warm_solve_meeting_no_view_opener();
        let reference = probed(&design, &at(&["solve"]));
        assert!(
            !reference.trials(&at(&["solve"])).is_empty(),
            "the solve ran trials"
        );
        assert!(!warm_solve_filed_nowhere(&reference, &at(&["solve"])));
    }

    /// The places of `design` for which `worked_out_from_an_answer_in_no_store`
    /// holds and for which it does not, among `places`, each decided on a
    /// reference of its own, so that what one place reached answers nothing
    /// for the next.
    fn left_out(design: &Inputs, places: &[ModelPath]) -> (Vec<ModelPath>, Vec<ModelPath>) {
        places.iter().cloned().partition(|place| {
            let mut reference = Reference::new(design.clone());
            worked_out_from_an_answer_in_no_store(&mut reference, place)
        })
    }

    #[test]
    fn a_warm_started_solve_filed_nowhere_and_each_answer_that_reads_it_are_worked_out_from_an_answer_in_no_store()
     {
        let places = [
            at(&["solve"]),
            at(&["len"]),
            at(&["elems"]),
            at(&["ck"]),
            inner(),
        ];
        let (out, kept) = left_out(&len_k(Start::Warm), &places);
        assert_eq!(
            out, places,
            "the outer solve, and len, elems, ck and the element's solve, which read it"
        );
        assert_eq!(kept, []);
    }

    #[test]
    fn nothing_in_the_len_k_pattern_with_its_outer_solve_cold_is_worked_out_from_an_answer_in_no_store()
     {
        let places = [
            at(&["solve"]),
            at(&["len"]),
            at(&["elems"]),
            at(&["ck"]),
            inner(),
        ];
        let (out, kept) = left_out(&len_k(Start::Cold), &places);
        assert_eq!(
            out,
            [],
            "a cold solve filed nowhere, over nothing warm, answers deterministically, so a fresh core works out the same answer"
        );
        assert_eq!(kept, places);
    }

    #[test]
    fn a_place_that_reads_nothing_a_warm_started_solve_filed_nowhere_gives_is_not_worked_out_from_an_answer_in_no_store()
     {
        let design = len_k_beside(
            Start::Warm,
            [("other", cell([input("other")]))],
            [(named("other"), int(4))],
        );
        let (out, kept) = left_out(&design, &[at(&["other"]), at(&["len"])]);
        assert_eq!(out, [at(&["len"])], "len reads the outer solve");
        assert_eq!(kept, [at(&["other"])], "other reads only its input");
    }

    /// r/t, a cold solve over m whose one constraint c = m + len - 3 reads
    /// len only through its view: len is a member of what its trials
    /// rested on, and nothing t reads outside its view reads len.
    #[test]
    fn a_view_opener_whose_trials_rested_on_a_reader_of_a_warm_started_solve_filed_nowhere_is_worked_out_from_an_answer_in_no_store()
     {
        let offers = problem((0..4).map(|int| vec![Part::Int(int)]), 1);
        let design = len_k_beside(
            Start::Warm,
            [
                (
                    "t",
                    solve(input("t.problem"), [read(&["m"])], [read(&["c"])]),
                ),
                ("m", solved_int(read(&["t"]), 0)),
                ("c", cell([read(&["m"]), read(&["len"]), constant(int(-3))])),
            ],
            [(named("t.problem"), offers)],
        );
        let (out, kept) = left_out(&design, &[at(&["t"]), at(&["m"])]);
        assert_eq!(
            out,
            [at(&["t"]), at(&["m"])],
            "t rests on len, and m reads t"
        );
        assert_eq!(kept, []);
    }

    #[test]
    fn a_warm_started_solve_whose_trials_meet_no_view_opener_and_its_reader_are_not_worked_out_from_an_answer_in_no_store()
     {
        let places = [at(&["solve"]), at(&["n"]), at(&["k"])];
        let (out, kept) = left_out(&warm_solve_meeting_no_view_opener(), &places);
        assert_eq!(out, []);
        assert_eq!(kept, places);
    }
}
