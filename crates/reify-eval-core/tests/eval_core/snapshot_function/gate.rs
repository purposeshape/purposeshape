//! The gate: each family walked under the alphabets it is for, each walk
//! at most about 10,000 sessions, failing on a mismatch or on a count
//! its walk can reach and did not. `--nocapture` prints
//! each walk's counts, and the most the work checks measured.

use super::families::{
    a_picker_beside_a_held_shape, a_picker_leaving_a_costly_arm,
    a_picker_leaving_an_arm_over_a_shape, two_cells_apart, two_cells_one_reading_the_other,
};
use super::family::{DemandId, Family, SnapshotNo};
use super::moves::{Alphabet, Move, On};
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
/// dropped; the family has no section and the alphabet no budget. With at
/// most three requests live, a fourth snapshot is asked on only after an
/// end, so three unfinished generations in a row are the next walk's.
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// After a request for [y] run to rest and one on the edit of a taking no
/// turn: up to three more moves, four requests live at most, so that a
/// fourth snapshot inherits from a third that inherited, unanswered, from a
/// second that did.
fn two_cells_one_reading_the_other_four_snapshots_deep() -> Walk {
    let family = two_cells_one_reading_the_other();
    let y = family.demand_labelled("[y]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let alphabet = Alphabet {
        demands: vec![y],
        most_live: 4,
        ..Alphabet::chain(&family)
    };
    Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), y), Move::Run, open(on_a, y)],
        longest: 3,
    }
}

#[test]
fn two_cells_one_reading_the_other_walked_four_snapshots_deep() {
    let required = [
        Count::StaleAnswerPossible,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
    ];
    let walk_of = two_cells_one_reading_the_other_four_snapshots_deep();
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// Three edits in a row, no request but the first given a turn.
#[test]
fn the_four_snapshot_walk_reaches_three_unfinished_generations() {
    let walk_of = two_cells_one_reading_the_other_four_snapshots_deep();
    let family = &walk_of.family;
    let y = family.demand_labelled("[y]");
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let back = On::Edited {
        from: SnapshotNo(2),
        edit: family.edit_labelled("a := 1"),
    };
    let after = [&walk_of.setup[..], &[open(on_u, y), open(back, y)]].concat();
    assert!(walk_of.enumerates(&after));
}

/// Requests on one snapshot and its one edit. One edit makes two snapshots,
/// so no source is unfinished and inherited and no edit lands on an index;
/// with no `Forget` no index is dropped; no section, no budget. The edit
/// changes a, which every path demanded reads, so nothing is told from
/// what was inherited alone.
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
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
        Count::BoundOfNothing,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

const FIRST: SnapshotNo = SnapshotNo(0);
const SECOND: SnapshotNo = SnapshotNo(1);

/// A request for `demand` on `on`, with no budget.
fn open(on: On, demand: DemandId) -> Move {
    Move::Open {
        on,
        demand,
        budget: None,
    }
}

/// `family`'s demands under `labels`.
fn demands(family: &Family, labels: &[&str]) -> Vec<DemandId> {
    let each = labels.iter().map(|label| family.demand_labelled(label));
    each.collect()
}

/// Edits in a row from the latest snapshot, each request for [r] or [ri],
/// on an edit of d and bs together or of u, which nothing reads.
fn a_picker_leaving_a_costly_arm_as_a_chain() -> Walk {
    let family = a_picker_leaving_a_costly_arm();
    let edits = ["d := 1 and bs := 3", "u := 1"];
    let alphabet = Alphabet {
        demands: demands(&family, &["[r]", "[ri]"]),
        edits: edits.map(|label| family.edit_labelled(label)).into(),
        ..Alphabet::chain(&family)
    };
    Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 4,
    }
}

/// No index is dropped (no `Forget`) and none is edited onto (one edit
/// that changes something from each snapshot, the edit of u never back).
#[test]
fn a_picker_leaving_a_costly_arm_walked_as_a_chain() {
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
    ];
    let walk_of = a_picker_leaving_a_costly_arm_as_a_chain();
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// Reader-first after one edit (r turned away from the box as its source
/// is finished) and over two (ri turned away, then edited again before the
/// source's confirmation moves).
#[test]
fn the_costly_arm_chain_walks_reader_first_after_one_edit_and_over_two() {
    let walk_of = a_picker_leaving_a_costly_arm_as_a_chain();
    let family = &walk_of.family;
    let r = family.demand_labelled("[r]");
    let ri = family.demand_labelled("[ri]");
    let both = family.edit_labelled("d := 1 and bs := 3");
    let u = family.edit_labelled("u := 1");
    let on_both = On::Edited {
        from: FIRST,
        edit: both,
    };
    let after_one = [
        open(On::Held(FIRST), r),
        Move::Run,
        open(on_both, r),
        Move::Run,
    ];
    let on_u = On::Edited {
        from: SECOND,
        edit: u,
    };
    let over_two = [
        open(On::Held(FIRST), ri),
        Move::Run,
        open(on_both, ri),
        open(on_u, ri),
    ];
    assert!(walk_of.enumerates(&after_one));
    assert!(walk_of.enumerates(&over_two));
}

/// Edits in a row from the latest snapshot, each request for [r]. The box
/// two reads below r is rebuilt where r leaves it: the walk counts the
/// boxes no demand needed and judges no work.
#[test]
fn a_picker_leaving_an_arm_over_a_shape_walked_as_a_chain() {
    let family = a_picker_leaving_an_arm_over_a_shape();
    let walk_of = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::CarelessBoxPossible,
    ];
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// After a request for [r, s] run to rest, a request for [r, s] on the edit
/// of a, bs and side, and a turn: the source's walk has deferred arms/[0]
/// and is held on s's section. Then up to three moves.
fn a_picker_beside_a_held_shape_after_a_held_edit() -> Walk {
    let family = a_picker_beside_a_held_shape();
    let r_and_s = family.demand_labelled("[r, s]");
    let on_all_three = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 1 and bs := 6 and side := 2"),
    };
    let setup = vec![
        open(On::Held(FIRST), r_and_s),
        Move::Run,
        open(on_all_three, r_and_s),
        Move::Turn,
    ];
    Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup,
        longest: 3,
    }
}

#[test]
fn a_picker_beside_a_held_shape_walked_after_a_held_edit() {
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
    ];
    let walk_of = a_picker_beside_a_held_shape_after_a_held_edit();
    walked(&walk_of, &[&EVERY_WALK[..], &required].concat());
}

/// An entry the held source deferred carried to its child, and passed over
/// at its walk's end; the source's altered nodes carried to its child.
#[test]
fn the_held_shape_walk_reaches_a_deferred_arm_and_the_child_of_a_held_source() {
    let walk_of = a_picker_beside_a_held_shape_after_a_held_edit();
    let family = &walk_of.family;
    let (arm, r) = (
        family.demand_labelled("[arms/[0]]"),
        family.demand_labelled("[r]"),
    );
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    assert!(walk_of.enumerates(&after(&[open(on_u, arm)])));
    assert!(walk_of.enumerates(&after(&[open(On::Held(SECOND), arm)])));
    assert!(walk_of.enumerates(&after(&[open(on_u, r), Move::Run])));
}
