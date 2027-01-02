//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod analytic_datum_tests;
mod boolean_result_normalization_integration;
mod boolean_safe_frame_integration;
mod bounding_box_tightness_integration;
mod box_primitive_axes_integration;
mod chamfer_with_history_integration;
mod closest_point_on_shape_integration;
mod extrude_infinite_integration;
mod extrude_symmetric_integration;
mod face_differential_integration;
mod fillet_with_history_integration;
mod freeform_measurement_accuracy;
mod local_feature_helper_contract;
mod loft_guided_integration;
mod loft_with_history_integration;
mod per_edge_chamfer;
mod reflection_det_negative_integration;
mod shell_open_curated_faces;
mod sweep_guided_integration;
mod tessellation_winding_integration;
mod topology_extract_integration;
