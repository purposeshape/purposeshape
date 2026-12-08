//! The gate: each family walked under the alphabets it is for, each walk
//! near 10,000 sessions, failing on a mismatch or on a count of design
//! section 6 its walk can reach and did not. `--nocapture` prints each
//! walk's counts.

use super::families::{two_cells_apart, two_cells_one_reading_the_other};
use super::moves::Alphabet;
use super::reached::Count;
use super::sessions::{Walk, walk};

/// Walks `walk`, failing on a mismatch, or where a count of `required` is
/// zero.
pub fn walked(walk_of: &Walk, required: &[Count]) {
    let Walk {
        family, alphabet, ..
    } = walk_of;
    let reached = walk(walk_of).unwrap_or_else(|mismatch| panic!("{mismatch}"));
    println!("{}, {}: {reached}", family.name, alphabet.name);
    let unreached = reached.unreached().into_iter();
    let missed: Vec<Count> = unreached.filter(|count| required.contains(count)).collect();
    assert!(
        missed.is_empty(),
        "{}, {}: the walk left these counts at zero: {missed:?}",
        family.name,
        alphabet.name
    );
}

/// The counts every walk reaches.
const EVERY_WALK: [Count; 3] = [Count::Sessions, Count::Moves, Count::AnswersCompared];

/// Edits in a row from the latest snapshot, the empty demand left out.
/// With no `Forget` the host holds every snapshot it made, so no index is
/// dropped; the family has no section and the alphabet no budget.
#[test]
fn two_cells_one_reading_the_other_walked_as_a_chain() {
    let family = two_cells_one_reading_the_other();
    let alphabet = Alphabet {
        demands: family.demand_ids().take(3).collect(),
        ..Alphabet::chain(&family)
    };
    let walk_of = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 5,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// Requests on one snapshot and its one edit. One edit makes two snapshots,
/// so no source is unfinished and inherited and no edit lands on an index;
/// with no `Forget` no index is dropped; no section, no budget.
#[test]
fn two_cells_one_reading_the_other_walked_as_requests() {
    let family = two_cells_one_reading_the_other();
    let alphabet = Alphabet::requests(&family);
    let walk_of = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// Requests with budgets on one snapshot and its one edit, at most two
/// live; what the requests walk cannot reach this cannot either.
#[test]
fn two_cells_apart_walked_with_budgets() {
    let family = two_cells_apart();
    let alphabet = Alphabet {
        most_live: 2,
        ..Alphabet::budgets(&family)
    };
    let walk_of = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 3,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::BudgetEndBesideLiveRequest,
        Count::BudgetEndInsideEvaluate,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}
