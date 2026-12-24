//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

#[path = "../common/failed_diagnostics.rs"]
mod failed_diagnostics;

mod as_printed_body_realization_e2e;
mod as_printed_fidelity_ladder_e2e;
mod as_printed_material_e2e;
mod as_printed_r0_trampoline;
mod as_printed_trampoline;
mod edit_path_optimized_dispatch;
mod elastic_result_parity;
mod fdm_bracket_e2e;
mod fea_bracket_minimize_mass_e2e;
mod fea_cold_start_heuristic_e2e;
mod fea_design_loop_support;
mod fea_face_selector_bc_e2e;
mod fea_in_the_loop_producer;
mod fea_loads_stdlib_smoke;
mod fea_stress_reductions_smoke;
mod fea_structured_detail_e2e;
mod form_find_input_contract;
mod jacobian_column_member_access;
mod kinematic_diagnostics_e2e;
mod kinematic_examples_e2e;
mod kinematic_loop_closure_machinery;
mod kinematic_singularity_snapshot_e2e;
mod kinematic_stdlib_smoke;
mod kinematic_sweep_closed_chain;
mod multi_aspect_objective_example_e2e;
mod multi_case_compute_node;
mod multi_handle_engine_dispatch;
mod multi_load_bracket_e2e;
mod multi_load_case_stdlib_smoke;
mod multi_load_case_typed_envelope;
mod objective_inherit_ambiguous;
mod objective_inheritance;
mod objective_provenance;
mod objective_set_signal;
mod redispatch_persistent_cache_key;
mod tensegrity_delta_combined_form_find_e2e;
mod tensegrity_force_density_gauge;
mod tensegrity_membrane_load;
mod tensegrity_pavilion_e2e;
mod tensegrity_t1a_form_find;
mod tensegrity_t1b_form_find_e2e;
mod tensegrity_t2_stability_e2e;
mod tensegrity_t3b_load;
