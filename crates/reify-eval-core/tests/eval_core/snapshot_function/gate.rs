//! The gate: each family walked under the alphabets it is for, each walk
//! at most about 10,000 sessions, failing on a mismatch or on a count
//! its walk can reach and did not. `--nocapture` prints
//! each walk's counts, and the most the work checks measured. The wider
//! walk (`snapshot_function_wider`) walks the same walks one move longer.

use super::families::{
    a_call_declaring_its_child, a_cell_an_edit_leaves_as_it_was, a_cell_past_a_depth_setting,
    a_measure_over_a_shape, a_picker_beside_a_held_shape, a_picker_leaving_a_costly_arm,
    a_picker_leaving_an_arm_over_a_shape, a_reader_deferred_behind_an_earlier_read,
    a_ring_that_an_input_opens, a_sibling_no_demand_reaches,
    a_solve_beside_a_cell_an_edit_leaves_as_it_was, a_solve_its_solved_part_and_a_probe,
    a_trial_that_makes_a_box, twins_asked_reader_first, two_cells_apart,
    two_cells_one_reading_the_other, two_instances_of_one_solve, two_shapes_of_one_side,
};
use super::family::{DemandId, Family, Rule, SnapshotNo};
use super::moves::{Alphabet, Move, On, RequestNo, Step, in_words};
use super::reached::Count;
use super::sessions::{Walk, walk};

/// A walk, the counts it must reach above zero, and the rules counted on
/// its family that it must see fail.
pub(crate) struct GateWalk {
    pub(crate) walk: Walk,
    required: Vec<Count>,
    failing: Vec<Rule>,
}

/// The counts every walk reaches.
const EVERY_WALK: [Count; 3] = [Count::Sessions, Count::Moves, Count::AnswersCompared];

impl GateWalk {
    /// `walk`, which must reach the counts every walk reaches and `required`.
    fn new(walk: Walk, required: &[Count]) -> Self {
        Self {
            walk,
            required: [&EVERY_WALK[..], required].concat(),
            failing: Vec::new(),
        }
    }

    /// The same walk, which must also see each of `rules` fail.
    fn failing(self, rules: &[Rule]) -> Self {
        Self {
            failing: rules.to_vec(),
            ..self
        }
    }

    /// The same walk with sessions one move longer, and the same counts.
    pub(crate) fn one_longer(self) -> Self {
        let walk = Walk {
            longest: self.walk.longest + 1,
            ..self.walk
        };
        Self { walk, ..self }
    }

    /// Walks it, failing on a mismatch, or where a required count is zero.
    pub(crate) fn walked(&self) {
        let label = self.label();
        let reached = walk(&self.walk).unwrap_or_else(|mismatch| panic!("{mismatch}"));
        println!("{label}: {reached}");
        let unreached = reached.unreached().into_iter();
        let missed: Vec<Count> = unreached
            .filter(|count| self.required.contains(count))
            .collect();
        assert!(
            missed.is_empty(),
            "{label}: the walk left these counts at zero: {missed:?}"
        );
        let failing = self.failing.iter().copied();
        let never: Vec<Rule> = failing.filter(|rule| reached.failed(*rule) == 0).collect();
        assert!(
            never.is_empty(),
            "{label}: the walk never saw these rules fail: {never:?}"
        );
    }

    /// The walk's family and alphabet, and its setup in words where it has
    /// one, which tells apart two walks of one family and alphabet.
    fn label(&self) -> String {
        let Walk {
            family,
            alphabet,
            setup,
            ..
        } = &self.walk;
        let named = format!("{}, {}", family.name, alphabet.name);
        if setup.is_empty() {
            return named;
        }
        let steps: Vec<Step> = setup.iter().copied().map(Step::Move).collect();
        let words = in_words(family, &steps);
        format!("{named} (after {})", words.steps.join("; "))
    }
}

/// Edits in a row from the latest snapshot, the empty demand left out.
/// With no `Forget` the host holds every snapshot it made, so no index is
/// dropped; the family has no section and the alphabet no budget. With at
/// most three requests live, a fourth snapshot is asked on only after an
/// end, so three unfinished generations in a row are the next walk's.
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
        Count::QuietTurn,
        Count::RanTogether,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_as_a_chain() {
    two_cells_one_reading_the_other_as_a_chain().walked();
}

/// After a request for [y] run to rest and one on the edit of a taking no
/// turn: up to three more moves, four requests live at most, so that a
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
        longest: 3,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::UnfinishedSource,
        Count::ThreeUnfinishedGenerations,
        Count::QuietTurn,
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
/// changes a, which every path demanded reads, so nothing is told from
/// what was inherited alone.
pub(crate) fn two_cells_one_reading_the_other_as_requests() -> GateWalk {
    let family = two_cells_one_reading_the_other();
    let alphabet = Alphabet::requests(&family);
    let walk = Walk {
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
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_one_reading_the_other_walked_as_requests() {
    two_cells_one_reading_the_other_as_requests().walked();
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
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn two_cells_apart_walked_with_budgets() {
    two_cells_apart_with_budgets().walked();
}

pub(crate) const FIRST: SnapshotNo = SnapshotNo(0);
const SECOND: SnapshotNo = SnapshotNo(1);

/// A request for `demand` on `on`, with no budget.
pub(crate) fn open(on: On, demand: DemandId) -> Move {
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
        longest: 4,
    };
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
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::SourceWithSectionInFlight,
        Count::CarelessBoxPossible,
        Count::FoundAgainWithoutInheriting,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
    ];
    GateWalk::new(walk, &required).failing(&[Rule::R4, Rule::R6])
}

#[test]
fn a_picker_leaving_an_arm_over_a_shape_walked_as_a_chain() {
    a_picker_leaving_an_arm_over_a_shape_as_a_chain().walked();
}

/// After a request for [r, s] run to rest, a request for [r, s] on the edit
/// of a, bs and side, and a turn: the source's walk has deferred arms/[0]
/// and is held on s's section. Then up to three moves.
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
        longest: 3,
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
        Count::CarelessBoxPossible,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::DroppedForACause,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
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
/// left unfinished: up to three more moves, each request for [x] or [y],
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
        longest: 3,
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
        Count::QuietTurn,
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

/// Edits in a row from the latest snapshot, each request for [x] or [d].
/// No section, no budget, no `Forget`; neither edit is ever undone, so none
/// lands on an index.
pub(crate) fn a_reader_deferred_behind_an_earlier_read_as_a_chain() -> GateWalk {
    let family = a_reader_deferred_behind_an_earlier_read();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 5,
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
        longest: 5,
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

/// Requests for [m] and for nothing, on the latest snapshot and on each
/// edit of it; any request ended, any demand replaced, with turns and
/// waits. No budget, no `Forget`.
pub(crate) fn a_measure_over_a_shape_as_requests() -> GateWalk {
    let family = a_measure_over_a_shape();
    let alphabet = Alphabet {
        edits: family.edit_ids().collect(),
        ..Alphabet::requests(&family)
    };
    let walk = Walk {
        alphabet,
        family,
        setup: Vec::new(),
        longest: 4,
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
/// of that box on the snapshot it was edited from: up to three more moves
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
        longest: 3,
        ..requests
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::SourceWithSectionInFlight,
        Count::EndThatMattered,
        Count::RunInFlightJoined,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::OneRunForTwoDemands,
        Count::OneRunForTwoDemandsOnTwoSnapshots,
        Count::DroppedForACause,
        Count::DroppedForACauseOthersKept,
        Count::QuietTurn,
        Count::QuietTurnWithSectionsRunning,
        Count::TickFromAnInheritingSource,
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

/// Edits in a row from the latest snapshot, each request for [q]: the depth
/// setting raised, lowered and put back, and u, which nothing reads. No
/// section, no budget, no `Forget`. The family is not plain: no work is
/// judged.
pub(crate) fn a_cell_past_a_depth_setting_as_a_chain() -> GateWalk {
    let family = a_cell_past_a_depth_setting();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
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
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_cell_past_a_depth_setting_walked_as_a_chain() {
    a_cell_past_a_depth_setting_as_a_chain().walked();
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
/// which nothing reads. No section, no budget, no `Forget`; a := 2 is
/// never undone, so no edit lands on an index.
pub(crate) fn a_cell_an_edit_leaves_as_it_was_as_a_chain() -> GateWalk {
    let family = a_cell_an_edit_leaves_as_it_was();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundBelowDownstream,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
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
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::EditOntoIndexedSnapshot,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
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
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::LogWithReadsThatDependedAndDidNot,
        Count::LogToldWithNoBodyRun,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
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
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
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
        longest: 4,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::EndThatMattered,
        Count::PausedConfirmationResumed,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::RingEnteredAtTheEarlierPath,
        Count::RingEnteredAtTheLaterPath,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
}

#[test]
fn a_ring_that_an_input_opens_walked_as_requests() {
    a_ring_that_an_input_opens_as_requests().walked();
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

/// Edits in a row from the latest snapshot, each request for [s1], [s2]
/// or both, with turns and waits. No budget, no `Forget`; side := 2 is
/// never undone.
pub(crate) fn two_shapes_of_one_side_as_a_chain() -> GateWalk {
    let family = two_shapes_of_one_side();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 3,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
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
        Count::DroppedForACause,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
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

const FIRST_REQUEST: RequestNo = RequestNo(0);

/// After a request for [s1] and a turn, which leaves its box being made:
/// up to three more moves, requests on that snapshot and on side := 2 of
/// it, any request ended, any demand replaced, with turns and waits.
pub(crate) fn two_shapes_of_one_side_as_requests() -> GateWalk {
    let family = two_shapes_of_one_side();
    let s1 = family.demand_labelled("[s1]");
    let walk = Walk {
        alphabet: Alphabet::requests(&family),
        family,
        setup: vec![open(On::Held(FIRST), s1), Move::Turn],
        longest: 3,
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

/// After a request for [y] run to rest: up to three more moves, each
/// request for [y] or [z], on the latest snapshot or an edit of it. No
/// section, no budget, no `Forget`.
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
        longest: 3,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::ToldFromWhatWasInherited,
        Count::UnfinishedSource,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::BoundOfNothing,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::FoundAgainWithoutInheriting,
        Count::QuietTurn,
        Count::TickFromAnInheritingSource,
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

/// Edits of k in a row from the latest snapshot, each request for the
/// reader, its twin or both. No section, no budget, no `Forget`.
pub(crate) fn twins_asked_reader_first_as_a_chain() -> GateWalk {
    let family = twins_asked_reader_first();
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: Vec::new(),
        longest: 3,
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

/// After a request for [s] run to rest: up to three more moves, each
/// request for [s] or [t], on the latest snapshot or an edit of it. No
/// section, no budget, no `Forget`.
pub(crate) fn a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain() -> GateWalk {
    let family = a_solve_beside_a_cell_an_edit_leaves_as_it_was();
    let s = family.demand_labelled("[s]");
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: vec![open(On::Held(FIRST), s), Move::Run],
        longest: 3,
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
        Count::SolveNotRunAgain,
        Count::TickFromAnInheritingSource,
    ];
    GateWalk::new(walk, &required)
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

/// After a request for [i0/t] run to rest: up to three more moves, each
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
        longest: 3,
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
        Count::SolveJoinedAtFailedRecords,
        Count::TickFromAnInheritingSource,
    ];
    GateWalk::new(walk, &required)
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
        longest: 3,
    };
    let required = [
        Count::StaleAnswerPossible,
        Count::EndThatMattered,
        Count::OnePathSecondBeforeFirstAnswered,
        Count::OnePathSecondAfterFirstAnswered,
        Count::ExactSession,
        Count::ExactSessionOverTwoSnapshots,
        Count::QuietTurn,
    ];
    GateWalk::new(walk, &required)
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
/// under s's trial: up to three more moves, each request for [w] or [b],
/// with turns, waits and the oldest request ended. No edit.
pub(crate) fn a_trial_that_makes_a_box_as_a_chain() -> GateWalk {
    let family = a_trial_that_makes_a_box();
    let w = family.demand_labelled("[w]");
    let walk = Walk {
        alphabet: Alphabet::chain(&family),
        family,
        setup: vec![open(On::Held(FIRST), w), Move::Turn],
        longest: 3,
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
    ];
    GateWalk::new(walk, &required)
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
