//! The gate's walks of the six families added for the run checks
//! (.claude/skills/eval-core-no-extra-work/SKILL.md), judged as the walks
//! of `gate` are, failing on a mismatch, a fault of a rule a family
//! asserts, or a count its walk can reach and did not. The walks are here,
//! with the one list of them (`gate_runs_walks`); their tests, and the tests
//! of what some of them reach, are in `gate_runs_tests`, so this file holds
//! no test. The wider walk
//! (`snapshot_function_wider`) walks the same walks one move longer, but
//! for the requests walk of two shapes of one side, which one move longer
//! costs more than the offline lane gives that file.

use super::families::{
    a_sibling_no_demand_reaches, a_solve_beside_a_cell_an_edit_leaves_as_it_was,
    a_trial_that_makes_a_box, twins_asked_reader_first, two_instances_of_one_solve,
    two_shapes_of_one_side,
};
use super::family::Rule;
use super::gate_walk::{FIRST, GATE_MERGING, GateWalk, demands, gate_walk_list, open};
use super::moves::{Alphabet, Ends, Move, On};
use super::reached::Count;
use super::sessions::{Merging, Walk};

/// Edits in a row from the latest snapshot, each request for [s1], [s2]
/// or both, with turns and waits. No budget, no `Forget`; side := 2 is
/// never undone.
pub(crate) fn two_shapes_of_one_side_as_a_chain() -> GateWalk {
    let family = two_shapes_of_one_side();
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
        Count::SourceWithSectionInFlight,
        Count::RunInFlightJoined,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::DroppedForACause,
        Count::TickFromAnInheritingSource,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// After a request for [s1] and a turn, which leaves its box being made:
/// up to four more moves, requests on that snapshot and on side := 2 of
/// it, any request ended, any demand replaced, with turns and waits.
pub(crate) fn two_shapes_of_one_side_as_requests() -> GateWalk {
    let family = two_shapes_of_one_side();
    let s1 = family.demand_labelled("[s1]");
    let walk = Walk {
        alphabet: Alphabet::requests(&family),
        family,
        setup: vec![open(On::Held(FIRST), s1), Move::Turn],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::SourceWithSectionInFlight,
        Count::PausedConfirmationResumed,
        Count::RunInFlightJoined,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurnWithSectionsRunning,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// After a request for [s2] run to rest: up to three more moves, requests
/// with budgets of none and 0 to 3 paths on that snapshot and on side := 2
/// of it, at most two live, the newest request ended, any demand replaced,
/// with turns and waits. It reaches the session in which a paths budget
/// ends the request on side := 2 while that snapshot's confirmation works,
/// the request on the first snapshot staying live: open [s1, s2] on
/// side := 2 with a budget of 1 path, then a turn, in which nothing may be
/// done for the snapshot once the charge for s2's path has ended the
/// request.
///
/// The host ends only the newest request, by ruling. Ending the oldest,
/// the walk reaches a session R6 fails, on this tree and before #11941
/// alike: [s2] on side := 2, the first request ended, [s1, s2] on
/// side := 2 with a budget of 1 path, and a run to rest make two boxes of
/// side 2, the budget's end having dropped s1's run while its section ran
/// and before s2's lookup reached it. That is inside the second known limit
/// of contract 10 (Leo's ruling of 2026-12-27 on esc-13141-1; #13143), and
/// `snapshot_function::started_again::a_box_dropped_as_a_paths_budget_ends_a_newer_request_on_the_snapshot_is_made_again_and_counted`
/// pins it (.claude/skills/eval-core-no-extra-work/SKILL.md, "Findings the
/// walk records").
pub(crate) fn two_shapes_of_one_side_with_budgets() -> GateWalk {
    let family = two_shapes_of_one_side();
    let s2 = family.demand_labelled("[s2]");
    let alphabet = Alphabet {
        most_live: 2,
        ends: Ends::Newest,
        ..Alphabet::budgets(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), s2), Move::Run],
        longest: 3,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::NarrowedFirstRequest,
        Count::PausedConfirmationResumed,
        Count::BudgetEndBesideLiveRequest,
        Count::BudgetEndInsideEvaluate,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// After a request for [y] run to rest: up to four more moves, each
/// request for [y] or [z], on the latest snapshot or an edit of it. No
/// section, no budget, no `Forget`; the store may be trimmed.
pub(crate) fn a_sibling_no_demand_reaches_as_a_chain() -> GateWalk {
    let family = a_sibling_no_demand_reaches();
    let y = family.demand_labelled("[y]");
    let alphabet = Alphabet {
        demands: demands(&family, &["[y]", "[z]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), y), Move::Run],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::PausedConfirmationResumed,
        Count::BoundOfNothing,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// Edits of k in a row from the latest snapshot, each request for the
/// reader, its twin or both. No section, no budget, no `Forget`.
pub(crate) fn twins_asked_reader_first_as_a_chain() -> GateWalk {
    let family = twins_asked_reader_first();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ExactSessionOverTwoSnapshots,
        Count::RanTogether,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

/// After a request for [s] run to rest: up to four more moves, each
/// request for [s] or [t], on the latest snapshot or an edit of it. No
/// section, no budget, no `Forget`; the store may be trimmed.
pub(crate) fn a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain() -> GateWalk {
    let family = a_solve_beside_a_cell_an_edit_leaves_as_it_was();
    let s = family.demand_labelled("[s]");
    let walk = Walk {
        alphabet: Alphabet {
            trim: true,
            ..Alphabet::chain(&family)
        },
        family,
        setup: vec![open(On::Held(FIRST), s), Move::Run],
        longest: 4,
        // The fingerprint promises nothing of a trim (contract 2.4).
        merging: Merging::Never,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::PausedConfirmationResumed,
        Count::Trimmed,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::RanTogether,
        Count::SolveNotRunAgain,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
        Count::StoreSizeRecounted,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0])
}

/// After a request for [i0/t] run to rest: up to four more moves, each
/// request for [i0/t] or both instances' t, on the latest snapshot or an
/// edit of it. No section, no budget, no `Forget`.
pub(crate) fn two_instances_of_one_solve_as_a_chain() -> GateWalk {
    let family = two_instances_of_one_solve();
    let i0 = family.demand_labelled("[i0/t]");
    let alphabet = Alphabet {
        demands: demands(&family, &["[i0/t]", "[i0/t, i1/t]"]),
        ..Alphabet::chain(&family)
    };
    let walk = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), i0), Move::Run],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::PausedConfirmationResumed,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::SolveJoinedAtFailedRecords,
        Count::TickFromAnInheritingSource,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0])
}

/// Requests for either instance's t or both, on the initial snapshot and on
/// off := -4 of it; any request ended, any demand replaced. No section, no
/// budget, no `Forget`.
pub(crate) fn two_instances_of_one_solve_as_requests() -> GateWalk {
    let family = two_instances_of_one_solve();
    let walk = Walk {
        alphabet: Alphabet::requests(&family),
        family,
        setup: Vec::new(),
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::PausedConfirmationResumed,
        Count::ExactSessionOverTwoSnapshots,
        Count::SolveJoinedAtFailedRecords,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required).failing(&[Rule::R0])
}

/// After a request for [w] and a turn, which leaves b's box being made
/// under s's trial: up to four more moves, each request for [w] or [b],
/// with turns, waits and the oldest request ended. No edit.
pub(crate) fn a_trial_that_makes_a_box_as_a_chain() -> GateWalk {
    let family = a_trial_that_makes_a_box();
    let w = family.demand_labelled("[w]");
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: vec![open(On::Held(FIRST), w), Move::Turn],
        longest: 4,
        merging: GATE_MERGING,
    };
    let required = [
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOneUnderATrial,
        Count::DroppedForACause,
        Count::QuietTurnWithSectionsRunning,
        Count::ReadersChecked,
    ];
    GateWalk::of_the_gate(walk, &required)
}

// The one list of this file's walks, each entry a gate test's name and
// the function that builds the walk it walks: `WALKS` below
// (`gate_walk::gate_walk_list`), and each walk's test in `gate_runs_tests.rs`
// (`gate_walk::gate_walk_tests`).
macro_rules! gate_runs_walks {
    ($make:ident) => {
        $make! {
            two_shapes_of_one_side_walked_as_a_chain
                => two_shapes_of_one_side_as_a_chain;
            two_shapes_of_one_side_walked_as_requests
                => two_shapes_of_one_side_as_requests;
            two_shapes_of_one_side_walked_with_budgets
                => two_shapes_of_one_side_with_budgets;
            a_sibling_no_demand_reaches_walked_as_a_chain
                => a_sibling_no_demand_reaches_as_a_chain;
            twins_asked_reader_first_walked_as_a_chain
                => twins_asked_reader_first_as_a_chain;
            a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain
                => a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain;
            two_instances_of_one_solve_walked_as_a_chain
                => two_instances_of_one_solve_as_a_chain;
            two_instances_of_one_solve_walked_as_requests
                => two_instances_of_one_solve_as_requests;
            a_trial_that_makes_a_box_walked_as_a_chain
                => a_trial_that_makes_a_box_as_a_chain;
        }
    };
}
pub(crate) use gate_runs_walks;

gate_runs_walks!(gate_walk_list);
