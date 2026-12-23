//! The gate: each family of the snapshot-function check walked under the
//! alphabets it is for, each walk at most about 50,000 sessions, failing on
//! a mismatch or on a count its walk can reach and did not. `--nocapture`
//! prints each walk's counts, and the most the work checks measured. The
//! families added for the run checks are walked in `gate_runs`. The wider
//! walk (`snapshot_function_wider`) walks most of the same walks one move
//! longer, or two; the lists of demands by which it splits some of them are
//! kept here.

use super::families::{
    a_call_declaring_its_child, a_call_past_a_children_setting_and_its_reader,
    a_call_reading_another_call_s_child, a_cell_an_edit_leaves_as_it_was,
    a_cell_past_a_depth_setting, a_grandchild_under_a_call_declaring_its_child_only_when_on,
    a_measure_over_a_shape, a_member_reading_through_its_scope_s_binding,
    a_picker_beside_a_held_shape, a_picker_leaving_a_costly_arm,
    a_picker_leaving_an_arm_over_a_shape, a_reader_deferred_behind_an_earlier_read,
    a_ring_that_an_input_opens, a_slow_node_read_by_a_cell, a_solve_its_solved_part_and_a_probe,
    a_solve_whose_trials_read_a_member_past_a_depth_setting, two_cells_apart,
    two_cells_one_reading_the_other, two_solves_on_a_ring_while_g_is_present,
};
use super::family::{Rule, SnapshotNo};
use super::gate_walk::{FIRST, FIRST_REQUEST, GATE_MERGING, GateWalk, demands, open};
use super::moves::{Alphabet, Move, On, RequestNo};
use super::reached::Count;
use super::sessions::Walk;

/// Edits in a row from the latest snapshot, the empty demand left out.
/// With no `Forget` the host holds every snapshot it made, so no index is
/// dropped; the family has no section and the alphabet no budget. With at
/// most three requests live, a fourth snapshot is asked on only after an
/// end, so three unfinished generations in a row come only past an end: a
/// request run to rest, one on each of three edits in a row, and the
/// oldest ended before the last. The next walk reaches them without one.
pub(crate) fn two_cells_one_reading_the_other_as_a_chain() -> GateWalk {
    let family = two_cells_one_reading_the_other();
    let alphabet = Alphabet {
        demands: family.demand_ids().take(3).collect(),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 6,
        merging: GATE_MERGING,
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
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).runs_judged_one_move_shorter()
}

#[test]
fn two_cells_one_reading_the_other_walked_as_a_chain() {
    two_cells_one_reading_the_other_as_a_chain().walked();
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open each
/// (`GateWalk::opening`). The test below holds the list to the walk.
pub(crate) const AS_A_CHAIN_OPENED_FIRST: [&str; 3] = ["[x]", "[y]", "[x, y]"];

#[test]
fn two_cells_one_reading_the_other_as_a_chain_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_one_reading_the_other_as_a_chain();
    walk.assert_opens_first(&AS_A_CHAIN_OPENED_FIRST);
}

/// After a request for [y] run to rest and one on the edit of a taking no
/// turn: up to four more moves, four requests live at most, so that a
/// fourth snapshot inherits from a third that inherited, unanswered, from a
/// second that did.
pub(crate) fn two_cells_one_reading_the_other_four_snapshots_deep() -> GateWalk {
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
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), y), Move::Run, open(on_a, y)],
        longest: 4,
        merging: GATE_MERGING,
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
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_four_snapshots_deep() {
    two_cells_one_reading_the_other_four_snapshots_deep().walked();
}

/// Three edits in a row, no request but the first given a turn.
#[test]
fn the_four_snapshot_walk_reaches_three_unfinished_generations() {
    let walk_of = two_cells_one_reading_the_other_four_snapshots_deep().walk;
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
/// changes a, which every path demanded reads, so a request on it is told
/// from what it inherited alone only after an earlier step worked that
/// answer out again: [y] run to rest on the edit works x out, and its
/// demand then replaced by [x] is told x with no work.
pub(crate) fn two_cells_one_reading_the_other_as_requests() -> GateWalk {
    let family = two_cells_one_reading_the_other();
    let alphabet = Alphabet::requests(&family);
    let walk = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_as_requests() {
    two_cells_one_reading_the_other_as_requests().walked();
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open [y], and one those
/// that open [x, y] (`GateWalk::opening`). The parts that open [x] or [],
/// one move longer, cost more than the offline lane gives that file, so
/// their sessions are walked only here. The test below holds the list to
/// the walk.
pub(crate) const AS_REQUESTS_OPENED_FIRST: [&str; 4] = ["[x]", "[y]", "[x, y]", "[]"];

#[test]
fn two_cells_one_reading_the_other_as_requests_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_one_reading_the_other_as_requests();
    walk.assert_opens_first(&AS_REQUESTS_OPENED_FIRST);
}

/// Requests with budgets on one snapshot and its one edit, at most two
/// live; what the requests walk cannot reach this cannot either.
pub(crate) fn two_cells_apart_with_budgets() -> GateWalk {
    let family = two_cells_apart();
    let alphabet = Alphabet {
        most_live: 2,
        ..Alphabet::budgets(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::ReadsCompared,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_apart_walked_with_budgets() {
    two_cells_apart_with_budgets().walked();
}

/// The demands the walk's first move opens: the wider tests
/// (`snapshot_function_wider`) walk the parts that open [x], one test for
/// each budget (`GateWalk::opening`). The parts that open [y] or [x, y],
/// one move longer, cost more than the offline lane gives that file, so
/// their sessions are walked only here. The test below holds the list to
/// the walk.
pub(crate) const WITH_BUDGETS_OPENED_FIRST: [&str; 3] = ["[x]", "[y]", "[x, y]"];

#[test]
fn two_cells_apart_with_budgets_lists_the_demands_its_first_move_opens() {
    let walk = two_cells_apart_with_budgets();
    walk.assert_opens_first(&WITH_BUDGETS_OPENED_FIRST);
}

const SECOND: SnapshotNo = SnapshotNo(1);

/// Edits in a row from the latest snapshot, each request for [r] or [ri],
/// on an edit of d and bs together or of u, which nothing reads. No index
/// is dropped (no `Forget`) and none is edited onto (one edit that changes
/// something from each snapshot, the edit of u never back).
pub(crate) fn a_picker_leaving_a_costly_arm_as_a_chain() -> GateWalk {
    let family = a_picker_leaving_a_costly_arm();
    let edits = ["d := 1 and bs := 3", "u := 1"];
    let alphabet = Alphabet {
        demands: demands(&family, &["[r]", "[ri]"]),
        edits: edits.map(|label| family.edit_labelled(label)).into(),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_picker_leaving_a_costly_arm_walked_as_a_chain() {
    a_picker_leaving_a_costly_arm_as_a_chain().walked();
}

/// Reader-first after one edit (r turned away from the box as its source
/// is finished) and over two (ri turned away, then edited again before the
/// source's confirmation moves).
#[test]
fn the_costly_arm_chain_walks_reader_first_after_one_edit_and_over_two() {
    let walk_of = a_picker_leaving_a_costly_arm_as_a_chain().walk;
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
/// boxes no demand needed, judges no work, and must see R4 and R6 fail.
pub(crate) fn a_picker_leaving_an_arm_over_a_shape_as_a_chain() -> GateWalk {
    let family = a_picker_leaving_an_arm_over_a_shape();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoxesNoDemandNeeded,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::BoxMadeTwiceInOneNeed,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R4, Rule::R6])
}

#[test]
fn a_picker_leaving_an_arm_over_a_shape_walked_as_a_chain() {
    a_picker_leaving_an_arm_over_a_shape_as_a_chain().walked();
}

/// After a request for [r, s] run to rest, a request for [r, s] on the edit
/// of a, bs and side, and a turn: the source's walk has deferred arms/[0]
/// and is held on s's section. Then up to four moves.
pub(crate) fn a_picker_beside_a_held_shape_after_a_held_edit() -> GateWalk {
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
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup,
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_picker_beside_a_held_shape_walked_after_a_held_edit() {
    a_picker_beside_a_held_shape_after_a_held_edit().walked();
}

/// An entry the held source deferred carried to its child, and passed over
/// at its walk's end; the source's altered nodes carried to its child.
#[test]
fn the_held_shape_walk_reaches_a_deferred_arm_and_the_child_of_a_held_source() {
    let walk_of = a_picker_beside_a_held_shape_after_a_held_edit().walk;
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

/// After a request for [x] run to rest and one for [x] on the edit of a,
/// left unfinished: up to four more moves, each request for [x] or [y],
/// edits from any held snapshot, values dropped and any request ended. No
/// section, no budget.
pub(crate) fn two_cells_one_reading_the_other_branching() -> GateWalk {
    let family = two_cells_one_reading_the_other();
    let x = family.demand_labelled("[x]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let alphabet = Alphabet {
        demands: demands(&family, &["[x]", "[y]"]),
        ..Alphabet::branches(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), x), Move::Run, open(on_a, x)],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::IndexMadeAgain,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_as_branches() {
    two_cells_one_reading_the_other_branching().walked();
}

/// The request on the edit of a ended unanswered while the host holds its
/// snapshot, whose confirmation pauses until the closing probe asks there
/// again; and the host's value of that snapshot dropped, its index dropped
/// at the end, and the same edit asked on again.
#[test]
fn the_branches_walk_pauses_a_confirmation_and_drops_an_index_made_again() {
    let walk_of = two_cells_one_reading_the_other_branching().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let second = RequestNo(1);
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let paused = [Move::End { request: second }];
    let made_again = [
        Move::Forget { snapshot: SECOND },
        Move::End { request: second },
        open(on_a, x),
    ];
    assert!(walk_of.enumerates(&after(&paused)));
    assert!(walk_of.enumerates(&after(&made_again)));
}

/// After a request for [x] run to rest and a := 2 made in a move of its
/// own: up to four more moves, each request for [x] or [y] on the latest
/// snapshot or an edit of a held one, edits alone too, values dropped and
/// any request ended. No section, no budget.
pub(crate) fn two_cells_one_reading_the_other_edited_alone() -> GateWalk {
    let family = two_cells_one_reading_the_other();
    let x = family.demand_labelled("[x]");
    let a_is_2 = Move::Edit {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let alphabet = Alphabet {
        demands: demands(&family, &["[x]", "[y]"]),
        ..Alphabet::edits_alone(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), x), Move::Run, a_is_2],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::IndexMadeAgain,
        Count::EditOntoIndexedSnapshot,
        Count::EditedFromNoIndex,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_with_edits_alone() {
    two_cells_one_reading_the_other_edited_alone().walked();
}

/// The second snapshot first asked on after request 1 is ended and the
/// host's value of the first dropped, so that the first's index is
/// dropped; and a third made from the second, which has no index yet, and
/// asked on.
#[test]
fn the_edits_alone_walk_asks_first_on_an_edit_of_a_snapshot_with_no_index() {
    let walk_of = two_cells_one_reading_the_other_edited_alone().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let source_dropped = [
        Move::End {
            request: FIRST_REQUEST,
        },
        Move::Forget { snapshot: FIRST },
        open(On::Held(SECOND), x),
    ];
    let source_never_asked = [
        Move::Edit {
            from: SECOND,
            edit: family.edit_labelled("u := 1"),
        },
        open(On::Held(SnapshotNo(2)), x),
    ];
    assert!(walk_of.enumerates(&after(&source_dropped)));
    assert!(walk_of.enumerates(&after(&source_never_asked)));
}

/// Edits in a row from the latest snapshot, each request for [x] or [d].
/// No section, no budget, no `Forget`; neither edit is ever undone, so none
/// lands on an index.
pub(crate) fn a_reader_deferred_behind_an_earlier_read_as_a_chain() -> GateWalk {
    let family = a_reader_deferred_behind_an_earlier_read();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 6,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_reader_deferred_behind_an_earlier_read_walked_as_a_chain() {
    a_reader_deferred_behind_an_earlier_read_as_a_chain().walked();
}

/// x answered, then asked on the edit of b: d is deferred behind x's read
/// of q, and x, its reader, is dirty.
#[test]
fn the_deferred_reader_chain_defers_d_behind_x_s_read_of_q() {
    let walk_of = a_reader_deferred_behind_an_earlier_read_as_a_chain().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_b = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("b := 2"),
    };
    let deferred = [open(On::Held(FIRST), x), Move::Run, open(on_b, x)];
    assert!(walk_of.enumerates(&deferred));
}

/// Edits in a row from the latest snapshot, each request for [m], with
/// turns and waits. No budget, no `Forget`; neither edit is ever undone.
/// The measure never turns a reader away from a box, so no box a careless
/// core would make is possible here; the requests walk, whose demands
/// include the empty one, reaches it.
pub(crate) fn a_measure_over_a_shape_as_a_chain() -> GateWalk {
    let family = a_measure_over_a_shape();
    let alphabet = Alphabet {
        demands: demands(&family, &["[m]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 6,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_measure_over_a_shape_walked_as_a_chain() {
    a_measure_over_a_shape_as_a_chain().walked();
}

/// m answered, then asked on the edit of side and given a turn, which
/// leaves s's new section running; then asked on an edit of that snapshot,
/// which takes over s as an entry its source was answering again.
#[test]
fn the_measure_chain_inherits_an_entry_its_source_was_answering_again() {
    let walk_of = a_measure_over_a_shape_as_a_chain().walk;
    let family = &walk_of.family;
    let m = family.demand_labelled("[m]");
    let on_side = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("side := 2"),
    };
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let answering_again = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(on_side, m),
        Move::Turn,
        open(on_u, m),
    ];
    assert!(walk_of.enumerates(&answering_again));
}

/// After a request for [s] run to rest: up to four more moves, each
/// request for [m] or [s] on the latest snapshot or an edit of it, with
/// turns and waits. A first request for [m] on an edit of side asks for a
/// node no request asked before, which reads s while the new snapshot's
/// walk has s, inherited and dirty, to confirm.
pub(crate) fn a_measure_over_a_shape_asked_after_its_shape() -> GateWalk {
    let family = a_measure_over_a_shape();
    let s = family.demand_labelled("[s]");
    let alphabet = Alphabet {
        demands: demands(&family, &["[m]", "[s]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), s), Move::Run],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_measure_over_a_shape_walked_after_its_shape() {
    a_measure_over_a_shape_asked_after_its_shape().walked();
}

/// [s] asked on the edit of side, then [m] there before any run: m reads
/// s while the walk of the snapshot is still to confirm s.
#[test]
fn the_walk_after_a_shape_asks_its_measure_first_on_an_edit_of_side() {
    let walk_of = a_measure_over_a_shape_asked_after_its_shape().walk;
    let family = &walk_of.family;
    let (s, m) = (family.demand_labelled("[s]"), family.demand_labelled("[m]"));
    let on_side = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("side := 2"),
    };
    let measured = [open(on_side, s), open(On::Held(SECOND), m)];
    let after = [&walk_of.setup[..], &measured[..]].concat();
    assert!(walk_of.enumerates(&after));
}

/// Requests on the latest snapshot and its first edit, as the requests
/// walk makes them, but the host drains the core where that walk runs it:
/// `core.drain` takes a turn, delivers every section, takes every release
/// in and leaves the core at rest, so after it every live request holds
/// its answers (P3). Turns, waits, ends and `Replace` as there.
pub(crate) fn a_measure_over_a_shape_drained() -> GateWalk {
    let family = a_measure_over_a_shape();
    let alphabet = Alphabet {
        name: "requests, drained",
        demands: demands(&family, &["[m]", "[]"]),
        run: false,
        drain: true,
        ..Alphabet::requests(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_measure_over_a_shape_walked_drained() {
    a_measure_over_a_shape_drained().walked();
}

/// Requests for [m] and for nothing, on the latest snapshot and on each
/// edit of it; any request ended, any demand replaced, with turns and
/// waits. No budget, no `Forget`.
pub(crate) fn a_measure_over_a_shape_as_requests() -> GateWalk {
    let family = a_measure_over_a_shape();
    let alphabet = Alphabet {
        demands: demands(&family, &["[m]", "[]"]),
        edits: family.edit_ids().collect(),
        ..Alphabet::requests(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_measure_over_a_shape_walked_as_requests() {
    a_measure_over_a_shape_as_requests().walked();
}

/// A turn leaves s's section running; then the request's demand is
/// replaced by nothing and back, or the request is ended and m asked again.
#[test]
fn the_measure_requests_walk_replaces_and_ends_against_a_running_section() {
    let walk_of = a_measure_over_a_shape_as_requests().walk;
    let family = &walk_of.family;
    let (m, nothing) = (family.demand_labelled("[m]"), family.demand_labelled("[]"));
    let first = RequestNo(0);
    let running = [open(On::Held(FIRST), m), Move::Turn];
    let replaced = [
        Move::Replace {
            request: first,
            demand: nothing,
        },
        Move::Replace {
            request: first,
            demand: m,
        },
    ];
    let ended = [Move::End { request: first }, open(On::Held(FIRST), m)];
    assert!(walk_of.enumerates(&[&running[..], &replaced].concat()));
    assert!(walk_of.enumerates(&[&running[..], &ended].concat()));
}

/// After a request for [m] given a turn, which leaves s's section running,
/// and a request for [m] on the edit of u, whose lookup of s meets the run
/// of that box on the snapshot it was edited from: up to four more moves
/// of the measure requests walk. The next turn or run joins the run in
/// flight; after it, the joined run's own request ended while the joiner
/// waits on it, the joiner's demand replaced, or a further edit.
pub(crate) fn a_measure_over_a_shape_joined() -> GateWalk {
    let requests = a_measure_over_a_shape_as_requests().walk;
    let family = &requests.family;
    let m = family.demand_labelled("[m]");
    let on_u = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("u := 1"),
    };
    let walk = Walk {
        setup: vec![open(On::Held(FIRST), m), Move::Turn, open(on_u, m)],
        longest: 4,
        ..requests
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_measure_over_a_shape_walked_joined() {
    a_measure_over_a_shape_joined().walked();
}

/// After the join, the joined run's own request ended while the joiner
/// waits on it; and the joiner's demand replaced by nothing, then the run's
/// own request ended.
#[test]
fn the_joined_measure_walk_ends_the_joined_run_s_request_and_replaces_the_joiner_s_demand() {
    let walk_of = a_measure_over_a_shape_joined().walk;
    let nothing = walk_of.family.demand_labelled("[]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let (starter, joiner) = (RequestNo(0), RequestNo(1));
    let ended = [Move::Turn, Move::End { request: starter }, Move::Wait];
    let replaced = [
        Move::Turn,
        Move::Replace {
            request: joiner,
            demand: nothing,
        },
        Move::End { request: starter },
    ];
    assert!(walk_of.enumerates(&after(&ended)));
    assert!(walk_of.enumerates(&after(&replaced)));
}

/// Edits in a row from the latest snapshot, each request for [r] or [c]:
/// the children setting set to 2, under which c fails, and to 3, and i.
/// No section, no budget, no `Forget`.
pub(crate) fn a_call_past_a_children_setting_and_its_reader_as_a_chain() -> GateWalk {
    let family = a_call_past_a_children_setting_and_its_reader();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R2, Rule::R4])
}

#[test]
fn a_call_past_a_children_setting_and_its_reader_walked_as_a_chain() {
    a_call_past_a_children_setting_and_its_reader_as_a_chain().walked();
}

/// Edits in a row from the latest snapshot, each request for [r] or
/// [call]: on set false and back, and u. No section, no budget, no
/// `Forget`.
pub(crate) fn a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain() -> GateWalk {
    let family = a_grandchild_under_a_call_declaring_its_child_only_when_on();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_grandchild_under_a_call_declaring_its_child_only_when_on_walked_as_a_chain() {
    a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain().walked();
}

/// Edits in a row from the latest snapshot, each request for [s] or [t]:
/// the depth setting set to 1, which cuts g/d in every trial, and to 2,
/// and k. No section, no budget, no `Forget`.
pub(crate) fn a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain() -> GateWalk {
    let family = a_solve_whose_trials_read_a_member_past_a_depth_setting();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R2, Rule::R4])
}

#[test]
fn a_solve_whose_trials_read_a_member_past_a_depth_setting_walked_as_a_chain() {
    a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain().walked();
}

/// Edits in a row from the latest snapshot, each request for [u1], [u2]
/// or both: g set, which closes the ring, and removed, which opens it, and
/// k2, which s2's constraint reads. No section, no budget, no `Forget`.
pub(crate) fn two_solves_on_a_ring_while_g_is_present_as_a_chain() -> GateWalk {
    let family = two_solves_on_a_ring_while_g_is_present();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

#[test]
fn two_solves_on_a_ring_while_g_is_present_walked_as_a_chain() {
    two_solves_on_a_ring_while_g_is_present_as_a_chain().walked();
}

/// Both unknowns asked on the initial snapshot, where s1's trials read u2
/// from s2; and u1 asked on the edit that closes the ring, and on the one
/// that opens it again.
#[test]
fn the_solve_ring_walk_asks_off_the_ring_on_it_and_off_it_again() {
    let walk_of = two_solves_on_a_ring_while_g_is_present_as_a_chain().walk;
    let family = &walk_of.family;
    let u1 = family.demand_labelled("[u1]");
    let both = family.demand_labelled("[u1, u2]");
    let closed = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("g := 0"),
    };
    let opened_again = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("g removed"),
    };
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    let around = [
        open(On::Held(FIRST), u1),
        open(closed, u1),
        open(opened_again, u1),
    ];
    assert!(walk_of.enumerates(&around));
}

/// Edits in a row from the latest snapshot, each request for [r] or [q's
/// child]: i set to 2 and back, and u. No section, no budget, no
/// `Forget`.
pub(crate) fn a_call_reading_another_call_s_child_as_a_chain() -> GateWalk {
    let family = a_call_reading_another_call_s_child();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

#[test]
fn a_call_reading_another_call_s_child_walked_as_a_chain() {
    a_call_reading_another_call_s_child_as_a_chain().walked();
}

/// Edits in a row from the latest snapshot, each request for [g/m] or
/// [g]: g's binding b re-pointed to seven and back, and u. No section, no
/// budget, no `Forget`.
pub(crate) fn a_member_reading_through_its_scope_s_binding_as_a_chain() -> GateWalk {
    let family = a_member_reading_through_its_scope_s_binding();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_member_reading_through_its_scope_s_binding_walked_as_a_chain() {
    a_member_reading_through_its_scope_s_binding_as_a_chain().walked();
}

/// Edits in a row from the latest snapshot, each request for [q]: the depth
/// setting raised, lowered and put back, and u, which nothing reads. No
/// section, no budget, no `Forget`. The family is not plain: no work is
/// judged.
pub(crate) fn a_cell_past_a_depth_setting_as_a_chain() -> GateWalk {
    let family = a_cell_past_a_depth_setting();
    let labels = ["depth := 3", "depth := 2", "depth := 1", "u := 1"];
    let alphabet = Alphabet {
        edits: labels.map(|label| family.edit_labelled(label)).to_vec(),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 6,
        merging: GATE_MERGING,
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_cell_past_a_depth_setting_walked_as_a_chain() {
    a_cell_past_a_depth_setting_as_a_chain().walked();
}

/// The same family, edits in a row from the latest snapshot, each request
/// for [q]: the children setting set to 1, under which top, declaring two
/// members, fails, and to 2, under which it does not, and u. An edit of
/// the setting either way removes top from what the new snapshot inherits,
/// because its check comes out otherwise (`limit_check`). No section, no
/// budget, no `Forget`; not plain.
pub(crate) fn a_cell_past_a_children_setting_as_a_chain() -> GateWalk {
    let family = a_cell_past_a_depth_setting();
    let labels = ["children := 1", "children := 2", "u := 1"];
    let alphabet = Alphabet {
        name: "chain over the children settings",
        edits: labels.map(|label| family.edit_labelled(label)).to_vec(),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 6,
        merging: GATE_MERGING,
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_cell_past_a_children_setting_walked_as_a_chain() {
    a_cell_past_a_children_setting_as_a_chain().walked();
}

/// q answered blocked, then asked under a depth setting of 3, which removes
/// g/t from what the new snapshot inherits and leaves q dirty; then asked
/// on an edit of that snapshot before its confirmation moves. And the
/// setting edited while the request on its source is unfinished.
#[test]
fn the_depth_chain_edits_the_setting_and_inherits_its_unfinished_confirmation() {
    let walk_of = a_cell_past_a_depth_setting_as_a_chain().walk;
    let family = &walk_of.family;
    let q = family.demand_labelled("[q]");
    let on_depth = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("depth := 3"),
    };
    let on_u = On::Edited {
        from: SECOND,
        edit: family.edit_labelled("u := 1"),
    };
    let taken_over = [
        open(On::Held(FIRST), q),
        Move::Run,
        open(on_depth, q),
        open(on_u, q),
    ];
    let source_unfinished = [open(On::Held(FIRST), q), open(on_depth, q)];
    assert!(walk_of.enumerates(&taken_over));
    assert!(walk_of.enumerates(&source_unfinished));
}

/// Edits in a row from the latest snapshot, each request for [y] or [x]:
/// a set to 2, which leaves x as it was, to 20, which changes it, and u,
/// which nothing reads. No section, no budget, no `Forget`. a := 2 is
/// never undone, yet an edit lands on an index: a := 2 after a := 20
/// makes again the snapshot a := 2 made, whose request is still live, once
/// the oldest request is ended so that a fourth can be opened.
pub(crate) fn a_cell_an_edit_leaves_as_it_was_as_a_chain() -> GateWalk {
    let family = a_cell_an_edit_leaves_as_it_was();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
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
        Count::BoundBelowDownstream,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_cell_an_edit_leaves_as_it_was_walked_as_a_chain() {
    a_cell_an_edit_leaves_as_it_was_as_a_chain().walked();
}

/// y answered, then asked on a := 2 and run to rest: x read a and answers
/// as before, so y, which read x, is confirmed without being resolved.
#[test]
fn the_cutoff_chain_edits_what_x_read_and_leaves_its_answer() {
    let walk_of = a_cell_an_edit_leaves_as_it_was_as_a_chain().walk;
    let family = &walk_of.family;
    let y = family.demand_labelled("[y]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let cut_off = [
        open(On::Held(FIRST), y),
        Move::Run,
        open(on_a, y),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&cut_off));
}

/// Edits in a row from the latest snapshot, each request for [m] or its
/// child: the call turned off and on again, given more, and u, which
/// nothing reads. No section, no budget, no `Forget`. The family is not
/// plain: no work is judged.
pub(crate) fn a_call_declaring_its_child_as_a_chain() -> GateWalk {
    let family = a_call_declaring_its_child();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

#[test]
fn a_call_declaring_its_child_walked_as_a_chain() {
    a_call_declaring_its_child_as_a_chain().walked();
}

/// m answered, then asked on the edit of i, which m reads before it
/// declares its child, so the child it declared is answered again; and m
/// answered, then asked on the edit of on, which m reads alike, and its
/// child asked beside it, no longer declared.
#[test]
fn the_call_chain_answers_a_declared_child_again_and_asks_one_no_longer_declared() {
    let walk_of = a_call_declaring_its_child_as_a_chain().walk;
    let family = &walk_of.family;
    let (m, child) = (
        family.demand_labelled("[m]"),
        family.demand_labelled("[m's child]"),
    );
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    let given_more = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(edited("i := 2"), m),
    ];
    let turned_off = [
        open(On::Held(FIRST), m),
        Move::Run,
        open(edited("on := false"), m),
        open(On::Held(SECOND), child),
    ];
    assert!(walk_of.enumerates(&given_more));
    assert!(walk_of.enumerates(&turned_off));
}

/// Edits in a row from the latest snapshot, each request for the solve,
/// its solved part or the probe: k, which the constraint and both the
/// probe's reads read, and u, which nothing reads. No section, no budget,
/// no `Forget`; neither edit is ever undone, so none lands on an index.
pub(crate) fn a_solve_its_solved_part_and_a_probe_as_a_chain() -> GateWalk {
    let family = a_solve_its_solved_part_and_a_probe();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::LogWithReadsThatDependedAndDidNot,
        Count::LogToldWithNoBodyRun,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0])
}

#[test]
fn a_solve_its_solved_part_and_a_probe_walked_as_a_chain() {
    a_solve_its_solved_part_and_a_probe_as_a_chain().walked();
}

/// The solve, or its solved part, answered and then asked on the edit of
/// k, which only the solve's view reads; and the probe answered and asked
/// on the edit of u, which nothing reads, so its log is inherited.
#[test]
fn the_solve_chain_edits_what_the_views_read_and_inherits_the_probe_s_log() {
    let walk_of = a_solve_its_solved_part_and_a_probe_as_a_chain().walk;
    let family = &walk_of.family;
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    for label in ["[s]", "[t]"] {
        let asked = family.demand_labelled(label);
        let on_k = [
            open(On::Held(FIRST), asked),
            Move::Run,
            open(edited("k := -2"), asked),
        ];
        assert!(walk_of.enumerates(&on_k), "{label}");
    }
    let probe = family.demand_labelled("[probe]");
    let inherited = [
        open(On::Held(FIRST), probe),
        Move::Run,
        open(edited("u := 1"), probe),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&inherited));
}

/// Edits in a row from the latest snapshot, each request for p, q or r:
/// g removed, which opens the ring, set again, which closes it, and a,
/// which q reads. No section, no budget, no `Forget`.
pub(crate) fn a_ring_that_an_input_opens_as_a_chain() -> GateWalk {
    let family = a_ring_that_an_input_opens();
    let alphabet = Alphabet {
        demands: demands(&family, &["[p]", "[q]", "[r]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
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
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

#[test]
fn a_ring_that_an_input_opens_walked_as_a_chain() {
    a_ring_that_an_input_opens_as_a_chain().walked();
}

/// Requests for p, q, both and nothing, on the initial snapshot and on the
/// one g removed makes, at most two live; any request ended, any demand
/// replaced. No section, no budget, no `Forget`.
pub(crate) fn a_ring_that_an_input_opens_as_requests() -> GateWalk {
    let family = a_ring_that_an_input_opens();
    let alphabet = Alphabet {
        demands: demands(&family, &["[p]", "[q]", "[p, q]", "[]"]),
        most_live: 2,
        ..Alphabet::requests(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

#[test]
fn a_ring_that_an_input_opens_walked_as_requests() {
    a_ring_that_an_input_opens_as_requests().walked();
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open each
/// (`GateWalk::opening`). The test below holds the list to the walk.
pub(crate) const RING_AS_REQUESTS_OPENED_FIRST: [&str; 4] = ["[p]", "[q]", "[p, q]", "[]"];

#[test]
fn a_ring_that_an_input_opens_as_requests_lists_the_demands_its_first_move_opens() {
    let walk = a_ring_that_an_input_opens_as_requests();
    walk.assert_opens_first(&RING_AS_REQUESTS_OPENED_FIRST);
}

/// The ring entered at p and then asked at q, and the other way round,
/// each in two requests and in one, and with the second request opened
/// before the first was run.
#[test]
fn the_ring_requests_walk_enters_the_ring_at_either_path_and_splits_it_either_way() {
    let walk_of = a_ring_that_an_input_opens_as_requests().walk;
    let family = &walk_of.family;
    let [p, q, both] = ["[p]", "[q]", "[p, q]"].map(|label| family.demand_labelled(label));
    for (first, second) in [(p, q), (q, p)] {
        let after = [
            open(On::Held(FIRST), first),
            Move::Run,
            open(On::Held(FIRST), second),
        ];
        let before = [
            open(On::Held(FIRST), first),
            open(On::Held(FIRST), second),
            Move::Run,
        ];
        assert!(walk_of.enumerates(&after));
        assert!(walk_of.enumerates(&before));
    }
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
}

/// x answered, its request ended, and x asked on u := 1 and run: x is
/// found in the store, with no index inherited.
#[test]
fn the_two_cells_chain_finds_x_again_without_inheriting() {
    let walk_of = two_cells_one_reading_the_other_as_a_chain().walk;
    let family = &walk_of.family;
    let x = family.demand_labelled("[x]");
    let on_u = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("u := 1"),
    };
    let found_again = [
        open(On::Held(FIRST), x),
        Move::Run,
        Move::End {
            request: FIRST_REQUEST,
        },
        open(on_u, x),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&found_again));
}

/// The slow family as a chain over [r], with turns and waits: a turn leaves
/// p's section running with r shown intermediate on p's partial, from a
/// display run of r's body (contract 9), and an edit may then be asked on.
pub(crate) fn a_slow_node_read_by_a_cell_as_a_chain() -> GateWalk {
    let family = a_slow_node_read_by_a_cell();
    let alphabet = Alphabet {
        demands: demands(&family, &["[r]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::IntermediateTold,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
        Count::LastFinalBesideAnIntermediate,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_slow_node_read_by_a_cell_walked_as_a_chain() {
    a_slow_node_read_by_a_cell_as_a_chain().walked();
}

/// The slow family as the chain over [r] above, with the kernel armed for
/// one transient fault, once, at any point of a session: a slow section
/// meets it and fails outside the inputs, so r is told pending, carrying
/// the last final result r had where it had one, and then the final, once
/// another request on its snapshot works r out, the closing probe's
/// among them (contract 9, as Leo ruled Q-C10, esc-10574-4: "Told the
/// final"). A later snapshot runs p again, since a transient failure does
/// not survive. P11 judges what `Core::last_final` gives beside each
/// answer, pending answers among them.
pub(crate) fn a_slow_node_read_by_a_cell_with_a_fault() -> GateWalk {
    let family = a_slow_node_read_by_a_cell();
    let alphabet = Alphabet {
        name: "chain with a fault",
        demands: demands(&family, &["[r]"]),
        fault: true,
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 5,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::IntermediateTold,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::PendingTold,
        Count::FinalAfterPending,
        Count::LastFinalGiven,
        Count::LastFinalBesideAnIntermediate,
        Count::LastFinalBesideAPending,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_slow_node_read_by_a_cell_walked_with_a_fault() {
    a_slow_node_read_by_a_cell_with_a_fault().walked();
}

/// The session the wider fault walk once failed R2 at: [r] opened on the
/// first snapshot and on n := 300, the fault armed, a turn, and the first
/// request ended. The section of request 1's slow body spends the fault,
/// and its body is dropped at the End before the result is delivered, so
/// no body failed outside the inputs and no slow completion is taken out
/// of R2's count. It requires a run dropped for a cause, so that it reds
/// where the session no longer drops the run that spent the fault.
#[test]
fn a_fault_spent_by_the_run_of_an_ended_request_takes_no_slow_completion_away() {
    let mut walk = a_slow_node_read_by_a_cell_with_a_fault().walk;
    let family = &walk.family;
    let r = family.demand_labelled("[r]");
    let on_n = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("n := 300"),
    };
    walk.setup = vec![
        open(On::Held(FIRST), r),
        open(on_n, r),
        Move::Fault,
        Move::Turn,
        Move::End {
            request: FIRST_REQUEST,
        },
    ];
    walk.longest = 0;
    GateWalk::new(walk, &[Count::DroppedForACause]).walked();
}
