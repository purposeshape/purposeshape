//! One module of a program entry's import tier, compiled, and how the entry
//! reaches it.

use std::path::PathBuf;

use crate::types::CompiledModule;

/// One module of a program entry's import tier, compiled.
#[derive(Debug, Clone)]
pub struct CompiledImportUnit {
    /// The dotted path that imports it: the entry's own import, or the
    /// re-exporting `pub import`. It equals the module key.
    pub import_path: String,
    /// How the entry reaches it.
    pub reach: ImportReach,
    /// The compiled module.
    pub module: CompiledModule,
    /// The file it was compiled from; `None` for an embedded std module.
    pub origin: Option<PathBuf>,
}

/// How a program's entry reaches one of its import units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportReach {
    /// The entry imports it.
    Direct,
    /// Reached only through a direct import's chain of `pub import` edges
    /// (resolution-unification D-7).
    ReExported,
}
