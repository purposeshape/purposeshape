//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod anisotropic_bar_example_tests;
mod buckling_stdlib_compile;
mod constitutive_stdlib_compile;
mod coupling_motionvalue_integration_gate;
mod dynamics_stdlib_compile;
mod fea_supertrait_conformance_tests;
mod flexure_dimension_types;
mod flexures_stdlib_compile;
mod ground_sugar_tests;
mod joint_constrained_dof_compliance;
mod joint_dof_self_check_tests;
mod kinematic_stdlib_compile;
mod mechanism_nondriving_joint_compile;
mod modal_analysis_stdlib_compile;
mod modal_direction_conformance;
mod modal_mechanism_compile;
mod modal_options_validation_tests;
mod moment_of_inertia_dimension_types;
mod rotational_closure_dimension_types;
mod tensegrity_stdlib_tests;
mod tots_optimal_ptp_example_tests;
mod trajectory_stdlib_compile;
mod world_sentinel_typing_tests;
mod zv_shaped_ramp_example_tests;
