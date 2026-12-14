//! The `reify doc` tool's data model and its HTML, Markdown and JSON formatters,
//! which render the model through one shared format-neutral view.
//!
//! This crate provides serde-friendly model types that represent the documentation
//! surface of a compiled Reify module. It is intentionally dependency-free beyond
//! `serde`/`serde_json` so it can be embedded in any downstream consumer without
//! pulling in the full compiler stack.

pub mod cross_refs;
pub mod expr_text;
pub mod fmt_html;
pub mod fmt_json;
pub mod fmt_markdown;
pub mod model;
pub(crate) mod util;
pub(crate) mod view;
