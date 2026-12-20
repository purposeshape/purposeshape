//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.
//!
//! GD&T and tolerancing CLI gates, split out of `harness_cli` by subtopic when
//! that unit reached its code-line cap.

#[path = "../common/mod.rs"]
mod common;

mod cli_datum_anchored_zones;
mod cli_gdt_conformance;
mod cli_gdt_integration_gate;
mod cli_gdt_legality;
mod cli_gdt_zones_eval;
mod cli_tolerancing_eval;
mod cli_vc_clearance;
