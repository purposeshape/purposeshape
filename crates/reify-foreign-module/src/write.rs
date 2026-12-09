//! Writing a generated module (D5). A regeneration runs under an exclusive
//! advisory lock on the generated directory, so no lock file lands in the
//! committed tree. It re-checks currency under the lock, never overwrites
//! an edited or foreign file, and replaces the module by renaming a
//! temporary file over it.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::generate::Generation;
use crate::header::{GeneratedModule, Integrity};
use crate::provider::{ForeignError, ForeignImport, Materialized};

/// Makes `req.generated_path` current, calling `produce` with the parsed
/// previous module (if any) only when it is not. An error from `produce`
/// leaves the existing file untouched.
pub fn regenerate_under_lock(
    req: &ForeignImport,
    produce: impl FnOnce(Option<&GeneratedModule>) -> Result<Generation, ForeignError>,
) -> Result<Materialized, ForeignError> {
    let path = &req.generated_path;
    let directory = path.parent().ok_or_else(|| ForeignError::Io {
        path: path.clone(),
        detail: "the generated path has no parent directory".to_string(),
    })?;
    fs::create_dir_all(directory).map_err(io_error(directory))?;
    let lock = File::open(directory).map_err(io_error(directory))?;
    lock.lock().map_err(io_error(directory))?;

    let previous = read_previous(path)?;
    if let Some(previous) = &previous {
        if let Integrity::Edited { .. } = previous.integrity() {
            return Err(ForeignError::GeneratedModuleEdited { path: path.clone() });
        }
        if previous.is_current_for(req) {
            return Ok(Materialized {
                generated_path: path.clone(),
                delta: None,
            });
        }
    }
    let generation = produce(previous.as_ref())?;
    replace(path, generation.text.as_bytes())?;
    Ok(Materialized {
        generated_path: path.clone(),
        delta: Some(generation.delta),
    })
}

fn read_previous(path: &Path) -> Result<Option<GeneratedModule>, ForeignError> {
    match fs::read_to_string(path) {
        Ok(text) => GeneratedModule::parse(&text).map(Some).map_err(|error| {
            ForeignError::GeneratedModuleUnreadable {
                path: path.to_path_buf(),
                error,
            }
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path)(error)),
    }
}

/// Writes `bytes` to a temporary sibling of `path`, then renames it over
/// `path`. The caller holds the directory lock, so the sibling's fixed name
/// is never shared.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), ForeignError> {
    let temporary = temporary_sibling(path);
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    written.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        io_error(path)(error)
    })
}

fn temporary_sibling(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".regenerating");
    path.with_file_name(name)
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ForeignError + '_ {
    move |error| ForeignError::Io {
        path: path.to_path_buf(),
        detail: error.to_string(),
    }
}
