//! Consolidated integration-test harness for what checking and solving report about
//! declared constraints.
//!
//! Every module here is an engine-level test of what checking and solving REPORT about
//! the constraints, relations and objectives a model declares: verdicts, refutation
//! proofs, `Indeterminate` reasons, relate verification and failure carriers, and
//! objective consumption. A new test of that kind belongs here, except the two kinds
//! that `harness_engine`'s "What is NOT here" list keeps in that unit. A test that pins
//! another `Engine` entry point belongs in `harness_engine` too, which this unit was
//! split out of (#10977, `tests/infra/test_harness_kloc_cap.sh` rule (a)).
//!
//! Each module is included under its own file stem, so its `<file>::<test>` names are
//! unchanged by the split; only the binary that holds them differs. Explicit `#[path]`
//! is required: this root is an integration-test crate root, where a bare
//! `mod <file>;` would resolve to the sibling `tests/<file>.rs`, not the
//! `harness_constraint_verdicts/` subdir.
//!
//! `indeterminate_reason_carrier_e2e`'s `include_str!` paths are relative to that
//! module's own file, not to this root.
//!
//! Whole-unit size — this root plus every `harness_constraint_verdicts/*.rs` module
//! below — is measured and capped by `tests/infra/test_harness_kloc_cap.sh` rule (a).
//! Re-measure with that guard's `harness_layout_unit_lines` rather than trusting a
//! number pinned here.
//!
//! Module order: alphabetical by stem; no module here uses another.
#[path = "harness_constraint_verdicts/constraint_check_optimized_dispatch.rs"]
mod constraint_check_optimized_dispatch;
#[path = "harness_constraint_verdicts/dimensioned_param_default_constraint_verdicts.rs"]
mod dimensioned_param_default_constraint_verdicts;
#[path = "harness_constraint_verdicts/indeterminate_reason_carrier_e2e.rs"]
mod indeterminate_reason_carrier_e2e;
#[path = "harness_constraint_verdicts/interval_refutation_e2e.rs"]
mod interval_refutation_e2e;
#[path = "harness_constraint_verdicts/objective_consumption_e2e.rs"]
mod objective_consumption_e2e;
#[path = "harness_constraint_verdicts/objective_seed_parking_e2e.rs"]
mod objective_seed_parking_e2e;
#[path = "harness_constraint_verdicts/relate_failure_carrier_e2e.rs"]
mod relate_failure_carrier_e2e;
#[path = "harness_constraint_verdicts/relate_static_verification_e2e.rs"]
mod relate_static_verification_e2e;
#[path = "harness_constraint_verdicts/toleranced_equality_verdicts.rs"]
mod toleranced_equality_verdicts;
