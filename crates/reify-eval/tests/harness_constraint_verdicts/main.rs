//! Consolidated integration-test harness for what checking and solving report about
//! declared constraints.
//!
//! Every module here is an engine-level test of what checking and solving REPORT about
//! the constraints, relations and objectives a model declares: verdicts, refutation
//! proofs, `Indeterminate` reasons, relate verification and failure carriers, and
//! objective consumption. A new test of that kind belongs here, except the two kinds
//! that `harness_engine`'s "What is NOT here" list keeps in that unit. A test that pins
//! another `Engine` entry point belongs in `harness_engine` too, which this unit was
//! split out of (#10977, rule (a) of `docs/contributor/harness-layout-contract.md`).
//!
//! Layout: docs/contributor/harness-layout-contract.md.
//!
//! Module order: alphabetical by stem; no member uses another.
mod constraint_check_optimized_dispatch;
mod dimensioned_param_default_constraint_verdicts;
mod indeterminate_reason_carrier_e2e;
mod interval_refutation_e2e;
mod objective_consumption_e2e;
mod objective_seed_parking_e2e;
mod relate_failure_carrier_e2e;
mod relate_static_verification_e2e;
mod toleranced_equality_verdicts;
