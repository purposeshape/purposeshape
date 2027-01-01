//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod ad_hoc_selector_compile_tests;
mod analysis_stress_fn_compile;
mod aspect_massive_tests;
mod constraint_arg_conformance_tests;
mod constraint_def_compile_tests;
mod constraint_inst_tests;
mod display_annotation_tests;
mod display_style_appearance_tests;
mod feature_datum_axis_example_tests;
mod forall_block_over_list_value_tests;
mod forall_block_over_set_tests;
mod forall_connect_deferred_check_tests;
mod forall_statement_lower_tests;
mod forall_statement_stub_tests;
mod generate_combinator_tests;
mod hoist_nested_selector_ctors;
mod index_access_selector_coercion_tests;
mod keyed_forall_lower_tests;
mod keyed_sub_resolution_tests;
mod lambda_compile_tests;
mod list_helper_selector_coercion_tests;
mod parse_with_stdlib_tests;
mod quantifier_compile_tests;
mod stdlib_determinacy_purposes;
mod stdlib_loader_tests;
mod string_interp_lowering_tests;
mod tolerancing_tests;
