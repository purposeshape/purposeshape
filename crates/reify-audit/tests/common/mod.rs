//! Shared test helpers for reify-audit integration tests.
//!
//! Each consuming test binary adds `mod common;` at its top level; Cargo
//! treats `tests/common/mod.rs` as a module file (not a separate test
//! binary). `#[allow(dead_code)]` on individual items suppresses warnings
//! when a given test binary consumes only a subset of the helpers.

pub mod schema;
pub mod fixtures;
pub mod git_env;
pub mod replay;
pub mod net;
pub mod index_fixture;
pub mod mcp_mock;
pub mod findings;
pub mod truncated_reply;
pub mod task_store;
pub mod ptodo_tree;
pub mod pdoccover_tree;
pub mod jcodemunch_payloads;
pub mod p5_fixtures;
