//! The quiet names of five unfaithful rungs, kept ONLY for the files held by
//! #10510 (docs/notes/old-evaluation-core-hold.toml), which may not be edited
//! until that hold releases them.
//!
//! Each is a `#[doc(hidden)]` re-export of its loud `bootstrap_*` rung, so a
//! call through it is the same function (and the same `#[track_caller]`
//! location). The rung ratchet (`crate::rung_ratchet::LEGACY_ALIASES`)
//! confines these names to ledger rows marked `:: legacy-names`, so a quiet
//! name cannot spread to a new file. #12142 (held on #10510) renames the held
//! call sites and deletes this module.

#[doc(hidden)]
pub use crate::compile::bootstrap_compile_source as compile_source;
#[doc(hidden)]
pub use crate::compile::bootstrap_compile_source_with_stdlib as compile_source_with_stdlib;
#[doc(hidden)]
pub use crate::compile::bootstrap_parse_and_compile as parse_and_compile;
#[doc(hidden)]
pub use crate::compile::bootstrap_parse_and_compile_with_stdlib as parse_and_compile_with_stdlib;
#[cfg(feature = "eval-helpers")]
#[doc(hidden)]
pub use crate::eval_helpers::bootstrap_make_engine as make_engine;
