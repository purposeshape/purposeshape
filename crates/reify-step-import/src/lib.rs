//! The OCCT-backed `ForeignModuleProvider` for STEP assemblies: reads a STEP
//! file through `reify-kernel-occt`, measures its parts, and generates the
//! foreign module through `reify-foreign-module`
//! (`docs/prds/v0_6/step-assembly-import.md` §5 C3, D11). The compiler never
//! links a kernel: hosts (the CLI and the GUI) install this provider.
//!
//! In a build without OCCT no provider can be constructed: `new` and
//! `with_clock` return `ForeignError::Unavailable`.

mod clock;
#[cfg(has_occt)]
mod part_extents;

use std::time::SystemTimeError;

use reify_foreign_module::{
    ForeignError, ForeignImport, ForeignModuleProvider, GeneratedModule, Generation, Materialized,
    ReaderVersion, regenerate_under_lock,
};

pub use clock::utc_now_rfc3339;

/// Reads STEP sources with the OCCT this binary links. Holds no kernel or
/// document: both are created and dropped inside each materialization, so
/// the provider is `Send + Sync` though they are not.
#[derive(Clone, Copy, Debug)]
pub struct StepImportProvider {
    /// RFC 3339 UTC; stamps each regeneration.
    clock: Clock,
    occt_soname: &'static str,
    reader: ReaderVersion,
}

/// Reads the current instant as RFC 3339 UTC; an error when the system clock
/// reads before 1970.
pub type Clock = fn() -> Result<String, SystemTimeError>;

impl StepImportProvider {
    // G-allow: consumed by ε #8059 (StepImportProvider::new)
    pub fn new() -> Result<StepImportProvider, ForeignError> {
        StepImportProvider::with_clock(utc_now_rfc3339)
    }

    // G-allow: consumed by ε #8059 (StepImportProvider::with_clock)
    pub fn with_clock(clock: Clock) -> Result<StepImportProvider, ForeignError> {
        let occt_soname =
            reify_kernel_occt::occt_soname().ok_or_else(|| ForeignError::Unavailable {
                detail: "this build has no OCCT, so it cannot read STEP files".to_string(),
            })?;
        let reader = occt_soname
            .parse()
            .map_err(|error| ForeignError::Unavailable {
                detail: format!("the linked OCCT SONAME is not a reader version: {error}"),
            })?;
        Ok(StepImportProvider {
            clock,
            occt_soname,
            reader,
        })
    }

    #[cfg(has_occt)]
    fn generate(
        &self,
        req: &ForeignImport,
        previous: Option<&GeneratedModule>,
    ) -> Result<Generation, ForeignError> {
        use reify_foreign_module::{GenerationInput, generate};
        use reify_kernel_occt::StepDocument;

        let regenerated_at = (self.clock)().map_err(|error| ForeignError::Unavailable {
            detail: format!(
                "the system clock reads {:?} before 1970, so it cannot stamp a regeneration",
                error.duration()
            ),
        })?;
        let doc = StepDocument::read(&req.resolved_source_path).map_err(|error| {
            ForeignError::SourceUnreadable {
                path: req.resolved_source_path.clone(),
                detail: error.to_string(),
            }
        })?;
        let part_aabbs = part_extents::part_aabbs(&doc)?;
        let source = req.source_path_from_generated()?;
        generate(&GenerationInput {
            tree: doc.tree(),
            part_aabbs: &part_aabbs,
            module_key: &req.module_key,
            source: &source,
            freshness: &req.freshness,
            occt_soname: self.occt_soname,
            regenerated_at: &regenerated_at,
            previous,
        })
        .map_err(ForeignError::Generate)
    }

    #[cfg(not(has_occt))]
    fn generate(
        &self,
        _req: &ForeignImport,
        _previous: Option<&GeneratedModule>,
    ) -> Result<Generation, ForeignError> {
        Err(ForeignError::Unavailable {
            detail: format!("OCCT {} is not linked into this build", self.occt_soname),
        })
    }
}

impl ForeignModuleProvider for StepImportProvider {
    /// The linked OCCT SONAME's major.minor.
    fn reader_version(&self) -> ReaderVersion {
        self.reader
    }

    fn materialize(&self, req: &ForeignImport) -> Result<Materialized, ForeignError> {
        regenerate_under_lock(req, |previous| self.generate(req, previous))
    }
}
