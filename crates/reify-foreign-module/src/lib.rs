//! Generated foreign modules: the `.ri` text a `ForeignModuleProvider`
//! writes for an imported CAD assembly, the header codec that reads it back,
//! and the provider seam the compiler drives
//! (`docs/prds/v0_6/step-assembly-import.md` §5 C2 and C3).

mod delta;
mod diagnostics;
mod digest;
mod emit;
mod extents;
mod freshness;
mod generate;
mod header;
mod identity;
mod matching;
mod names;
mod pose;
mod provider;
mod version;
mod write;

pub use delta::{Change, Delta, OccurrenceChange};
pub use diagnostics::{GenerateError, GenerateWarning};
pub use digest::{DigestParseError, Sha256Digest};
pub use extents::Aabb;
pub use freshness::FreshnessKey;
pub use generate::{Generation, GenerationInput, generate};
pub use header::{
    GeneratedModule, HEADER_FORMAT, HeaderError, Integrity, ModuleHeader, render_module,
};
pub use identity::{
    IdentityTable, OccurrenceRecord, OmittedRecord, ProductKey, ProductRecord, Rematch,
    RematchedRecord, RetiredRecord,
};
pub use provider::{ForeignError, ForeignImport, ForeignModuleProvider, Materialized};
pub use version::{GENERATOR_VERSION, ReaderVersion, ReaderVersionParseError};
pub use write::regenerate_under_lock;
