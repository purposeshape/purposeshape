//! The forms of a solve's objectives that an `[[expect]]` row pins
//! (docs/prds/solve-on-the-core.md sections 5.7, 5.8 and 5.11): what a
//! solve's ranks record and what its report names, as against what a
//! solve reads from `problem` (relation_forms.rs).

use reify_core::InstancePath;
use serde::Deserialize;

/// One objective line, by the instance that writes it and its source text:
/// a term of a rank, or an objective a conflict names.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveLine {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub writer: InstancePath,
    pub line: String,
}
