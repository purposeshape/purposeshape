//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

mod ambient_default_injection_tests;
mod ambient_default_material_integration_gate;
mod boundary1_consumer;
mod boundary2_producer;
mod cfg_check_entry_tests;
mod cfg_import_gating_tests;
mod deep_dot_chain_tests;
mod determinacy_compile_tests;
mod diagnostic_coverage_checkpoint;
mod guard_compilation;
mod implicit_conversion_tests;
mod m9_error_cases;
mod multi_load_bracket_example_tests;
mod multi_load_case_stdlib_tests;
mod optimized_annotation_tests;
mod param_binding_selector_coercion_tests;
mod param_default_type_mismatch_tests;
mod prepass_consolidation_tests;
mod robustness_examples_tests;
mod selector_composition_tests;
mod silent_defaults_tests;
mod termination_check_tests;
mod unresolved_diagnostic_code_audit_tests;
