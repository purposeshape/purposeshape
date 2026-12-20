//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod alias_dfs_diagnostic_tests;
mod chain_desugar_tests;
mod compile_program_tests;
mod connect_compile_tests;
mod connect_param_conformance_tests;
mod deprecated_use_tests;
mod entity_overload_tests;
mod import_resolve_tests;
mod import_warning_tests;
mod imported_field_path_tests;
mod kept_guards_tests;
mod module_dag_tests;
mod module_decl_remedy_tests;
mod occurrence_compile_tests;
mod pin_cell_id_namespace_tests;
mod port_compile_tests;
mod prelude_context_tests;
mod qualified_access_compile_tests;
mod reserved_name_lint_tests;
mod standard_gravity_tests;
mod stdlib_strict_build_tests;
mod sub_placement_lowering_tests;
mod sub_structure_existence_tests;
mod subbody_objective_ignored_tests;
mod task_1570_tests;
mod user_defined_unit_tests;
mod visibility_compile_tests;
