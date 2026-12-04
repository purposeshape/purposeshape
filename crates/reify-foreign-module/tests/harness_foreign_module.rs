//! Integration-test harness for reify-foreign-module: one compile unit, one
//! module per concern. Explicit `#[path]` is required because a bare
//! `mod <name>;` in an integration-test crate root resolves to the sibling
//! `tests/<name>.rs`, not the `harness_foreign_module/` subdirectory.

#[path = "harness_foreign_module/codec.rs"]
mod codec;
