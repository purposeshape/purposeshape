use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use reify_ast::ParsedModule;
use reify_compiler::cfg::CfgSet;
use reify_core::ModulePath;
use tower_lsp::lsp_types::Url;

use crate::analysis::{Analysis, DocumentInput, EngineMode, analyse};
use crate::document_parse::{document_module_path, parse_under};

/// State of a single open document.
pub struct DocumentState {
    pub text: String,
    pub version: i32,
    /// This document's module identity, derived once from its URI at
    /// construction (by [`DocumentStore`]).
    ///
    /// Owned by the document rather than supplied per parse request: every parse
    /// of this document uses this one path, so the cached parse below can never
    /// be built under a module name that disagrees with a later caller's. This
    /// is what makes [`DocumentState::parsed_module`] argument-free and removes
    /// the footgun of a per-call module path that a cache hit would silently
    /// ignore.
    module_path: ModulePath,
    /// The URI this document was opened at, fixed at construction: the
    /// identity [`DocumentState::analysis`] compiles the document as (its
    /// entry path for a `file:` URI, a detached entry otherwise).
    uri: Url,
    /// The cfg this document compiles under, fixed at construction from the
    /// [`DocumentStore`]'s session cfg. A session-cfg change re-stamps the
    /// document (a fresh `DocumentState`, fresh caches), so the memo below can
    /// never hold a compile under a cfg other than this one.
    cfg: CfgSet,
    /// Lazily-filled, per-version cache of the prelude-aware parse of `text`.
    ///
    /// Filled on the first [`DocumentState::parsed_module`] call after this
    /// state is created, then shared (as a cheap `Arc` clone) by every later
    /// call for the same document version. A version bump replaces the whole
    /// `DocumentState` with a fresh one whose cache starts empty, so the cache
    /// is keyed by document version by construction — no version compare, no
    /// data race. The `Mutex` provides interior mutability so the cache can
    /// fill while a caller holds only a shared reference to the document.
    parsed_cache: Mutex<Option<Arc<ParsedModule>>>,
    /// Lazily-filled, per-version memo of this document's [`Analysis`]: its
    /// one compile, its eval-readiness verdict, and the check its views share.
    ///
    /// Keyed by document version the same way `parsed_cache` is: a version
    /// bump or a session-cfg change replaces the whole `DocumentState`, and
    /// with it this memo.
    analysis: OnceLock<Arc<Analysis>>,
}

impl DocumentState {
    /// Create the state of the document at `uri`, version `version`, whose
    /// text is `text`, compiling under `cfg`, with empty caches.
    ///
    /// The document's module identity is derived from `uri` here, once, and
    /// reused for every parse of this document, so the cached parse is never
    /// keyed by a per-request value.
    pub fn new(uri: Url, text: String, version: i32, cfg: CfgSet) -> Self {
        Self {
            text,
            version,
            module_path: document_module_path(&uri),
            uri,
            cfg,
            parsed_cache: Mutex::new(None),
            analysis: OnceLock::new(),
        }
    }

    /// The URI this document was opened at.
    pub fn uri(&self) -> &Url {
        &self.uri
    }

    /// Return the prelude-aware parse of this document, parsing once and caching
    /// the result for the lifetime of this `DocumentState` (i.e. this document
    /// version).
    ///
    /// The parse uses the document's own [`ModulePath`] (fixed at construction),
    /// so repeated calls always describe the same module — there is no per-call
    /// module argument that a cache hit could silently ignore. The first call
    /// parses `text` under the document parse policy (the one
    /// [`crate::document_parse::parse_document`] applies) and stores the
    /// result behind an `Arc`; later calls return a clone of the SAME `Arc` (a
    /// cache hit — deterministically verifiable with `Arc::ptr_eq`). Lock
    /// poisoning is recovered rather than propagated, matching the crate's
    /// `eval_state` lock convention, so a panic mid-parse cannot wedge every
    /// subsequent request.
    ///
    /// The lock is held across the parse on purpose: concurrent callers for
    /// this version wait for the one in-flight parse and share its `Arc`
    /// (single-flight) rather than parsing again. A cold call can therefore
    /// block its thread for up to one parse, so callers invoke it inside their
    /// [`BlockingWorkPlacement`](crate::blocking_work::BlockingWorkPlacement)
    /// work, never inline on an async executor.
    pub fn parsed_module(&self) -> Arc<ParsedModule> {
        let mut cache = self.parsed_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(parsed) = cache.as_ref() {
            return Arc::clone(parsed);
        }
        let parsed = Arc::new(parse_under(&self.text, self.module_path.clone()));
        *cache = Some(Arc::clone(&parsed));
        parsed
    }

    /// Test-only peek at the parse cache WITHOUT forcing a parse.
    ///
    /// Returns the currently-cached parse, or `None` if the cache is still cold
    /// for this document version. Unlike [`DocumentState::parsed_module`] this
    /// never fills the cache, so a test can observe whether *something else*
    /// (e.g. a provider handler) populated it as a side effect — proving the
    /// provider consumed the shared cache rather than re-parsing internally.
    #[cfg(test)]
    pub(crate) fn peek_cached_parse(&self) -> Option<Arc<ParsedModule>> {
        self.parsed_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Return this document version's [`Analysis`], compiling once and
    /// memoising the result for the lifetime of this `DocumentState`.
    ///
    /// The compile reads the cached parse ([`DocumentState::parsed_module`]),
    /// the document's URI and its cfg, all fixed at construction, so there is
    /// no per-call argument a memo hit could silently ignore. Later calls
    /// return a clone of the SAME `Arc` (verifiable with `Arc::ptr_eq`). The
    /// analysis is traced ([`EngineMode::Traced`]): its views explain undef
    /// members.
    ///
    /// Single-flight like `parsed_module`: concurrent callers for this version
    /// wait for the one in-flight compile and share its `Arc`. A cold call can
    /// therefore block its thread for one compile, so callers invoke it inside
    /// their [`BlockingWorkPlacement`](crate::blocking_work::BlockingWorkPlacement)
    /// work, never inline on an async executor. The check is not run here:
    /// [`Analysis::check`] builds it on a view's first ask.
    pub fn analysis(&self) -> Arc<Analysis> {
        Arc::clone(self.analysis.get_or_init(|| {
            Arc::new(analyse(
                DocumentInput::with_parse(&self.text, &self.uri, self.parsed_module(), &self.cfg),
                EngineMode::Traced,
            ))
        }))
    }

    /// Test-only peek at the analysis memo WITHOUT forcing a compile, the
    /// memo's counterpart of [`DocumentState::peek_cached_parse`].
    #[cfg(test)]
    pub(crate) fn peek_analysis(&self) -> Option<Arc<Analysis>> {
        self.analysis.get().cloned()
    }
}

/// Stores open document contents, keyed by URI, and the session cfg every
/// one of them compiles under.
pub struct DocumentStore {
    documents: HashMap<Url, Arc<DocumentState>>,
    /// The cfg every document of the session compiles under: diagnostics,
    /// hover and completion alike, since all of them read a document's
    /// [`DocumentState::analysis`]. The one copy in the server;
    /// [`DocumentStore::set_session_cfg`] is its one writer.
    session_cfg: CfgSet,
}

impl Default for DocumentStore {
    fn default() -> Self {
        Self {
            documents: HashMap::new(),
            session_cfg: CfgSet::host_default(),
        }
    }
}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The state this store would hold for `text` at `uri`, version
    /// `version`: stamped with the session cfg, with empty caches. Nothing is
    /// stored.
    ///
    /// [`DocumentStore::open`] builds the state it stores through this;
    /// [`DocumentStore::update`] and [`DocumentStore::set_session_cfg`] stamp
    /// the same session cfg, spelled out on the disjoint field because they
    /// hold a slot of the map. The server also diagnoses a `didChange` for a
    /// URI it does not hold with it, so an unopened URI compiles under the
    /// session cfg like a stored document, without being stored.
    pub fn state_for(&self, uri: Url, text: String, version: i32) -> DocumentState {
        DocumentState::new(uri, text, version, self.session_cfg.clone())
    }

    /// Open the document at `uri` and return its state, as stored.
    pub fn open(&mut self, uri: Url, text: String, version: i32) -> Arc<DocumentState> {
        let state = Arc::new(self.state_for(uri.clone(), text, version));
        self.documents.insert(uri, Arc::clone(&state));
        state
    }

    /// Replace the held document at `uri` with version `version` of `text`
    /// and return its state, as stored, mirroring [`DocumentStore::open`].
    ///
    /// `Err` hands `text` back, storing nothing, when the store does not hold
    /// `uri`: the caller can still diagnose it through
    /// [`DocumentStore::state_for`].
    pub fn update(
        &mut self,
        uri: &Url,
        text: String,
        version: i32,
    ) -> Result<Arc<DocumentState>, String> {
        let Some(slot) = self.documents.get_mut(uri) else {
            return Err(text);
        };
        // Replace the whole state — and its empty caches — so the prior
        // version's parse and analysis are structurally invalidated (caches
        // keyed by document version). This is the invalidation point. The
        // module path is re-derived from the (unchanged) URI so the fresh
        // state parses under the same module identity. `state_for`'s stamp,
        // spelled out on the disjoint field: a `&self` call cannot borrow
        // while `slot` does.
        *slot = Arc::new(DocumentState::new(
            uri.clone(),
            text,
            version,
            self.session_cfg.clone(),
        ));
        Ok(Arc::clone(slot))
    }

    /// Compile every document under `cfg` from now on. A cfg other than the
    /// one held re-stamps every open document with it (a fresh
    /// `DocumentState`, same text and version, empty caches) and returns
    /// `true`; the cfg already held changes nothing, keeps every warm memo,
    /// and returns `false`.
    pub fn set_session_cfg(&mut self, cfg: CfgSet) -> bool {
        if self.session_cfg == cfg {
            return false;
        }
        self.session_cfg = cfg;
        // `state_for`'s stamp, spelled out on the disjoint field: a `&self`
        // call cannot borrow inside this `iter_mut`.
        for (uri, slot) in self.documents.iter_mut() {
            *slot = Arc::new(DocumentState::new(
                uri.clone(),
                slot.text.clone(),
                slot.version,
                self.session_cfg.clone(),
            ));
        }
        true
    }

    pub fn close(&mut self, uri: &Url) {
        self.documents.remove(uri);
    }

    pub fn get(&self, uri: &Url) -> Option<Arc<DocumentState>> {
        self.documents.get(uri).cloned()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Url, &Arc<DocumentState>)> {
        self.documents.iter()
    }

    /// Return a snapshot of all open documents keyed by filesystem path.
    ///
    /// Non-file URIs (e.g. `untitled:`) are silently skipped because they
    /// have no meaningful [`PathBuf`] representation.
    pub fn snapshot_as_path_map(&self) -> HashMap<PathBuf, String> {
        self.documents
            .iter()
            .filter_map(|(uri, doc)| uri.to_file_path().ok().map(|p| (p, doc.text.clone())))
            .collect()
    }

    /// Return a point-in-time snapshot of every open document's current version.
    ///
    /// Taken under the same lock acquisition as [`DocumentStore::snapshot_as_path_map`],
    /// the returned versions pair exactly with that text snapshot: `update`
    /// replaces the whole [`DocumentState`], so a version read here can never
    /// belong to different text than the one read beside it.
    ///
    /// Unlike its path-map sibling this keeps non-`file:` URIs — a version
    /// comparison is meaningful for any open document, however it is addressed.
    pub fn snapshot_versions(&self) -> HashMap<Url, i32> {
        self.documents
            .iter()
            .map(|(uri, doc)| (uri.clone(), doc.version))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_uri(name: &str) -> Url {
        Url::parse(&format!("file:///{name}.ri")).unwrap()
    }

    #[test]
    fn open_document_stores_text_and_uri() {
        let mut store = DocumentStore::new();
        let uri = test_uri("test");
        store.open(uri.clone(), "hello".to_string(), 1);
        let doc = store.get(&uri).expect("document should exist");
        assert_eq!(doc.text, "hello");
        assert_eq!(doc.version, 1);
    }

    #[test]
    fn get_document_returns_text_after_open() {
        let mut store = DocumentStore::new();
        let uri = test_uri("foo");
        store.open(uri.clone(), "content".to_string(), 0);
        assert!(store.get(&uri).is_some());
    }

    #[test]
    fn update_document_replaces_text() {
        let mut store = DocumentStore::new();
        let uri = test_uri("bar");
        store.open(uri.clone(), "original".to_string(), 1);
        store
            .update(&uri, "updated".to_string(), 2)
            .expect("opened");
        let doc = store.get(&uri).unwrap();
        assert_eq!(doc.text, "updated");
        assert_eq!(doc.version, 2);
    }

    #[test]
    fn close_document_removes_entry() {
        let mut store = DocumentStore::new();
        let uri = test_uri("baz");
        store.open(uri.clone(), "text".to_string(), 1);
        store.close(&uri);
        assert!(store.get(&uri).is_none());
    }

    #[test]
    fn get_returns_none_after_close() {
        let mut store = DocumentStore::new();
        let uri = test_uri("qux");
        store.open(uri.clone(), "text".to_string(), 1);
        store.close(&uri);
        assert!(store.get(&uri).is_none());
    }

    #[test]
    fn update_unopened_document_hands_the_text_back_and_stores_nothing() {
        let mut store = DocumentStore::new();
        let uri = test_uri("unknown");
        let refused = store.update(&uri, "text".to_string(), 1);
        assert_eq!(
            refused.err().as_deref(),
            Some("text"),
            "update on an unopened URI must hand its text back"
        );
        assert!(store.get(&uri).is_none(), "and must store nothing");
    }

    #[test]
    fn update_opened_document_returns_the_stored_state() {
        let mut store = DocumentStore::new();
        let uri = test_uri("known");
        store.open(uri.clone(), "original".to_string(), 1);
        let updated = store
            .update(&uri, "updated".to_string(), 2)
            .expect("update on an opened URI must succeed");
        assert_eq!(updated.text, "updated");
        assert!(
            Arc::ptr_eq(&updated, &store.get(&uri).expect("still open")),
            "update must return the very state it stored"
        );
    }

    #[test]
    fn open_two_documents_independently() {
        let mut store = DocumentStore::new();
        let uri_a = test_uri("a");
        let uri_b = test_uri("b");
        store.open(uri_a.clone(), "aaa".to_string(), 1);
        store.open(uri_b.clone(), "bbb".to_string(), 2);
        assert_eq!(store.get(&uri_a).unwrap().text, "aaa");
        assert_eq!(store.get(&uri_b).unwrap().text, "bbb");
    }

    #[test]
    fn snapshot_as_path_map_returns_path_keyed_entries() {
        let mut store = DocumentStore::new();
        let uri_a = test_uri("alpha");
        let uri_b = test_uri("beta");
        store.open(uri_a.clone(), "aaa".to_string(), 1);
        store.open(uri_b.clone(), "bbb".to_string(), 2);

        let map = store.snapshot_as_path_map();

        assert_eq!(map.len(), 2);
        let path_a = uri_a.to_file_path().unwrap();
        let path_b = uri_b.to_file_path().unwrap();
        assert_eq!(map.get(&path_a).unwrap(), "aaa");
        assert_eq!(map.get(&path_b).unwrap(), "bbb");
    }

    #[test]
    fn snapshot_as_path_map_skips_non_file_uris() {
        let mut store = DocumentStore::new();
        let file_uri = test_uri("real");
        let non_file_uri = Url::parse("untitled:Untitled-1").unwrap();
        store.open(file_uri.clone(), "file_content".to_string(), 1);
        store.open(non_file_uri, "untitled_content".to_string(), 2);

        let map = store.snapshot_as_path_map();

        assert_eq!(map.len(), 1);
        let path = file_uri.to_file_path().unwrap();
        assert_eq!(map.get(&path).unwrap(), "file_content");
    }

    #[test]
    fn snapshot_as_path_map_empty_store_returns_empty() {
        let store = DocumentStore::new();
        let map = store.snapshot_as_path_map();
        assert!(map.is_empty());
    }

    #[test]
    fn snapshot_versions_returns_uri_keyed_versions() {
        let mut store = DocumentStore::new();
        let uri_a = test_uri("alpha");
        let uri_b = test_uri("beta");
        store.open(uri_a.clone(), "aaa".to_string(), 1);
        store.open(uri_b.clone(), "bbb".to_string(), 4);
        store.update(&uri_b, "bbb2".to_string(), 7).expect("opened");

        let versions = store.snapshot_versions();

        assert_eq!(versions.len(), 2);
        assert_eq!(versions.get(&uri_a).copied(), Some(1));
        assert_eq!(
            versions.get(&uri_b).copied(),
            Some(7),
            "an updated document reports its CURRENT version, not its open-time one"
        );
    }

    #[test]
    fn snapshot_versions_empty_store_returns_empty() {
        let store = DocumentStore::new();
        let versions = store.snapshot_versions();
        assert!(versions.is_empty());
    }

    #[test]
    fn snapshot_versions_drops_closed_documents() {
        let mut store = DocumentStore::new();
        let uri_open = test_uri("still_open");
        let uri_closed = test_uri("now_closed");
        store.open(uri_open.clone(), "aaa".to_string(), 2);
        store.open(uri_closed.clone(), "bbb".to_string(), 3);
        store.close(&uri_closed);

        let versions = store.snapshot_versions();

        assert_eq!(versions.len(), 1);
        assert_eq!(versions.get(&uri_open).copied(), Some(2));
        assert!(
            !versions.contains_key(&uri_closed),
            "a closed document has no server-side version to report"
        );
    }

    #[test]
    fn iter_returns_all_open_documents() {
        let mut store = DocumentStore::new();
        let uri_a = test_uri("alpha");
        let uri_b = test_uri("beta");
        let uri_c = test_uri("gamma");
        store.open(uri_a.clone(), "aaa".to_string(), 1);
        store.open(uri_b.clone(), "bbb".to_string(), 2);
        store.open(uri_c.clone(), "ccc".to_string(), 3);

        let items: std::collections::HashMap<Url, String> = store
            .iter()
            .map(|(uri, doc)| (uri.clone(), doc.text.clone()))
            .collect();

        assert_eq!(items.len(), 3);
        assert_eq!(items.get(&uri_a).unwrap(), "aaa");
        assert_eq!(items.get(&uri_b).unwrap(), "bbb");
        assert_eq!(items.get(&uri_c).unwrap(), "ccc");
    }

    // --- step-01: per-document parse cache ---

    /// Two `parsed_module` calls on the same `DocumentState` return the SAME
    /// `Arc` allocation — proving the parse is memoized (no re-parse) within a
    /// single document version. `Arc::ptr_eq` is a deterministic stand-in for
    /// "the parse ran only once".
    #[test]
    fn parsed_module_caches_parse() {
        let mut store = DocumentStore::new();
        let uri = test_uri("cache");
        let source = "structure A {\n    param x: Length = 1mm\n}";
        store.open(uri.clone(), source.to_string(), 1);
        let doc = store.get(&uri).expect("document should exist");
        let a = doc.parsed_module();
        let b = doc.parsed_module();
        assert!(
            std::sync::Arc::ptr_eq(&a, &b),
            "second parsed_module call should return the same cached Arc (cache hit)"
        );
        assert!(
            !a.declarations.is_empty(),
            "parsed module should have declarations for valid source"
        );
    }

    /// The cached `ParsedModule` reflects the document text: a two-declaration
    /// source yields two top-level declarations.
    #[test]
    fn parsed_module_reflects_text() {
        let mut store = DocumentStore::new();
        let uri = test_uri("reflect");
        let source = "structure A {\n    param x: Length = 1mm\n}\nstructure B {\n    param y: Length = 2mm\n}";
        store.open(uri.clone(), source.to_string(), 1);
        let doc = store.get(&uri).expect("document should exist");
        let parsed = doc.parsed_module();
        assert_eq!(
            parsed.declarations.len(),
            2,
            "cached parse should reflect the two top-level declarations in the text"
        );
    }

    /// A version bump replaces the whole `DocumentState` (and its empty cache),
    /// so the post-update parse is a DIFFERENT `Arc` allocation that reflects the
    /// new text — the cache is keyed by document version by construction.
    #[test]
    fn update_invalidates_parse_cache() {
        let mut store = DocumentStore::new();
        let uri = test_uri("invalidate");

        // v1: a single declaration.
        store.open(
            uri.clone(),
            "structure A {\n    param x: Length = 1mm\n}".to_string(),
            1,
        );
        let a = {
            let doc = store.get(&uri).expect("document should exist at v1");
            doc.parsed_module()
        };
        assert_eq!(a.declarations.len(), 1, "v1 has one declaration");

        // v2: two declarations — fresh DocumentState with an empty cache.
        store
            .update(
                &uri,
                "structure A {\n    param x: Length = 1mm\n}\nstructure B {\n    param y: Length = 2mm\n}"
                    .to_string(),
                2,
            )
            .expect("opened");
        let c = {
            let doc = store.get(&uri).expect("document should exist at v2");
            doc.parsed_module()
        };

        assert!(
            !std::sync::Arc::ptr_eq(&a, &c),
            "version bump must invalidate the cache (different Arc allocation)"
        );
        assert_eq!(
            c.declarations.len(),
            2,
            "post-update cached parse should reflect the new text (two declarations)"
        );
    }

    /// R3: the module path a file document's cached parse carries is the one
    /// `compile_program` compiles that file as, at both derivation points
    /// (`open` and `update`). Covers a non-`.ri` extension and a file name
    /// that percent-encodes in its URI.
    #[test]
    fn cached_parse_module_path_is_compile_programs_entry_path() {
        use reify_compiler::cfg::CfgSet;
        use reify_compiler::program;
        use reify_constraints::SimpleConstraintChecker;

        let guard = reify_test_support::prefixed_tempdir("reify-lsp-document-path-");
        let text = "structure def Plate {\n    param w : Length = 10mm\n}\n";
        for file_name in ["gear.ri", "notes.reify", "two words.ri"] {
            let path = guard.path().join(file_name);
            std::fs::write(&path, text).expect("write entry");
            let uri = Url::from_file_path(&path).expect("file uri");
            let expected = program::compile_program(
                &path,
                text,
                &program::entry_dir_resolver(&path),
                &CfgSet::host_default(),
                &SimpleConstraintChecker,
            )
            .entry()
            .path
            .clone();

            let mut store = DocumentStore::new();
            store.open(uri.clone(), text.to_string(), 1);
            let opened = store.get(&uri).expect("opened").parsed_module().path.clone();
            assert_eq!(
                opened, expected,
                "{file_name}: open's cached parse must name compile_program's entry module"
            );

            store.update(&uri, text.to_string(), 2).expect("opened");
            let updated = store.get(&uri).expect("updated").parsed_module().path.clone();
            assert_eq!(
                updated, expected,
                "{file_name}: update's cached parse must name compile_program's entry module"
            );
        }
    }

    // --- γ₂ #9326: the per-version analysis memo ---

    /// Two `analysis()` calls on one document version return the SAME `Arc`,
    /// and the document was compiled once: the memo is per version, like the
    /// parse cache. The text carries a nonce comment so the census, keyed by
    /// the text, counts only this test's compiles.
    #[test]
    fn analysis_memo_compiles_once_per_version() {
        let mut store = DocumentStore::new();
        let uri = test_uri("analysis-memo");
        let text = "// census nonce: analysis_memo_compiles_once_per_version\n\
                    structure A {\n    param x: Length = 1mm\n}\n";
        store.open(uri.clone(), text.to_string(), 1);
        let doc = store.get(&uri).expect("document should exist");

        let a = doc.analysis();
        let b = doc.analysis();

        assert!(
            Arc::ptr_eq(&a, &b),
            "a second analysis() on one version must return the memoised Arc"
        );
        assert_eq!(
            crate::analysis::census::compiles_of(text),
            1,
            "one document version compiles once"
        );
    }

    /// A version bump replaces the whole `DocumentState`, so the new version's
    /// analysis is a different `Arc` that reflects the new text, as
    /// `update_invalidates_parse_cache` pins for the parse.
    #[test]
    fn update_invalidates_analysis_memo() {
        let mut store = DocumentStore::new();
        let uri = test_uri("analysis-invalidate");
        store.open(
            uri.clone(),
            "structure A {\n    param x: Length = 1mm\n}".to_string(),
            1,
        );
        let v1 = store.get(&uri).expect("document at v1").analysis();
        assert!(
            v1.compiled().templates.iter().all(|t| t.name != "B"),
            "v1 declares no B"
        );

        store
            .update(
                &uri,
                "structure A {\n    param x: Length = 1mm\n}\nstructure B {\n    param y: Length = 2mm\n}"
                    .to_string(),
                2,
            )
            .expect("opened");
        let v2 = store.get(&uri).expect("document at v2").analysis();

        assert!(
            !Arc::ptr_eq(&v1, &v2),
            "a version bump must invalidate the analysis memo"
        );
        assert!(
            v2.compiled().templates.iter().any(|t| t.name == "B"),
            "the new version's analysis must reflect the new text"
        );
    }

    /// The only source of `Pulley` for [`FEATURE_GATED_ENTRY`].
    const PULLEY_PARTS: &str =
        "module parts\npub structure def Pulley {\n    param d : Length = 10mm\n}\n";

    /// An entry whose `#cfg(feature = "pulleys")`-gated import is the only
    /// source of `Pulley`, referenced in type position: an unknown-type Error
    /// under the host default, none under `feature=pulleys`.
    const FEATURE_GATED_ENTRY: &str = "module main\n#cfg(feature = \"pulleys\")\nimport parts\n\nstructure def Rig {\n    param marker : Pulley\n}\n";

    /// Write [`PULLEY_PARTS`] as `parts.ri` and [`FEATURE_GATED_ENTRY`] as
    /// `main.ri` into a fresh tempdir. Return the guard that keeps the
    /// directory on disk, and the entry's URI.
    fn feature_gated_entry_on_disk() -> (reify_test_support::temp_dirs::TempDir, Url) {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-document-cfg-");
        std::fs::write(guard.path().join("parts.ri"), PULLEY_PARTS).expect("write parts.ri");
        let entry = guard.path().join("main.ri");
        std::fs::write(&entry, FEATURE_GATED_ENTRY).expect("write main.ri");
        let uri = Url::from_file_path(&entry).expect("file uri");
        (guard, uri)
    }

    /// The messages of `analysis`'s compile Errors that name `Pulley`.
    fn errors_naming_pulley(analysis: &Analysis) -> Vec<String> {
        analysis
            .compiled()
            .diagnostics
            .iter()
            .filter(|d| d.severity == reify_core::Severity::Error && d.message.contains("Pulley"))
            .map(|d| d.message.clone())
            .collect()
    }

    /// The memo compiles under the store's session cfg, and changing that cfg
    /// re-stamps every open document; setting the same cfg again is a no-op
    /// that keeps the warm memo.
    #[test]
    fn analysis_memo_compiles_under_the_session_cfg() {
        let (_guard, uri) = feature_gated_entry_on_disk();

        let mut store = DocumentStore::new();
        store.open(uri.clone(), FEATURE_GATED_ENTRY.to_string(), 1);
        let host_default = store.get(&uri).expect("opened").analysis();
        assert!(
            !errors_naming_pulley(&host_default).is_empty(),
            "under the host default the gated import is inert, so Pulley must be unknown"
        );

        let pulleys = CfgSet::from_args(["feature=pulleys"]).expect("valid cfg");
        assert!(
            store.set_session_cfg(pulleys.clone()),
            "a different cfg must re-stamp the open documents"
        );
        let selected = store.get(&uri).expect("still open").analysis();
        let errors = errors_naming_pulley(&selected);
        assert!(
            errors.is_empty(),
            "under feature=pulleys the import is live, expected no Pulley error, got {errors:?}"
        );

        assert!(
            !store.set_session_cfg(pulleys),
            "the same cfg again must not re-stamp anything"
        );
        let kept = store.get(&uri).expect("still open").analysis();
        assert!(
            Arc::ptr_eq(&selected, &kept),
            "an unchanged cfg must keep the document's warm analysis memo"
        );
    }

    /// `state_for` builds the state the store would hold for a text at a URI,
    /// stamped with the session cfg, without storing it: what the server
    /// diagnoses an unopened URI with (defect review:9326:76f8424fd8a5).
    #[test]
    fn state_for_stamps_the_session_cfg_without_storing() {
        let (_guard, uri) = feature_gated_entry_on_disk();

        let mut store = DocumentStore::new();
        assert!(
            store.set_session_cfg(CfgSet::from_args(["feature=pulleys"]).expect("valid cfg")),
            "precondition: feature=pulleys differs from the host default"
        );
        let state = store.state_for(uri.clone(), FEATURE_GATED_ENTRY.to_string(), 1);
        let errors = errors_naming_pulley(&state.analysis());
        assert!(
            errors.is_empty(),
            "state_for must stamp the session cfg, under which the import is live; \
             expected no Pulley error, got {errors:?}"
        );
        assert!(
            store.get(&uri).is_none(),
            "state_for must not store the state it builds"
        );
    }

    /// `peek_analysis` observes the memo without filling it.
    #[test]
    fn peek_analysis_observes_the_memo_without_filling_it() {
        let mut store = DocumentStore::new();
        let uri = test_uri("analysis-peek");
        store.open(
            uri.clone(),
            "structure A {\n    param x: Length = 1mm\n}".to_string(),
            1,
        );
        let doc = store.get(&uri).expect("document should exist");

        assert!(
            doc.peek_analysis().is_none(),
            "a fresh document's memo is cold"
        );
        let analysis = doc.analysis();
        let peeked = doc.peek_analysis().expect("analysis() fills the memo");
        assert!(Arc::ptr_eq(&analysis, &peeked));
    }
}
