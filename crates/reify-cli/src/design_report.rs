//! The design-health manifest `reify eval --report json` prints (task 5390).
//!
//! One JSON document, schema id [`SCHEMA_ID`]; its keys, units, ordering rules
//! and documented limits are in `docs/design-health-report.md`. Every section
//! is built from sorted collections so two runs over the same design print
//! byte-identical output.

use serde_json::{Value as Json, json};

/// The schema id every report carries under `schema`.
pub(crate) const SCHEMA_ID: &str = "reify-design-health/v1";

/// The design-health manifest of one evaluated design.
pub(crate) struct DesignReport {
    /// The entry module's declared path, dotted (`main`, `a.b`).
    pub(crate) entry_module: String,
    /// Whether the design was realized on a kernel-backed engine (a module
    /// with geometry); `false` means a pure evaluation with no bodies.
    pub(crate) realized: bool,
    /// The engine's default geometry kernel, when one is registered.
    pub(crate) kernel: Option<String>,
}

impl DesignReport {
    /// The report as one JSON object.
    pub(crate) fn to_json(&self) -> Json {
        json!({
            "schema": SCHEMA_ID,
            "entry_module": self.entry_module,
            "realized": self.realized,
            "kernel": self.kernel,
            "bodies": [],
            "census": [],
            "undef_cells": [],
            "constraints": [],
        })
    }
}
