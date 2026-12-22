//! The gate's walks of the six families added for the run checks
//! (.claude/skills/eval-core-no-extra-work/SKILL.md), judged as the walks
//! of `gate` are, failing on a mismatch, a fault of a rule a family
//! asserts, or a count its walk can reach and did not. The wider walk
//! (`snapshot_function_wider`) walks the same walks one move longer, but
//! for the requests walk of two shapes of one side, which one move longer
//! costs more than the offline lane gives that file.

use super::families::{
    a_sibling_no_demand_reaches, a_solve_beside_a_cell_an_edit_leaves_as_it_was,
    a_trial_that_makes_a_box, twins_asked_reader_first, two_instances_of_one_solve,
    two_shapes_of_one_side,
};
use super::family::Rule;
use super::gate_walk::{FIRST, FIRST_REQUEST, GATE_MERGING, GateWalk, demands, open};
use super::moves::{Alphabet, Move, On};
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
        Count::EndThatMattered,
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
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_shapes_of_one_side_walked_as_a_chain() {
    two_shapes_of_one_side_as_a_chain().walked();
}

/// Both shapes asked in one request; the second asked while the first's
/// box is made, on the same snapshot and on an edit of u; and the request
/// for the first ended while its box is made.
#[test]
fn the_two_shapes_chain_asks_the_second_shape_in_one_turn_across_a_section_and_snapshots() {
    let walk_of = two_shapes_of_one_side_as_a_chain().walk;
    let family = &walk_of.family;
    let [s1, s2, both] = ["[s1]", "[s2]", "[s1, s2]"].map(|label| family.demand_labelled(label));
    let on_u = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("u := 1"),
    };
    let making = [open(On::Held(FIRST), s1), Move::Turn];
    let after = |moves: &[Move]| [&making[..], moves].concat();
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    assert!(walk_of.enumerates(&after(&[open(On::Held(FIRST), s2)])));
    assert!(walk_of.enumerates(&after(&[open(on_u, s2)])));
    assert!(walk_of.enumerates(&after(&[Move::End {
        request: FIRST_REQUEST
    }])));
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RunInFlightJoined,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::ReadsCompared,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_shapes_of_one_side_walked_as_requests() {
    two_shapes_of_one_side_as_requests().walked();
}

/// The request whose run makes the box ended while a second request's
/// lookup is joined to it, and after it, a run entered quiet.
#[test]
fn the_two_shapes_requests_walk_ends_a_run_another_lookup_joined() {
    let walk_of = two_shapes_of_one_side_as_requests().walk;
    let s2 = walk_of.family.demand_labelled("[s2]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let joined_then_ended = [
        open(On::Held(FIRST), s2),
        Move::Turn,
        Move::End {
            request: FIRST_REQUEST,
        },
    ];
    assert!(walk_of.enumerates(&after(&joined_then_ended)));
    let quiet = [Move::End {
        request: FIRST_REQUEST,
    }];
    assert!(walk_of.enumerates(&after(&quiet)));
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
fn a_sibling_no_demand_reaches_walked_as_a_chain() {
    a_sibling_no_demand_reaches_as_a_chain().walked();
}

/// y answered, then z asked on a := 2 while y's request is live; and y
/// asked on u := 1 after its request is ended, found in the store.
#[test]
fn the_sibling_chain_asks_z_beside_an_edit_of_what_y_read() {
    let walk_of = a_sibling_no_demand_reaches_as_a_chain().walk;
    let family = &walk_of.family;
    let [y, z] = ["[y]", "[z]"].map(|label| family.demand_labelled(label));
    let edited = |label| On::Edited {
        from: FIRST,
        edit: family.edit_labelled(label),
    };
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    assert!(walk_of.enumerates(&after(&[open(edited("a := 2"), z), Move::Run])));
    let found_again = [
        Move::End {
            request: FIRST_REQUEST,
        },
        open(edited("u := 1"), y),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&after(&found_again)));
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
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
        Count::RanTogether,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn twins_asked_reader_first_walked_as_a_chain() {
    twins_asked_reader_first_as_a_chain().walked();
}

/// The reader asked first, alone and with its twin; and the twin asked
/// first, then the reader.
#[test]
fn the_twins_chain_asks_the_reader_first_and_the_twin_first() {
    let walk_of = twins_asked_reader_first_as_a_chain().walk;
    let family = &walk_of.family;
    let [q, q0, both] = ["[q]", "[q0]", "[q0, q]"].map(|label| family.demand_labelled(label));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), q), Move::Run]));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
    let twin_first = [
        open(On::Held(FIRST), q0),
        Move::Run,
        open(On::Held(FIRST), q),
    ];
    assert!(walk_of.enumerates(&twin_first));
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::Trimmed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::RanTogether,
        Count::SolveNotRunAgain,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::StoreSizeRecounted,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0])
}

#[test]
fn a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain() {
    a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain().walked();
}

/// s answered, then asked again on each edit, its source's request live
/// or ended.
#[test]
fn the_solve_beside_a_cell_chain_asks_the_solve_again_on_each_edit() {
    let walk_of = a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain().walk;
    let family = &walk_of.family;
    let s = family.demand_labelled("[s]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    for label in ["a := 2", "k := -2", "u := 1"] {
        let edited = On::Edited {
            from: FIRST,
            edit: family.edit_labelled(label),
        };
        let inheriting = [open(edited, s), Move::Run];
        let through_the_store = [
            Move::End {
                request: FIRST_REQUEST,
            },
            open(edited, s),
            Move::Run,
        ];
        assert!(walk_of.enumerates(&after(&inheriting)), "{label}");
        assert!(walk_of.enumerates(&after(&through_the_store)), "{label}");
    }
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::SolveJoinedAtFailedRecords,
        Count::TickFromAnInheritingSource,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0])
}

#[test]
fn two_instances_of_one_solve_walked_as_a_chain() {
    two_instances_of_one_solve_as_a_chain().walked();
}

/// i0's t answered and its request ended; both instances' t asked on
/// off := -4, which leaves no record of the solve's that applies.
#[test]
fn the_two_instances_chain_asks_both_solves_where_no_record_applies() {
    let walk_of = two_instances_of_one_solve_as_a_chain().walk;
    let family = &walk_of.family;
    let both = family.demand_labelled("[i0/t, i1/t]");
    let on_off = On::Edited {
        from: FIRST,
        edit: family.edit_labelled("off := -4"),
    };
    let at_failed_records = [
        Move::End {
            request: FIRST_REQUEST,
        },
        open(on_off, both),
        Move::Run,
    ];
    let after = [&walk_of.setup[..], &at_failed_records].concat();
    assert!(walk_of.enumerates(&after));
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
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
        Count::SolveJoinedAtFailedRecords,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0])
}

#[test]
fn two_instances_of_one_solve_walked_as_requests() {
    two_instances_of_one_solve_as_requests().walked();
}

/// Each instance's t in a request of its own, and both in one.
#[test]
fn the_two_instances_requests_walk_asks_the_instances_apart_and_together() {
    let walk_of = two_instances_of_one_solve_as_requests().walk;
    let family = &walk_of.family;
    let [i0, i1, both] =
        ["[i0/t]", "[i1/t]", "[i0/t, i1/t]"].map(|label| family.demand_labelled(label));
    let apart = [
        open(On::Held(FIRST), i0),
        open(On::Held(FIRST), i1),
        Move::Run,
    ];
    assert!(walk_of.enumerates(&apart));
    assert!(walk_of.enumerates(&[open(On::Held(FIRST), both), Move::Run]));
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
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOneUnderATrial,
        Count::DroppedForACause,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::ReadsCompared,
        Count::ReadersChecked,
        Count::LastFinalGiven,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R0])
}

#[test]
fn a_trial_that_makes_a_box_walked_as_a_chain() {
    a_trial_that_makes_a_box_as_a_chain().walked();
}

/// b asked in the snapshot while its box is made under s's trial; and
/// then the trial's request ended.
#[test]
fn the_trial_chain_asks_the_box_its_trial_is_making() {
    let walk_of = a_trial_that_makes_a_box_as_a_chain().walk;
    let b = walk_of.family.demand_labelled("[b]");
    let after = |moves: &[Move]| [&walk_of.setup[..], moves].concat();
    let joined = [open(On::Held(FIRST), b), Move::Turn];
    let ended = [
        &joined[..],
        &[Move::End {
            request: FIRST_REQUEST,
        }],
    ]
    .concat();
    assert!(walk_of.enumerates(&after(&joined)));
    assert!(walk_of.enumerates(&after(&ended)));
}
