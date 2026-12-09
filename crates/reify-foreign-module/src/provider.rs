//! The seam the compiler drives (C3, D11): for one foreign import, a
//! `ForeignModuleProvider` makes the generated path hold a current
//! generated module. The compiler never links a kernel; hosts install a
//! provider.

use std::fmt;
use std::path::{Component, PathBuf};

use reify_core::ModulePath;

use crate::delta::Delta;
use crate::diagnostics::GenerateError;
use crate::freshness::FreshnessKey;
use crate::header::{GeneratedModule, HeaderError, Integrity};
use crate::version::ReaderVersion;

pub trait ForeignModuleProvider: Send + Sync {
    /// The reader's major.minor, part of every freshness key (D4).
    fn reader_version(&self) -> ReaderVersion;

    fn materialize(&self, req: &ForeignImport) -> Result<Materialized, ForeignError>;
}

/// One foreign import, resolved by the compiler.
#[derive(Clone, Debug, PartialEq)]
pub struct ForeignImport {
    pub importing_file: PathBuf,
    pub importing_module: ModulePath,
    /// The source path as the import statement spells it.
    pub literal_path: String,
    pub resolved_source_path: PathBuf,
    pub generated_path: PathBuf,
    pub module_key: ModulePath,
    /// The key the generated module must carry to be current (D4).
    pub freshness: FreshnessKey,
}

impl ForeignImport {
    /// The source path as the generated module spells it: relative to the
    /// generated file's directory, `/`-separated.
    pub fn source_path_from_generated(&self) -> Result<String, ForeignError> {
        let unspellable = || ForeignError::UnspellableSourcePath {
            path: self.resolved_source_path.clone(),
            generated_path: self.generated_path.clone(),
        };
        let directory = self.generated_path.parent().ok_or_else(unspellable)?;
        let relative =
            pathdiff::diff_paths(&self.resolved_source_path, directory).ok_or_else(unspellable)?;
        let segments = relative
            .components()
            .map(|component| match component {
                Component::Normal(segment) => segment.to_str(),
                Component::ParentDir => Some(".."),
                Component::CurDir => Some("."),
                Component::RootDir | Component::Prefix(_) => None,
            })
            .collect::<Option<Vec<&str>>>()
            .ok_or_else(unspellable)?;
        Ok(segments.join("/"))
    }
}

impl GeneratedModule {
    /// Intact, and generated under this import's freshness key, module key
    /// and source path.
    pub fn is_current_for(&self, req: &ForeignImport) -> bool {
        self.integrity() == Integrity::Intact
            && self.freshness_key() == req.freshness
            && *self.module_key() == req.module_key
            && req
                .source_path_from_generated()
                .is_ok_and(|source| source == self.source())
    }
}

/// The outcome of a materialization: `delta` is `None` when the module was
/// already current and nothing was generated.
#[derive(Clone, Debug, PartialEq)]
pub struct Materialized {
    pub generated_path: PathBuf,
    pub delta: Option<Delta>,
}

/// Why a foreign import could not be materialized.
#[derive(Clone, Debug, PartialEq)]
pub enum ForeignError {
    /// The source cannot be read as a document of the provider's format.
    SourceUnreadable {
        path: PathBuf,
        detail: String,
    },
    /// The source path has no UTF-8 spelling relative to the generated
    /// module's directory.
    UnspellableSourcePath {
        path: PathBuf,
        generated_path: PathBuf,
    },
    /// The generated module was edited by hand; it is never overwritten (D5).
    GeneratedModuleEdited {
        path: PathBuf,
    },
    /// The file at the generated path is not a generated module.
    GeneratedModuleUnreadable {
        path: PathBuf,
        error: HeaderError,
    },
    Generate(GenerateError),
    Io {
        path: PathBuf,
        detail: String,
    },
    /// No provider can serve this import in this build or on this host.
    Unavailable {
        detail: String,
    },
}

impl ForeignError {
    pub fn code(&self) -> &'static str {
        match self {
            ForeignError::SourceUnreadable { .. } => "E_FOREIGN_SOURCE_UNREADABLE",
            ForeignError::UnspellableSourcePath { .. } => "E_FOREIGN_SOURCE_PATH_UNSPELLABLE",
            ForeignError::GeneratedModuleEdited { .. } => "E_GENERATED_MODULE_EDITED",
            ForeignError::GeneratedModuleUnreadable { .. } => "E_GENERATED_MODULE_UNREADABLE",
            ForeignError::Generate(error) => error.code(),
            ForeignError::Io { .. } => "E_GENERATED_MODULE_IO",
            ForeignError::Unavailable { .. } => "E_FOREIGN_PROVIDER_UNAVAILABLE",
        }
    }
}

impl fmt::Display for ForeignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            ForeignError::SourceUnreadable { path, detail } => {
                write!(f, "{code}: cannot read {}: {detail}", path.display())
            }
            ForeignError::UnspellableSourcePath {
                path,
                generated_path,
            } => write!(
                f,
                "{code}: {} has no UTF-8 path relative to the directory of {}",
                path.display(),
                generated_path.display()
            ),
            ForeignError::GeneratedModuleEdited { path } => write!(
                f,
                "{code}: {} was edited by hand and is not regenerated; move the edits into a \
                 specialization body, then delete the file to regenerate it",
                path.display()
            ),
            ForeignError::GeneratedModuleUnreadable { path, error } => write!(
                f,
                "{code}: {} is not a generated module: {error}",
                path.display()
            ),
            ForeignError::Generate(error) => error.fmt(f),
            ForeignError::Io { path, detail } => write!(f, "{code}: {}: {detail}", path.display()),
            ForeignError::Unavailable { detail } => write!(f, "{code}: {detail}"),
        }
    }
}

impl std::error::Error for ForeignError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ForeignError::GeneratedModuleUnreadable { error, .. } => Some(error),
            ForeignError::Generate(error) => Some(error),
            _ => None,
        }
    }
}
