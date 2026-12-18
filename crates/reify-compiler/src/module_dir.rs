//! The directory of a module's `.ri` file, against which the module's
//! relative imported-field paths resolve.

use std::path::{Path, PathBuf};

/// The absolute, canonical-where-possible directory of a module's `.ri` file.
///
/// Invariant: the path is absolute and valid UTF-8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModuleDir(PathBuf);

impl ModuleDir {
    /// The directory holding `module_file`, canonicalized when it exists and
    /// made absolute against the working directory otherwise. A bare file name
    /// lives in `.`. `None` when no absolute UTF-8 directory can be formed: a
    /// non-UTF-8 directory, or a working directory that no longer exists. The
    /// module then compiles as a fileless one does, deliberately without a
    /// diagnostic, so its relative imported-field paths stay as written.
    pub(crate) fn of_file(module_file: &Path) -> Option<ModuleDir> {
        let dir = module_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let absolute = std::fs::canonicalize(dir)
            .or_else(|_| std::path::absolute(dir))
            .ok()?;
        absolute.to_str()?;
        Some(ModuleDir(absolute))
    }

    /// `written` unchanged when absolute, otherwise joined onto this directory.
    pub(crate) fn resolve(&self, written: &str) -> String {
        if Path::new(written).is_absolute() {
            return written.to_owned();
        }
        self.0
            .join(written)
            .into_os_string()
            .into_string()
            .expect("a UTF-8 directory joined with a UTF-8 path is UTF-8")
    }
}
