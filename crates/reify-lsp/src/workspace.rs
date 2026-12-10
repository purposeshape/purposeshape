//! How the cross-file LSP requests see the workspace's files: the roots its
//! imports resolve from, fixed once at `initialize`.

use std::path::PathBuf;

use reify_compiler::module_dag::dev_stdlib_root;

/// The directories a workspace's imports resolve from: user imports from
/// `root`, `std.*` imports from `stdlib_root`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkspaceRoots {
    pub(crate) root: PathBuf,
    pub(crate) stdlib_root: PathBuf,
}

impl WorkspaceRoots {
    /// The roots of the workspace at `root`: the client's explicit
    /// `stdlib_path` when it sent one, else the dev checkout's stdlib under
    /// `root`.
    pub(crate) fn resolve(root: PathBuf, stdlib_path: Option<PathBuf>) -> Self {
        let stdlib_root = stdlib_path.unwrap_or_else(|| dev_stdlib_root(&root));
        Self { root, stdlib_root }
    }
}
