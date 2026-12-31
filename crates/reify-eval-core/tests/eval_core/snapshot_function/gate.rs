//! The gate: each family of the snapshot-function check walked under the
//! alphabets it is for, each walk at most about 50,000 sessions, failing on
//! a mismatch or on a count its walk can reach and did not. On a design
//! with a section, which sessions merge turns on the kernel's thread, so a
//! walk of one requires a count only where every run reaches it with a
//! margin (.claude/skills/eval-core-snapshot-function/SKILL.md, "A count
//! holds for one build's draw"). `--nocapture` prints each walk's counts,
//! and the most the work checks measured. The families added for the run
//! checks are walked in `gate_runs`. The walks are here, with the one list
//! of them (`gate_walks`); their tests, and the tests of what some of them
//! reach, are in `gate_tests`, so this file holds no test. The wider walk
//! (`snapshot_function_wider`) walks most of the same walks one move
//! longer, or two; the lists of demands by which it splits some of them are
//! kept here.

use reify_eval_core::Priority;

use super::families::{
    a_call_declaring_its_child, a_call_past_a_children_setting_and_its_reader,
    a_call_reading_another_call_s_child, a_cell_an_edit_leaves_as_it_was,
    a_cell_past_a_depth_setting, a_grandchild_under_a_call_declaring_its_child_only_when_on,
    a_measure_over_a_shape, a_member_reading_through_its_scope_s_binding,
    a_picker_beside_a_held_shape, a_picker_leaving_a_costly_arm,
    a_picker_leaving_an_arm_over_a_shape, a_picker_leaving_an_arm_three_reads_over_a_shape,
    a_picker_leaving_an_arm_two_reads_over_a_shape, a_reader_deferred_behind_an_earlier_read,
    a_ring_that_an_input_opens, a_slow_node_read_by_a_cell, a_solve_its_solved_part_and_a_probe,
    a_solve_whose_trials_read_a_member_past_a_depth_setting, two_cells_apart,
    two_cells_one_reading_the_other, two_cells_one_reading_the_other_with_two_unread_edits,
    two_solves_on_a_ring_while_g_is_present,
};
use super::family::{Family, Rule};
use super::gate_walk::{FIRST, GATE_MERGING, GateWalk, demands, gate_walk_list, open};
use super::id_order;
use super::moves::{Allowed, Alphabet, Ends, LOWEST, Move, On};
use super::reached::Count;
use super::sessions::{Merging, Walk};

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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).runs_judged_one_move_shorter()
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open each
/// (`GateWalk::opening`). A test in `gate_tests` holds the list to the walk.
pub(crate) const AS_A_CHAIN_OPENED_FIRST: [&str; 3] = ["[x]", "[y]", "[x, y]"];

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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open [y], and one those
/// that open [x, y] (`GateWalk::opening`). The parts that open [x] or [],
/// one move longer, cost more than the offline lane gives that file, so
/// their sessions are walked only here. A test in `gate_tests` holds the
/// list to the walk.
pub(crate) const AS_REQUESTS_OPENED_FIRST: [&str; 4] = ["[x]", "[y]", "[x, y]", "[]"];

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
        Count::PausedConfirmationResumed,
        Count::BudgetEndBesideLiveRequest,
        Count::BudgetEndInsideEvaluate,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// The demands the walk's first move opens: the wider tests
/// (`snapshot_function_wider`) walk the parts that open [x], one test for
/// each budget (`GateWalk::opening`). The parts that open [y] or [x, y],
/// one move longer, cost more than the offline lane gives that file, so
/// their sessions are walked only here. A test in `gate_tests` holds the
/// list to the walk.
pub(crate) const WITH_BUDGETS_OPENED_FIRST: [&str; 3] = ["[x]", "[y]", "[x, y]"];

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
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// Edits in a row from the latest snapshot, each request for [r]. The box
/// one read below the arm r leaves is not made with its new side where r
/// leaves it: P7, P8 and every run rule judge the walk.
pub(crate) fn a_picker_leaving_an_arm_over_a_shape_as_a_chain() -> GateWalk {
    a_picker_leaving_an_arm_over_a_box_as_a_chain(a_picker_leaving_an_arm_over_a_shape())
}

/// The same walk of the box two reads below the arm r leaves.
pub(crate) fn a_picker_leaving_an_arm_two_reads_over_a_shape_as_a_chain() -> GateWalk {
    a_picker_leaving_an_arm_over_a_box_as_a_chain(a_picker_leaving_an_arm_two_reads_over_a_shape())
}

/// The same walk of the box three reads below the arm r leaves.
pub(crate) fn a_picker_leaving_an_arm_three_reads_over_a_shape_as_a_chain() -> GateWalk {
    let family = a_picker_leaving_an_arm_three_reads_over_a_shape();
    a_picker_leaving_an_arm_over_a_box_as_a_chain(family)
}

/// `family`, a picker leaving an arm with a box below it, walked as a
/// chain: edits in a row from the latest snapshot, each request for [r].
fn a_picker_leaving_an_arm_over_a_box_as_a_chain(family: Family) -> GateWalk {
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
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::IndexMadeAgain,
        Count::EditOntoIndexedSnapshot,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// After a request for [y] run to rest and one for [y] on the edit a := 2,
/// left unfinished: up to four more moves, each request for [x] or [y],
/// on the latest snapshot or on an edit a := 2, u := 1 or v := 1 of any
/// held snapshot; any request ended, four live at most. No value dropped,
/// no section, no budget. y reads x, so a source whose live demands name
/// y keeps x for y's read alone, and [x] on an edit of it leaves out a
/// root of what it kept (task #12070); [x] on the source's other edit
/// meets what the first worked out, remembered on the source, with the
/// source unchanged since, or changed by its own request's answers, which
/// answer x and y again for a := 2.
pub(crate) fn two_cells_one_reading_the_other_narrowed_on_siblings() -> GateWalk {
    let family = two_cells_one_reading_the_other_with_two_unread_edits();
    let y = family.demand_labelled("[y]");
    let on_a = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("a := 2"),
    };
    let edits = ["a := 2", "u := 1", "v := 1"];
    let alphabet = Alphabet {
        name: "branches, siblings, four live",
        edits: edits.map(|edit| family.edit_labelled(edit)).to_vec(),
        demands: demands(&family, &["[x]", "[y]"]),
        forget: false,
        most_live: 4,
        ..Alphabet::branches(&family)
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
        Count::NarrowedFirstRequest,
        Count::NarrowedAgainOnAnUnchangedSource,
        Count::NarrowedAgainOnAChangedSource,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::IndexMadeAgain,
        Count::EditOntoIndexedSnapshot,
        Count::EditedFromNoIndex,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::RunInFlightJoined,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::DroppedForACause,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// The host calls of leaf τ, over a design with a section: after a request
/// for [m] with no budget at the lowest priority, up to four more moves,
/// two requests live at most: a second request for [m] on the first
/// snapshot or on an edit of it, at the lowest priority or above it, with
/// no budget or with one of no ticks, so that one tick while it is owed an
/// answer ends it at the next turn; the clock moved on; the wake handle
/// used while the section runs; either request ended. No path budget, no
/// `Forget`, no `Replace`. A session holding a live time budget is never
/// merged: its core gives no fingerprint.
pub(crate) fn a_measure_over_a_shape_scheduled() -> GateWalk {
    let family = a_measure_over_a_shape();
    let m = family.demand_labelled("[m]");
    let alphabet = Alphabet {
        name: "scheduled",
        demands: vec![m],
        priorities: vec![LOWEST, Priority::new(1)],
        budgets: vec![Allowed::Unbounded, Allowed::Ticks(0)],
        ends: Ends::Any,
        tick: true,
        wake: true,
        most_live: 2,
        most_snapshots: 2,
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), m)],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::SourceWithSectionInFlight,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::DroppedForACause,
        Count::ReadersChecked,
        Count::OpenedAboveAnother,
        Count::TimeEndBesideLiveRequest,
        Count::LiveThoughTheClockPassedItsLimit,
        Count::WokenWithASectionRunning,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::SourceWithSectionInFlight,
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// The walk of a call past a children setting and its reader with the
/// snapshots edited by children := 2 and then by i := 2 in the order
/// `order` by their ids: their places, 0 and 1, least id first.
///
/// Edits in a row from the latest snapshot, each request for [r] or [c]:
/// the children setting set to 2, under which c fails, and to 3, and i.
/// No section, no budget, no `Forget`.
fn a_call_past_a_children_setting_and_its_reader_with_ids(order: [usize; 2]) -> GateWalk {
    let family_of = |n| a_call_past_a_children_setting_and_its_reader(2 * n, 2 * n + 1);
    let family = id_order::in_order(&order, family_of, |family| {
        let edits = ["children := 2", "i := 2 and another u"];
        id_order::edited_in_turn(family, &edits).split_off(1)
    });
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
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// The walk with the id of the snapshot i := 2 makes less than its
/// source's: the order in which a cell body runs for a result another
/// filed, so in which R2 and R4 fail (`gate_tests` plays the session in
/// every order). The walk sets the order because the build would otherwise
/// draw it, and in the other it sees neither rule fail.
pub(crate) fn a_call_past_a_children_setting_and_its_reader_as_a_chain() -> GateWalk {
    let walk = a_call_past_a_children_setting_and_its_reader_with_ids([1, 0]);
    walk.failing(&[Rule::R0, Rule::R2, Rule::R4])
}

/// The same walk with the two ids the other way round, in which no cell
/// body runs twice: its family asserts R2 and R4. It is not on the list
/// below, and a test of its own in `gate_tests` walks it; so it merges
/// nothing, since merging's soundness test holds only the walks listed.
pub(crate) fn a_call_past_a_children_setting_and_its_reader_as_a_chain_ordered_above() -> GateWalk {
    let mut walk = a_call_past_a_children_setting_and_its_reader_with_ids([0, 1]);
    walk.walk.family.asserted.extend([Rule::R2, Rule::R4]);
    walk.walk.merging = Merging::Never;
    walk.failing(&[Rule::R0])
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
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R2, Rule::R4])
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
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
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
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::BoundBelowDownstream,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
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
        Count::PausedConfirmationResumed,
        Count::LogWithReadsThatDependedAndDidNot,
        Count::LogToldWithNoBodyRun,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::RanTogether,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0])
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
        Count::PausedConfirmationResumed,
        Count::EditOntoIndexedSnapshot,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::ExactSessionOverTwoSnapshots,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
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
        Count::PausedConfirmationResumed,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::ExactSessionOverTwoSnapshots,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0, Rule::R3, Rule::R4])
}

/// The demands the walk's first move opens: one wider test
/// (`snapshot_function_wider`) walks the parts that open each
/// (`GateWalk::opening`). A test in `gate_tests` holds the list to the walk.
pub(crate) const RING_AS_REQUESTS_OPENED_FIRST: [&str; 4] = ["[p]", "[q]", "[p, q]", "[]"];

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
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::IntermediateTold,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
        Count::LastFinalBesideAnIntermediate,
    ];
    GateWalk::of_the_gate(walk, &required)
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
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::IntermediateTold,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
        Count::PendingTold,
        Count::FinalAfterPending,
        Count::LastFinalBesideAnIntermediate,
        Count::LastFinalBesideAPending,
    ];
    GateWalk::of_the_gate(walk, &required)
}

// The one list of this file's walks, each entry a gate test's name and
// the function that builds the walk it walks: `WALKS` below
// (`gate_walk::gate_walk_list`), and each walk's test in `gate_tests.rs`
// (`gate_walk::gate_walk_tests`). One walk of this file is not on it, so
// merging's tests do not hold it:
// `a_call_past_a_children_setting_and_its_reader_as_a_chain_ordered_above`,
// which merges nothing and has a test of its own in `gate_tests.rs`.
macro_rules! gate_walks {
    ($make:ident) => {
        $make! {
            two_cells_one_reading_the_other_walked_as_a_chain
                => two_cells_one_reading_the_other_as_a_chain;
            two_cells_one_reading_the_other_walked_four_snapshots_deep
                => two_cells_one_reading_the_other_four_snapshots_deep;
            two_cells_one_reading_the_other_walked_as_requests
                => two_cells_one_reading_the_other_as_requests;
            two_cells_apart_walked_with_budgets
                => two_cells_apart_with_budgets;
            a_picker_leaving_a_costly_arm_walked_as_a_chain
                => a_picker_leaving_a_costly_arm_as_a_chain;
            a_picker_leaving_an_arm_over_a_shape_walked_as_a_chain
                => a_picker_leaving_an_arm_over_a_shape_as_a_chain;
            a_picker_leaving_an_arm_two_reads_over_a_shape_walked_as_a_chain
                => a_picker_leaving_an_arm_two_reads_over_a_shape_as_a_chain;
            a_picker_leaving_an_arm_three_reads_over_a_shape_walked_as_a_chain
                => a_picker_leaving_an_arm_three_reads_over_a_shape_as_a_chain;
            a_picker_beside_a_held_shape_walked_after_a_held_edit
                => a_picker_beside_a_held_shape_after_a_held_edit;
            two_cells_one_reading_the_other_walked_as_branches
                => two_cells_one_reading_the_other_branching;
            two_cells_one_reading_the_other_walked_with_edits_alone
                => two_cells_one_reading_the_other_edited_alone;
            two_cells_one_reading_the_other_walked_narrowed_on_siblings
                => two_cells_one_reading_the_other_narrowed_on_siblings;
            a_reader_deferred_behind_an_earlier_read_walked_as_a_chain
                => a_reader_deferred_behind_an_earlier_read_as_a_chain;
            a_measure_over_a_shape_walked_as_a_chain
                => a_measure_over_a_shape_as_a_chain;
            a_measure_over_a_shape_walked_after_its_shape
                => a_measure_over_a_shape_asked_after_its_shape;
            a_measure_over_a_shape_walked_drained
                => a_measure_over_a_shape_drained;
            a_measure_over_a_shape_walked_as_requests
                => a_measure_over_a_shape_as_requests;
            a_measure_over_a_shape_walked_joined
                => a_measure_over_a_shape_joined;
            a_measure_over_a_shape_walked_scheduled
                => a_measure_over_a_shape_scheduled;
            a_call_past_a_children_setting_and_its_reader_walked_as_a_chain
                => a_call_past_a_children_setting_and_its_reader_as_a_chain;
            a_grandchild_under_a_call_declaring_its_child_only_when_on_walked_as_a_chain
                => a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain;
            a_solve_whose_trials_read_a_member_past_a_depth_setting_walked_as_a_chain
                => a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain;
            two_solves_on_a_ring_while_g_is_present_walked_as_a_chain
                => two_solves_on_a_ring_while_g_is_present_as_a_chain;
            a_call_reading_another_call_s_child_walked_as_a_chain
                => a_call_reading_another_call_s_child_as_a_chain;
            a_member_reading_through_its_scope_s_binding_walked_as_a_chain
                => a_member_reading_through_its_scope_s_binding_as_a_chain;
            a_cell_past_a_depth_setting_walked_as_a_chain
                => a_cell_past_a_depth_setting_as_a_chain;
            a_cell_past_a_children_setting_walked_as_a_chain
                => a_cell_past_a_children_setting_as_a_chain;
            a_cell_an_edit_leaves_as_it_was_walked_as_a_chain
                => a_cell_an_edit_leaves_as_it_was_as_a_chain;
            a_call_declaring_its_child_walked_as_a_chain
                => a_call_declaring_its_child_as_a_chain;
            a_solve_its_solved_part_and_a_probe_walked_as_a_chain
                => a_solve_its_solved_part_and_a_probe_as_a_chain;
            a_ring_that_an_input_opens_walked_as_a_chain
                => a_ring_that_an_input_opens_as_a_chain;
            a_ring_that_an_input_opens_walked_as_requests
                => a_ring_that_an_input_opens_as_requests;
            a_slow_node_read_by_a_cell_walked_as_a_chain
                => a_slow_node_read_by_a_cell_as_a_chain;
            a_slow_node_read_by_a_cell_walked_with_a_fault
                => a_slow_node_read_by_a_cell_with_a_fault;
        }
    };
}
pub(crate) use gate_walks;

gate_walks!(gate_walk_list);
