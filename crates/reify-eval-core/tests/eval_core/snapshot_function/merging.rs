//! Whether merging the sessions of one key is sound: two sessions of a
//! walk whose keys are equal show alike under every continuation of up to
//! k moves offered, each followed by the closing probe. Alike is the same
//! events, requests named canonically; the same turns; the same work,
//! sections and runs counted; the same moves offered; and the same check
//! failing, or none. The counts a session adds are not compared: what only
//! counts read is left out of the account (`account`), so merging may lose
//! a count, which the gate's required counts show, but never a verdict.

mod tests {
    use super::{Key, held};
    use crate::snapshot_function::gate::{self, two_cells_one_reading_the_other_as_a_chain};
    use crate::snapshot_function::gate_runs;
    use crate::snapshot_function::gate_walk::GateWalk;
    use crate::snapshot_function::sessions::Walk;

    /// `walk` with sessions of at most `longest` moves after its setup.
    fn at_most(walk: GateWalk, longest: usize) -> Walk {
        Walk {
            longest,
            ..walk.walk
        }
    }

    /// Two sessions of one account can hold different states of the core:
    /// what the store holds, which no verdict of the account reads until a
    /// later request finds it there or runs it afresh.
    #[test]
    fn a_key_that_leaves_out_the_core_s_state_is_found_unsound() {
        let walk = at_most(two_cells_one_reading_the_other_as_a_chain(), 3);
        let held = held(&walk, Key::AccountAlone, 2);
        let found = held.unsound.expect("an unsound merge is found");
        println!("{found}");
        let [kept, merged] = found.in_words();
        assert_ne!(kept, merged);
        let printed = found.to_string();
        for step in kept.iter().chain(&merged) {
            assert!(printed.contains(step.as_str()), "{step} in\n{printed}");
        }
    }

    /// Every gate walk, its sessions of at most the moves listed after its
    /// setup, each continued by up to two moves and closed.
    #[test]
    fn merging_is_sound_over_every_gate_walk() {
        for (walk, longest) in every_gate_walk() {
            let walk = at_most(walk, longest);
            let started = std::time::Instant::now();
            let held = held(&walk, Key::StateAndAccount, 2);
            let name = walk.family.name;
            println!("{name}, {}: {held} ({:?})", walk.alphabet.name, started.elapsed());
            assert!(held.unsound.is_none(), "{held}");
        }
    }

    fn every_gate_walk() -> Vec<(GateWalk, usize)> {
        vec![
            (gate::two_cells_one_reading_the_other_as_a_chain(), 3),
            (gate::two_cells_one_reading_the_other_four_snapshots_deep(), 2),
            (gate::two_cells_one_reading_the_other_as_requests(), 2),
            (gate::two_cells_apart_with_budgets(), 1),
            (gate::a_picker_leaving_a_costly_arm_as_a_chain(), 3),
            (gate::a_picker_leaving_an_arm_over_a_shape_as_a_chain(), 3),
            (gate::a_picker_beside_a_held_shape_after_a_held_edit(), 2),
            (gate::two_cells_one_reading_the_other_branching(), 2),
            (gate::a_reader_deferred_behind_an_earlier_read_as_a_chain(), 3),
            (gate::a_measure_over_a_shape_as_a_chain(), 3),
            (gate::a_measure_over_a_shape_as_requests(), 2),
            (gate::a_measure_over_a_shape_joined(), 2),
            (gate::a_cell_past_a_depth_setting_as_a_chain(), 3),
            (gate::a_cell_an_edit_leaves_as_it_was_as_a_chain(), 3),
            (gate::a_call_declaring_its_child_as_a_chain(), 3),
            (gate::a_solve_its_solved_part_and_a_probe_as_a_chain(), 3),
            (gate::a_ring_that_an_input_opens_as_a_chain(), 3),
            (gate::a_ring_that_an_input_opens_as_requests(), 2),
            (gate_runs::two_shapes_of_one_side_as_a_chain(), 3),
            (gate_runs::two_shapes_of_one_side_as_requests(), 2),
            (gate_runs::a_sibling_no_demand_reaches_as_a_chain(), 2),
            (gate_runs::twins_asked_reader_first_as_a_chain(), 3),
            (gate_runs::a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain(), 2),
            (gate_runs::two_instances_of_one_solve_as_a_chain(), 2),
            (gate_runs::two_instances_of_one_solve_as_requests(), 2),
            (gate_runs::a_trial_that_makes_a_box_as_a_chain(), 2),
        ]
    }
}
