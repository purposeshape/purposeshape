//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod acceptance_divergence_parity_tests;
mod collection_compile_tests;
mod collection_sub_tests;
mod constant_compile_tests;
mod constants_example_tests;
mod constructor_hash_tests;
mod datum_slot_conformance_tests;
mod field_compile_tests;
mod fields_stdlib_compile;
mod member_name_declared_twice_tests;
mod option_compile_tests;
mod option_recovery_resolution_tests;
mod recursive_detection_tests;
mod recursive_structure_tests;
mod same_module_structure_ctor_compile;
mod shadowing_warning_tests;
mod struct_ctor_field_conformance_tests;
mod struct_ctor_spec_table_tests;
mod structure_in_purpose_ambient_tests;
