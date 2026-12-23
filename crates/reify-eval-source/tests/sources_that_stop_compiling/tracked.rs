//! Which tracked `.ri` files the sweep does not compile as an entry: the
//! corpus tree and the standard library's modules. The tracked listing itself
//! is the shared `reify_test_support::examples_corpus::tracked_ri_paths`.

use reify_compiler::stdlib_loader::stdlib_sources;

/// The tree of this PRD's own corpus, which the list excludes.
pub const CORPUS_PREFIX: &str = "crates/reify-eval-instances/tests/corpus/";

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
