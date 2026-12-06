//! Integration-test harness for reify-foreign-module: one compile unit, one
//! module per concern. Explicit `#[path]` is required because a bare
//! `mod <name>;` in an integration-test crate root resolves to the sibling
//! `tests/<name>.rs`, not the `harness_foreign_module/` subdirectory.

#[path = "harness_foreign_module/codec.rs"]
mod codec;

#[path = "harness_foreign_module/fixture_trees.rs"]
mod fixture_trees;

#[path = "harness_foreign_module/module_text.rs"]
mod module_text;

#[path = "harness_foreign_module/generate_golden.rs"]
mod generate_golden;

#[path = "harness_foreign_module/regeneration_identity.rs"]
mod regeneration_identity;

#[path = "harness_foreign_module/provider_seam.rs"]
mod provider_seam;
