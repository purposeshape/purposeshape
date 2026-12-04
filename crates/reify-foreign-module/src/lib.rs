//! Generated foreign modules: the `.ri` text a `ForeignModuleProvider`
//! writes for an imported CAD assembly, the header codec that reads it back,
//! and the provider seam the compiler drives
//! (`docs/prds/v0_6/step-assembly-import.md` §5 C2 and C3).

mod digest;
mod freshness;
mod header;
mod identity;
mod names;
mod pose;
mod version;

pub use digest::{DigestParseError, Sha256Digest};
pub use freshness::FreshnessKey;
pub use header::{
    GeneratedModule, HEADER_FORMAT, HeaderError, Integrity, ModuleHeader, render_module,
};
pub use identity::{
    IdentityTable, OccurrenceRecord, OmittedRecord, ProductKey, ProductRecord, Rematch,
    RematchedRecord, RetiredRecord,
};
pub use version::{GENERATOR_VERSION, ReaderVersion, ReaderVersionParseError};
