//! The `export` command's structured rejection: why a GUI export wrote nothing, typed for the frontend; Tauri reports IPC-level failures as plain strings instead.

use serde::Serialize;

/// reify-eval engine_build.rs's (held) export-only diagnostic for an export set
/// with no product body; export_error_tests pins it against the real engine.
pub const NO_PRODUCT_BODY_DIAGNOSTIC: &str =
    "all realized bodies are aux; no product geometry to export";

/// Why the `export` command wrote no file, with the engine's message verbatim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportError {
    /// The export set held no product body: every final body is aux
    /// (docs/prds/geometry-on-the-core.md §5.8).
    NoProductBody { message: String },
    /// Any other refusal or failure.
    Failed { message: String },
}

impl ExportError {
    /// Classify an export failure message, keeping it verbatim.
    pub fn from_message(message: String) -> Self {
        if message.contains(NO_PRODUCT_BODY_DIAGNOSTIC) {
            Self::NoProductBody { message }
        } else {
            Self::Failed { message }
        }
    }
}
