//! One ignored test per question on which the reference and the judge
//! disagree, each walking its case of `families/disputed.rs`, whose head
//! comment says what disagrees, so that each cites its own owner and is
//! released alone. Three are faults of the reference, each with its fix
//! task; four are differences of reading that gate #11844 brings to Leo;
//! one is a gap of the judge's own evidence, with its task. Nothing runs
//! them until then: the offline lane's filter takes only `wider::`.

use crate::case::Case;
use crate::families::disputed;
use crate::gate::walked_cases;

fn walked(case: Case) {
    walked_cases("disputed", vec![case], &[]);
}

#[test]
#[ignore = "blocked on #13046 — the outer answer is what the first trial that showed nothing showed: an inner none found or an inner failure, by the order of candidates"]
fn the_answer_changes_with_which_nothing_is_tried_first() {
    walked(disputed::two_different_nothings());
}

#[test]
#[ignore = "blocked on #13047 — the reference tries the default's midpoint for fit only and decides 1 mm, which the `==` comparison puts below the listed 0 and 2 mm"]
fn a_middle_tried_for_fit_alone_loses_to_a_listed_value() {
    walked(disputed::a_middle_that_fits_but_misses_the_equality());
}

#[test]
#[ignore = "blocked on #11844 — an inner none found the outer unknown cannot affect: the reference leaves the constraint out, the definition takes the trial to show nothing (reading 3)"]
fn an_inner_none_found_the_outer_unknown_cannot_affect() {
    walked(disputed::an_inner_none_found_the_outer_unknown_cannot_affect());
}

#[test]
#[ignore = "blocked on #11844 — a lone fitting real value at the end of its list: the reference keeps it decided as listed, the definition answers no bound (readings 25, 15)"]
fn a_lone_fitting_value_at_the_end_of_its_list() {
    walked(disputed::a_lone_fitting_real_value_that_is_the_first_listed());
}

#[test]
#[ignore = "blocked on #11844 — two lone fitting reals in one part: the reference decides both as listed, the definition answers not built yet for several tied real unknowns (reading 25)"]
fn two_lone_fitting_reals_in_one_part() {
    walked(disputed::two_lone_fitting_reals_in_one_part());
}

#[test]
#[ignore = "blocked on #11844 — an `==` whose guard the unknown controls ends the reference's stretch, where 2.2 says an `==` never ends one: 7 mm against 7.5 mm"]
fn an_equality_ends_a_stretch() {
    walked(disputed::an_equality_under_a_guard_the_unknown_controls());
}

#[test]
#[ignore = "blocked on #13048 — an objective term under a guard fixed false is absent, so no link (1, \"Link\", ruled 2026-12-10), yet the reference ties the two unknowns it reads into one part"]
fn an_absent_objective_still_ties() {
    walked(disputed::an_objective_under_a_guard_that_is_always_false());
}

#[test]
#[ignore = "blocked on #13060 — the judge's evidence, not the reference: a term below that the owner's unknown reaches only through an inner unknown's solve is not seen as used (counts_pass relation's uses_term), so the judge answers 55 mm where the reference's 40 mm by most room is the entry's"]
fn a_term_below_used_through_an_inner_solve() {
    walked(disputed::a_term_below_used_through_an_inner_solve());
}
