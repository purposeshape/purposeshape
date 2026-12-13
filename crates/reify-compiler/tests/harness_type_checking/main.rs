//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod add_sub_operand_guard_tests;
mod and_or_operand_guard_tests;
mod boolean_arg_cross_sub_diagnostic_tests;
mod builtin_arg_signature_tests;
mod chained_comparison_tests;
mod comparison_operand_guard_tests;
mod dimension_overflow_compile_tests;
mod direction_operator_table_tests;
mod edge_class_selector_typing_tests;
mod expr_error_sentinel_tests;
mod field_op_typing_tests;
mod fn_body_prelude_resolution_tests;
mod frame_at_direction_slot_tests;
mod geometry_position_acceptance_tests;
mod implies_type_check_tests;
mod joint_flexure_direction_slot_tests;
mod mul_div_operand_guard_tests;
mod mul_div_static_runtime_parity;
mod numeric_and_range_literals_example;
mod orientation_direction_slot_tests;
mod polymorphic_zero_tests;
mod real_dimensionless_unification_tests;
mod selector_angle_direction_slot_tests;
mod self_datum_projection_tests;
mod self_keyword_tests;
mod sweep_direction_slot_tests;
mod undef_literal_compile_tests;
mod unresolved_function_tests;
mod value_mod_compile_tests;
mod value_pow_compile_tests;
mod wrong_receiver_member_tests;
