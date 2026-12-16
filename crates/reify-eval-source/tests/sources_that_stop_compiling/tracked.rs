//! Which `.ri` files a repository tracks, and which of them the sweep does not
//! compile as an entry: the corpus tree and the standard library's modules.

use std::path::Path;

use reify_compiler::stdlib_loader::stdlib_sources;

/// The tree of this PRD's own corpus, which the list excludes.
pub const CORPUS_PREFIX: &str = "crates/reify-eval-instances/tests/corpus/";

/// Every `*.ri` file git's index tracks under `root`, as sorted repo-relative
/// paths with forward slashes. Asked of git, not of the filesystem, so a
/// scratch file is never swept; built through `reify_git_env::command`, so an
/// ambient `GIT_DIR` cannot redirect it.
pub fn tracked_ri_paths(root: &Path) -> Vec<String> {
    let output = reify_git_env::command(root)
        .args(["ls-files", "-z", "--", "*.ri"])
        .output()
        .unwrap_or_else(|e| panic!("cannot run `git ls-files` in {}: {e}", root.display()));
    assert!(
        output.status.success(),
        "`git ls-files` failed in {} ({}): {}",
        root.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let listing = String::from_utf8(output.stdout).expect("git ls-files output is UTF-8");
    let mut paths: Vec<String> = listing
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths
}

pub fn in_corpus(path: &str) -> bool {
    path.starts_with(CORPUS_PREFIX)
}

/// The embedded standard library's modules, each by its registered path and
/// text.
pub struct StdlibModules(Vec<(&'static str, String)>);

impl StdlibModules {
    pub fn embedded() -> Self {
        Self(stdlib_sources())
    }

    /// The registered path of the stdlib module whose text is `text`.
    pub fn module_of(&self, text: &str) -> Option<&'static str> {
        self.0
            .iter()
            .find(|(_, source)| source == text)
            .map(|(module, _)| *module)
    }
}
