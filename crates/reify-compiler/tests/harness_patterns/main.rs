//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod enum_generic_construction_inference_tests;
mod enum_generic_ir_lowering_tests;
mod enum_identity_tests;
mod enum_pattern_field_check_tests;
mod enum_unknown_type_param_tests;
mod generic_enum_pattern_binder_tests;
mod match_arm_decl_group_compile_tests;
mod match_arm_decl_group_typing_tests;
mod match_block_decl_lowering_tests;
mod match_compile_tests;
mod variant_construction_check_tests;
mod variant_head_resolution_tests;
