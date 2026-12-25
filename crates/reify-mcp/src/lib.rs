//! MCP (Model Context Protocol) tool layer for Reify.
//!
//! Provides the MCP tool registry and its 16 tools for reading model state,
//! writing source/parameters, navigation, and language reference; the
//! `ReifyToolContext` seam those tools call through and their wire types; the
//! language-reference chunks; and the JSON-RPC 2.0 envelope with its reply rule
//! (`jsonrpc::classify`) for an endpoint that hosts them.

pub mod context;
pub mod jsonrpc;
pub mod registry;
pub mod tools;
pub mod types;

// Re-export key types for convenient access
pub use context::ReifyToolContext;
pub use registry::ToolRegistry;
pub use tools::register_all_tools;
pub use types::{
    ConstraintInfo, DiagnosticInfo, EvalStatusInfo, OpenFileInfo, ParameterInfo, SelectionInfo,
    SetParamResult, SourceContent, SourceLocationInfo, ToolError, ToolInfo, UpdateResult,
};

#[cfg(any(test, feature = "test-support"))]
pub use context::MockToolContext;
