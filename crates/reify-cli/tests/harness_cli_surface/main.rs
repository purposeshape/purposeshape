//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

mod angle_units_boundary_gate;
#[cfg(unix)]
mod cli_broken_pipe;
mod cli_build_batch_difference_stl;
mod cli_build_check_usage_errors;
mod cli_cache;
mod cli_check_inline_geometry_constraint;
mod cli_check_operation_refused;
mod cli_eval_mechanism_errors;
mod cli_eval_report_json;
mod cli_eval_stock_extents;
mod cli_fix_imports;
mod cli_fix_imports_corpus;
mod cli_gui;
mod cli_help;
mod cli_lsp;
mod cli_lsp_protocol;
mod cli_smoke;
mod cli_solve_failed_cause_rendering;
mod cli_test_report_explain_doc_multi_file;
mod cross_surface_resolution_parity;
#[cfg(target_os = "linux")]
mod rpath_smoke;
