//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod assignment_path_tests;
mod cell_type_lookup;
mod enum_ctor_param_binding_tests;
mod field_type_name_set_resolution_tests;
mod forward_declared_sub_member_typing_tests;
mod let_annotation_type_mismatch_tests;
mod let_scope_tests;
mod let_type_disambiguation_tests;
mod member_continuation_hard_error_tests;
mod parametric_alias_def_site_validation_tests;
mod parametric_field_resolution_tests;
mod parametric_tensor_resolution_tests;
mod parametric_vector_point_resolution_tests;
mod prelude_sub_member_typing_tests;
mod priv_import_boundary_tests;
mod priv_member_visibility_tests;
mod priv_redundant_tests;
mod purpose_application_tests;
mod realization_lookup;
mod resolution_ctx_pins;
mod shadowed_obligation_tests;
mod sketch_member_unsupported_tests;
mod spec_param_override_compile_tests;
mod specialization_scope_e2e_tests;
mod specialization_scope_lowering_tests;
mod specialization_scope_validation_tests;
mod sub_member_typing_support;
mod type_alias_compile_tests;
mod type_error_propagation_tests;
mod type_expr_kind_dispatch_tests;
mod type_hygiene_integration_gate;
mod type_param_default_resolution_tests;
mod type_param_default_unknown_name_tests;
mod type_param_lookup;
mod uniform_member_path_tests;
