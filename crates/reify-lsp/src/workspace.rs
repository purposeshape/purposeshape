//! How the cross-file LSP requests see the workspace's files: the roots its
//! imports resolve from, fixed once at `initialize`, the open buffers whose
//! text wins over the disk copies, and the session cfg that decides which
//! imports are followed at all.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::{ModuleResolver, dev_stdlib_root, is_std_import_path};
use tower_lsp::lsp_types::Url;

/// The directories a workspace's import paths are navigated to: user modules
/// under `root`, `std.*` sources under `stdlib_root`. They serve navigation
/// only; a compile takes `std.*` from the embedded stdlib.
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

    /// The file `import_path` names: a `std.*` path's remainder under
    /// `stdlib_root`, any other path under `root`. `None` for a bare `std`,
    /// which names no module, and for a path that resolves to no file.
    pub(crate) fn locate(&self, import_path: &str) -> Option<PathBuf> {
        let (base, module_path) = if is_std_import_path(import_path) {
            (&self.stdlib_root, import_path.split_once('.')?.1)
        } else {
            (&self.root, import_path)
        };
        ModuleResolver::new(base)
            .resolve_import_path(module_path)
            .ok()
    }
}

/// Wrap `locate`, which maps an import path to its target's URL and text, so
/// an import `cfg` gates off resolves to nothing, as the compiler's module DAG
/// never follows it. The gate is
/// [`reify_compiler::cfg::import_cfg_satisfied`], the predicate the DAG uses.
pub(crate) fn cfg_gated_import_resolver<'a>(
    cfg: &'a CfgSet,
    locate: impl Fn(&str) -> Option<(Url, String)> + 'a,
) -> impl Fn(&reify_ast::ImportDecl) -> Option<(Url, String)> + 'a {
    move |import: &reify_ast::ImportDecl| {
        if !reify_compiler::cfg::import_cfg_satisfied(import, cfg) {
            return None;
        }
        locate(&import.path)
    }
}

/// The workspace as one cross-file request sees it: its roots, the text of
/// every open buffer and the session cfg. Taken under one `ServerState` read
/// lock, so the three describe one instant.
pub(crate) struct WorkspaceSnapshot {
    roots: WorkspaceRoots,
    open_docs: HashMap<PathBuf, String>,
    cfg: CfgSet,
}

impl WorkspaceSnapshot {
    pub(crate) fn new(
        roots: WorkspaceRoots,
        open_docs: HashMap<PathBuf, String>,
        cfg: CfgSet,
    ) -> Self {
        Self {
            roots,
            open_docs,
            cfg,
        }
    }

    /// Map an import to the target's URL and text, reading an open buffer over
    /// its disk copy so unsaved edits are seen. `None` when the session cfg
    /// gates the import off ([`cfg_gated_import_resolver`]) or its path
    /// resolves to no readable file.
    pub(crate) fn import_resolver(
        &self,
    ) -> impl Fn(&reify_ast::ImportDecl) -> Option<(Url, String)> + '_ {
        cfg_gated_import_resolver(&self.cfg, |import_path| self.locate_and_read(import_path))
    }

    /// The file `import_path` names, as its URL and text: the open buffer when
    /// there is one, else the disk copy.
    fn locate_and_read(&self, import_path: &str) -> Option<(Url, String)> {
        let path = self.roots.locate(import_path)?;
        let source = self
            .open_docs
            .get(&path)
            .cloned()
            .or_else(|| std::fs::read_to_string(&path).ok())?;
        let target_uri = Url::from_file_path(&path).ok()?;
        Some((target_uri, source))
    }

    /// Every document of the workspace, each importer included whether open
    /// or only on disk; see [`build_workspace_docs`].
    ///
    /// **Per-request cost:** the disk walk performs O(files) syscalls and
    /// reads every `*.ri` file under the root on every call, so rename /
    /// references latency scales linearly with project size and the reads are
    /// discarded after each request. A persistent incremental index (keyed by
    /// mtime / dir-generation) is the documented follow-up optimisation.
    pub(crate) fn documents(&self) -> Vec<(Url, String)> {
        build_workspace_docs(&self.roots.root, &self.open_docs)
    }
}

/// Walk `root` recursively for `*.ri` files and merge with the open-buffer
/// snapshot so every importer — whether currently open or only on disk — feeds
/// the cross-file collectors.
///
/// Resolution order per file:
/// 1. If the file's `PathBuf` is a key in `open`, the **in-memory text** wins.
/// 2. Otherwise the file is **read from disk**; unreadable files are skipped.
///
/// Directory pruning: `target`, `.git`, `node_modules`, and any name beginning
/// with `.` are not descended.  Symlinks are never followed.
///
/// Files in `open` but **not** under `root` (e.g. a buffer from a different
/// project that happens to be open) are appended at the end so the cross-file
/// collectors still see them.
fn build_workspace_docs(root: &Path, open: &HashMap<PathBuf, String>) -> Vec<(Url, String)> {
    let mut docs: Vec<(Url, String)> = Vec::new();
    // Track canonical paths we emitted to avoid double-including open files.
    let mut covered: HashSet<PathBuf> = HashSet::new();
    collect_ri_files(root, &mut docs, &mut covered, open);
    // Append open buffers that are not under root (cross-root imports).
    for (path, text) in open {
        if !covered.contains(path.as_path())
            && let Ok(url) = Url::from_file_path(path)
        {
            docs.push((url, text.clone()));
        }
    }
    docs
}

/// Recursively collect `*.ri` files from `dir` into `docs`.
///
/// See [`build_workspace_docs`] for the full contract.
fn collect_ri_files(
    dir: &Path,
    docs: &mut Vec<(Url, String)>,
    covered: &mut HashSet<PathBuf>,
    open: &HashMap<PathBuf, String>,
) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return, // unreadable dir — silently skip
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Use entry.file_type() (NOT metadata) so symlinks are detected without
        // following them — the check below skips them unconditionally.
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        // Never follow symlinks.
        if file_type.is_symlink() {
            continue;
        }
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        // Skip hidden entries (names starting with '.').
        if file_name.starts_with('.') {
            continue;
        }
        if file_type.is_dir() {
            // Skip well-known build / VCS / package-manager directories.
            if matches!(file_name.as_str(), "target" | "node_modules") {
                continue;
            }
            collect_ri_files(&path, docs, covered, open);
        } else if file_type.is_file() && path.extension().and_then(|e| e.to_str()) == Some("ri") {
            // Open override wins over disk; unreadable disk files are skipped.
            let text = if let Some(t) = open.get(&path) {
                t.clone()
            } else {
                match std::fs::read_to_string(&path) {
                    Ok(s) => s,
                    Err(_) => continue,
                }
            };
            if let Ok(url) = Url::from_file_path(&path) {
                covered.insert(path);
                docs.push((url, text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
            CfgSet::host_default(),
        );
        let resolve_import = snapshot.import_resolver();
        let resolve = |path: &str| {
            let source = format!("import {path}\n");
            let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("main"));
            let Some(reify_ast::Declaration::Import(import)) = parsed.declarations.first() else {
                panic!("`{source}` must parse to one import");
            };
            resolve_import(import)
        };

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

    #[test]
    fn import_resolver_resolves_only_imports_the_snapshot_cfg_keeps() {
        use crate::multi_file_fixtures::{
            CFG_GATED_PAIR_ENTRY, PARTS_A_PULLEY, PARTS_B_PULLEY, feature_b_cfg,
        };
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-ws-cfg-");
        let dir = guard.path().to_path_buf();
        std::fs::write(dir.join("parts_a.ri"), PARTS_A_PULLEY).unwrap();
        std::fs::write(dir.join("parts_b.ri"), PARTS_B_PULLEY).unwrap();

        let snapshot = WorkspaceSnapshot::new(
            WorkspaceRoots::resolve(dir.clone(), None),
            HashMap::new(),
            feature_b_cfg(),
        );
        let resolve = snapshot.import_resolver();
        let parsed =
            reify_syntax::parse(CFG_GATED_PAIR_ENTRY, reify_core::ModulePath::single("main"));
        let resolved: Vec<(String, Option<(Url, String)>)> = parsed
            .declarations
            .iter()
            .filter_map(|decl| {
                let reify_ast::Declaration::Import(import) = decl else {
                    return None;
                };
                Some((import.path.clone(), resolve(import)))
            })
            .collect();

        assert_eq!(
            resolved,
            vec![
                ("parts_a".to_string(), None),
                (
                    "parts_b".to_string(),
                    Some((
                        Url::from_file_path(dir.join("parts_b.ri")).unwrap(),
                        PARTS_B_PULLEY.to_string()
                    ))
                ),
            ],
            "under feature=b the feature-a import resolves to nothing and the feature-b \
             import to parts_b.ri"
        );
    }

    #[test]
    fn locate_finds_std_under_the_stdlib_root_and_never_in_the_workspace() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-ws-locate-");
        let root = guard.path().join("root");
        let custom_std = guard.path().join("custom-std");
        std::fs::create_dir_all(root.join("std")).unwrap();
        std::fs::create_dir_all(&custom_std).unwrap();
        std::fs::write(root.join("parts.ri"), "parts").unwrap();
        std::fs::write(root.join("std").join("units.ri"), "workspace std units").unwrap();
        std::fs::write(custom_std.join("mymod.ri"), "std mymod").unwrap();
        std::fs::write(custom_std.join("mod.ri"), "std root").unwrap();

        let roots = WorkspaceRoots::resolve(root.clone(), Some(custom_std.clone()));

        assert_eq!(roots.locate("std.mymod"), Some(custom_std.join("mymod.ri")));
        assert_eq!(roots.locate("parts"), Some(root.join("parts.ri")));
        assert_eq!(
            roots.locate("std.units"),
            None,
            "a std path never lands in the workspace"
        );
        assert_eq!(roots.locate("std"), None, "a bare std names no module");
    }

    /// `documents()` walks the workspace root recursively, collects only *.ri
    /// files, skips ignored directories, and serves a path present in the open
    /// buffers with its in-memory text instead of its on-disk content.
    #[test]
    fn documents_walks_ri_files_and_applies_open_override() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-bwd-");
        let tmp = guard.path().to_path_buf();

        // Two .ri files at root level.
        std::fs::write(tmp.join("a.ri"), "file_a_on_disk").unwrap();
        std::fs::write(tmp.join("b.ri"), "file_b_on_disk").unwrap();
        // One .ri file in a nested subdir — must be discovered recursively.
        let sub = tmp.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("c.ri"), "file_c_on_disk").unwrap();
        // A non-.ri file — must be excluded.
        std::fs::write(tmp.join("d.txt"), "not_ri").unwrap();
        // A *.ri file inside an ignored dir (target/) — must be excluded.
        let ignored = tmp.join("target");
        std::fs::create_dir_all(&ignored).unwrap();
        std::fs::write(ignored.join("e.ri"), "should_be_ignored").unwrap();

        // `open` override: a.ri uses in-memory text (simulates an open editor buffer).
        let a_path = tmp.join("a.ri");
        let mut open: HashMap<PathBuf, String> = HashMap::new();
        open.insert(a_path.clone(), "file_a_open".to_string());

        let docs = WorkspaceSnapshot::new(
            WorkspaceRoots::resolve(tmp.clone(), None),
            open,
            CfgSet::host_default(),
        )
        .documents();

        // Collect the (path-suffix, content) pairs for easy assertions.
        let collected: Vec<(String, String)> = docs
            .iter()
            .map(|(url, content)| (url.path().to_string(), content.clone()))
            .collect();

        // Every .ri file (outside ignored dirs) must be present.
        let has = |suffix: &str| collected.iter().any(|(p, _)| p.ends_with(suffix));
        assert!(has("a.ri"), "a.ri must be in docs, got {collected:?}");
        assert!(has("b.ri"), "b.ri must be in docs, got {collected:?}");
        assert!(has("c.ri"), "sub/c.ri must be in docs, got {collected:?}");

        // Non-.ri file excluded.
        assert!(
            !has("d.txt"),
            "d.txt must NOT be in docs, got {collected:?}"
        );
        // .ri inside target/ excluded.
        assert!(
            !has("e.ri"),
            "target/e.ri must NOT be in docs, got {collected:?}"
        );

        // Exactly three docs expected.
        assert_eq!(
            docs.len(),
            3,
            "expected 3 docs (a.ri, b.ri, sub/c.ri), got {} docs: {collected:?}",
            docs.len()
        );

        // Open override: a.ri must serve the in-memory text, NOT the disk content.
        let a_content = collected
            .iter()
            .find(|(p, _)| p.ends_with("a.ri"))
            .map(|(_, c)| c.as_str())
            .unwrap_or("NOT FOUND");
        assert_eq!(
            a_content, "file_a_open",
            "open override for a.ri must be returned instead of disk content"
        );

        // b.ri must serve the on-disk text (not in the open map).
        let b_content = collected
            .iter()
            .find(|(p, _)| p.ends_with("b.ri"))
            .map(|(_, c)| c.as_str())
            .unwrap_or("NOT FOUND");
        assert_eq!(
            b_content, "file_b_on_disk",
            "b.ri (not in open map) must serve on-disk content"
        );
    }

    #[test]
    fn documents_lists_each_open_buffer_once_wherever_it_lives_and_follows_no_symlink() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-ws-docs-");
        let root = guard.path().join("root");
        let outside = guard.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("a.ri"), "disk a").unwrap();
        std::fs::write(outside.join("real.ri"), "disk real").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("real.ri"), root.join("link.ri")).unwrap();
            std::os::unix::fs::symlink(&outside, root.join("linked_dir")).unwrap();
        }
        let open = HashMap::from([
            (root.join("a.ri"), "buffer a".to_string()),
            (outside.join("elsewhere.ri"), "buffer elsewhere".to_string()),
        ]);

        let mut docs = WorkspaceSnapshot::new(
            WorkspaceRoots::resolve(root.clone(), None),
            open,
            CfgSet::host_default(),
        )
        .documents();
        docs.sort();

        let mut expected = vec![
            (
                Url::from_file_path(root.join("a.ri")).unwrap(),
                "buffer a".to_string(),
            ),
            (
                Url::from_file_path(outside.join("elsewhere.ri")).unwrap(),
                "buffer elsewhere".to_string(),
            ),
        ];
        expected.sort();
        assert_eq!(docs, expected);
    }
}
