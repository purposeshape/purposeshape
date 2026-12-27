//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

mod mechanism_builder_smoke;
mod mechanism_duplicate_solid_diag_e2e;
mod mechanism_errors_diag_e2e;
mod mechanism_interference_instance_scope_e2e;
mod mechanism_interference_smoke;
mod mechanism_modal_damping_e2e;
mod mechanism_modal_lumped_fields_e2e;
mod mechanism_modal_param_not_applicable_e2e;
mod mechanism_modal_shift_unsupported_e2e;
mod mechanism_nondriving_joint_diag_e2e;
mod revolute_trajectory_limits_e2e;

#[path = "../common/numeric_cell.rs"]
mod numeric_cell;
