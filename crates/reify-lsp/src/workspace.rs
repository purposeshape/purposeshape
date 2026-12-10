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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tower_lsp::lsp_types::Url;

    use super::*;

    #[test]
    fn import_resolver_reads_open_buffers_over_disk_and_std_from_the_stdlib_root() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-ws-");
        let tmp = guard.path().to_path_buf();
        let custom_std = tmp.join("custom-std");
        std::fs::create_dir_all(&custom_std).unwrap();
        std::fs::write(tmp.join("parts.ri"), "disk parts").unwrap();
        std::fs::write(tmp.join("closed.ri"), "disk closed").unwrap();
        std::fs::write(custom_std.join("mymod.ri"), "std mymod").unwrap();
        let open_docs = HashMap::from([(tmp.join("parts.ri"), "buffer parts".to_string())]);

        let snapshot = WorkspaceSnapshot::new(
            WorkspaceRoots::resolve(tmp.clone(), Some(custom_std.clone())),
            open_docs,
        );
        let resolve = snapshot.import_resolver();

        let at = |path: PathBuf, text: &str| {
            Some((Url::from_file_path(path).unwrap(), text.to_string()))
        };
        assert_eq!(
            resolve("parts"),
            at(tmp.join("parts.ri"), "buffer parts"),
            "the open buffer wins"
        );
        assert_eq!(resolve("closed"), at(tmp.join("closed.ri"), "disk closed"));
        assert_eq!(
            resolve("std.mymod"),
            at(custom_std.join("mymod.ri"), "std mymod")
        );
        assert_eq!(resolve("missing"), None);
    }
}
