//! Module DAG: dependency graph construction, cycle detection, and topological ordering.
//!
//! Provides `ModuleResolver` for mapping user import paths to filesystem paths,
//! and `ModuleDag` for building and traversing the module dependency graph,
//! which takes every `std.*` module from the embedded stdlib.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use indexmap::{IndexMap, IndexSet};

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, ModulePath, ModulePathParseError};

use crate::cfg::{CfgSet, import_cfg_satisfied};
use crate::compile_builder::module_env::ModuleEnvs;
use crate::compile_builder::pre_pass::{ExpectedPathOrigin, attach_module_path_diag};
use crate::module_dir::ModuleDir;
use crate::re_exports::ReExports;
use crate::types::CompiledModule;

/// Maps a non-std dotted path to `<root>/<segments>.ri`, or failing that to
/// `<root>/<segments>/mod.ri`; refuses std-rooted paths (`std`, `std.*`).
///
/// A compile roots it at the project and feeds it user imports; std modules
/// come from the embedded stdlib, never the filesystem (stdlib-namespace
/// NS-M1). A tool that shows stdlib source roots one at [`dev_stdlib_root`]
/// and feeds it a std path's remainder.
pub struct ModuleResolver {
    /// The directory dotted paths resolve under.
    pub root: PathBuf,
}

/// The directory holding the stdlib's `.ri` sources in a reify checkout
/// rooted at `workspace_root`: the sources the embedded stdlib is built from.
/// A tool that shows stdlib source roots a [`ModuleResolver`] here; no compile
/// reads it.
pub fn dev_stdlib_root(workspace_root: &Path) -> PathBuf {
    workspace_root.join("crates/reify-compiler/stdlib")
}

impl ModuleResolver {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolve a non-std dotted path to its file under `root`.
    ///
    /// Returns the resolved `PathBuf` or an error diagnostic.
    pub fn resolve_import_path(&self, import_path: &str) -> Result<PathBuf, Diagnostic> {
        if is_std_import_path(import_path) {
            return Err(Diagnostic::error(format!(
                "'{import_path}' is a std module path: std.* modules come from the embedded \
                 stdlib, never the filesystem"
            ))); // pdiag:allow — never surfaced: compile routes std.* to follow_std first
        }
        let candidates = self.candidate_files(import_path);
        if let Some(found) = candidates.iter().find(|file| file.exists()) {
            return Ok(found.clone());
        }

        let [ri_path, mod_path] = candidates;
        Err(Diagnostic::error(format!(
            "module '{}' not found: tried '{}' and '{}'",
            import_path,
            ri_path.display(),
            mod_path.display()
        )))
    }

    /// The files the non-std `import_path` may name, in the order they are
    /// looked for: `<path>.ri`, then the directory module `<path>/mod.ri`.
    fn candidate_files(&self, import_path: &str) -> [PathBuf; 2] {
        let mut fs_path = self.root.clone();
        fs_path.extend(import_path.split('.'));
        [fs_path.with_extension("ri"), fs_path.join("mod.ri")]
    }
}

/// Which compile entry a [`ModuleDag`] serves, and the unit regime that comes
/// with it.
///
/// In both regimes every cfg-satisfied import is followed, a unit sees
/// builtins plus its import tier, nothing else (stdlib-namespace NS-V1), and a
/// `std.*` path is followed from the embedded stdlib (NS-M1).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum DagRegime {
    /// Units parse bare, no NS-V2 fix-its are attached, and each embedded
    /// std module followed is copied into [`ModuleDag::modules`], which the
    /// callers read. Used by `compile_project*`.
    Project,
    /// Units parse with the stdlib enum names seeded, each file-backed unit
    /// carries its NS-V2 fix-its, and each embedded std module followed is
    /// borrowed into [`ModuleDag::embedded_std`]. Used by
    /// [`crate::program::compile_program`].
    Program,
}

impl DagRegime {
    fn parse(self, source: &str, module_path: reify_core::ModulePath) -> reify_ast::ParsedModule {
        match self {
            Self::Project => reify_syntax::parse(source, module_path),
            Self::Program => crate::parse_with_stdlib(source, module_path),
        }
    }

    /// Compile one unit against its import tier. Import units always use the
    /// compile-time stub checker; only a program's entry receives a real one.
    /// Relative imported-field paths resolve against `module_dir`, the unit's
    /// own file directory.
    fn compile_unit(
        self,
        parsed: &reify_ast::ParsedModule,
        imports: &[&CompiledModule],
        cfg: &CfgSet,
        module_dir: Option<&ModuleDir>,
        envs: &ModuleEnvs<'_>,
    ) -> CompiledModule {
        let mut compiled = crate::compile_with_prelude_refs(parsed, imports, module_dir, envs);
        if self == Self::Program {
            let fixits = crate::import_headers::std_import_fixits(parsed, &compiled, imports, cfg);
            compiled.diagnostics.extend(fixits);
        }
        compiled
    }
}

/// The source text a user module was compiled from, keyed by its dotted
/// module path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleSource {
    /// Dotted module path (`a.b`), the same key `ModuleDag::modules` uses.
    pub module_key: String,
    /// The file the source was read from (or, for a program entry, the path
    /// the caller named it by).
    pub path: PathBuf,
    /// The exact text that was compiled.
    pub source: String,
}

/// The module dependency DAG.
///
/// Tracks compiled modules, detects cycles, and provides topological ordering.
pub struct ModuleDag {
    /// Compiled modules keyed by canonical path: every module compiled from
    /// a file, and, in the [`DagRegime::Project`] regime, a copy of every
    /// embedded stdlib module followed.
    pub modules: HashMap<String, CompiledModule>,
    /// The embedded stdlib modules a [`DagRegime::Program`] DAG has followed,
    /// borrowed, keyed like `modules`.
    embedded_std: HashMap<String, &'static CompiledModule>,
    /// Post-order traversal (leaves first) — topological sort.
    pub topo_order: Vec<String>,
    /// Modules currently being compiled, each with the file it is compiled
    /// from. Insertion order is DFS traversal order, so the cycle error shows
    /// the actual import chain, and the last entry is the module whose import
    /// is being followed.
    in_progress: IndexMap<String, PathBuf>,
    /// Active compile-time configuration for evaluating `#cfg(...)` predicates.
    /// `CfgSet::default()` means no cfg constraints — all imports are followed.
    cfg: CfgSet,
    /// Source of every module compiled from a file, keyed like `modules`.
    /// Embedded-stdlib modules have no entry.
    sources: HashMap<String, ModuleSource>,
    /// Every file looked for to resolve a user import, in the order first
    /// looked for, whether or not the module then compiled.
    pub(crate) import_files: IndexSet<PathBuf>,
    /// The compile entry this DAG serves, and its unit regime.
    regime: DagRegime,
    /// Each module's re-export edges (resolution-unification D-7), keyed like
    /// `modules`. For a file-compiled module, the `pub import` targets its
    /// walk followed (a cfg-gated-out import is never an edge); for an
    /// embedded stdlib module, every `pub import` it was built with.
    re_exports: ReExports,
}

/// Build an "invalid module path" [`Diagnostic`] vec.
///
/// Returns a singleton `Vec<Diagnostic>` so call sites can use it directly with
/// `.map_err(|e| diag_invalid_path(path, e))?` where the outer `Result`
/// error type is `Vec<Diagnostic>`.
///
/// The context phrase `"resolving import"` is inlined because both current call
/// sites use that identical literal (YAGNI: if a future call site needs different
/// wording, re-introduce the `context_phrase: &str` parameter then).
fn diag_invalid_path(path: &str, e: ModulePathParseError) -> Vec<Diagnostic> {
    vec![Diagnostic::error(format!(
        "invalid module path while resolving import '{}': {}",
        path, e
    ))]
}

impl Default for ModuleDag {
    fn default() -> Self {
        Self::new()
    }
}

impl ModuleDag {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
            embedded_std: HashMap::new(),
            topo_order: Vec::new(),
            in_progress: IndexMap::new(),
            cfg: CfgSet::default(),
            sources: HashMap::new(),
            import_files: IndexSet::new(),
            regime: DagRegime::Project,
            re_exports: ReExports::default(),
        }
    }

    /// The source a successfully compiled, file-backed module was compiled
    /// from. `None` for embedded-stdlib modules and for unknown keys.
    pub fn source(&self, module_key: &str) -> Option<&ModuleSource> {
        self.sources.get(module_key)
    }

    /// The module `module_key` this DAG holds, compiled from a file or
    /// embedded.
    pub(crate) fn module(&self, module_key: &str) -> Option<&CompiledModule> {
        self.modules
            .get(module_key)
            .or_else(|| self.embedded_std.get(module_key).copied())
    }

    /// Every module this DAG holds, compiled from a file or embedded std and
    /// followed, read-only: the backing of a module-environment provider
    /// (`ModuleEnvs::of_graph`).
    pub(crate) fn held_modules(&self) -> impl Iterator<Item = &CompiledModule> {
        self.modules
            .values()
            .chain(self.embedded_std.values().copied())
    }

    /// Remove the module `module_key` from this DAG, copying it out if it is
    /// a borrowed embedded one.
    pub(crate) fn remove_module(&mut self, module_key: &str) -> Option<CompiledModule> {
        self.modules
            .remove(module_key)
            .or_else(|| self.embedded_std.remove(module_key).cloned())
    }

    /// Move every module this DAG holds out of it, keyed by its path: each
    /// compiled from a file and each embedded std module followed (copied, as
    /// it is borrowed), whether reached directly, re-exported or only through
    /// another module's private import. The DAG holds none afterwards.
    pub(crate) fn take_modules(&mut self) -> BTreeMap<ModulePath, CompiledModule> {
        let keys = self.topo_order.clone();
        keys.iter()
            .filter_map(|key| self.remove_module(key))
            .map(|module| (module.path.clone(), module))
            .collect()
    }

    fn holds(&self, module_key: &str) -> bool {
        self.modules.contains_key(module_key) || self.embedded_std.contains_key(module_key)
    }

    /// Construct a `ModuleDag` with an active `CfgSet` for `#cfg(...)` gating.
    ///
    /// Imports whose predicates are unsatisfied against `cfg` are skipped (not
    /// recursed into, not added to the DAG, not included in any prelude).
    // G-allow: same-file caller only; audit counts cross-file refs
    pub fn with_cfg(cfg: CfgSet) -> Self {
        Self { cfg, ..Self::new() }
    }

    /// Construct a `ModuleDag` under `cfg` for a program compile (see
    /// [`DagRegime::Program`]).
    pub(crate) fn for_program(cfg: CfgSet) -> Self {
        Self {
            cfg,
            regime: DagRegime::Program,
            ..Self::new()
        }
    }

    /// `true` iff this DAG follows `import`: its `#cfg(...)` predicates hold.
    /// The one import gate, shared by the in-walk loop and by a program
    /// entry's direct imports.
    pub(crate) fn follows_import(&self, import: &reify_ast::ImportDecl) -> bool {
        import_cfg_satisfied(import, &self.cfg)
    }

    /// Follow the stdlib import `module_path` without the filesystem: a bare
    /// `std` is refused with a coded [`DiagnosticCode::BareStdImport`] Error,
    /// and a `std.*` path is inserted from the embedded stdlib with its
    /// declared-import closure, or refused with a coded
    /// [`DiagnosticCode::UnknownStdModule`] Error when it has no such module.
    /// Needs no resolver, so a compile with no file can call it.
    pub(crate) fn follow_std(&mut self, module_path: &str) -> Result<(), Vec<Diagnostic>> {
        if module_path == crate::name_env::STDLIB_ROOT_SEGMENT {
            return Err(vec![bare_std_import_diag(self.in_progress.last())]);
        }
        if self.insert_embedded_std(module_path)? {
            Ok(())
        } else {
            Err(vec![unknown_std_module_diag(module_path)])
        }
    }

    /// Insert the embedded stdlib module `module_path` and its declared-import
    /// closure, each module not already present. `false` when the embedded
    /// stdlib has no such module.
    fn insert_embedded_std(&mut self, module_path: &str) -> Result<bool, Vec<Diagnostic>> {
        let target =
            ModulePath::from_dotted(module_path).map_err(|e| diag_invalid_path(module_path, e))?;
        let Some(module) = crate::stdlib_loader::embedded_module(&target) else {
            return Ok(false);
        };
        self.insert_embedded_closure(module);
        Ok(true)
    }

    /// Insert the embedded `module` after its declared imports, depth first,
    /// each module once: the walk a file-compiled module's imports get. The
    /// stdlib build rejects import cycles, so no in-progress set is needed,
    /// and post-order puts every re-export target before its re-exporter.
    ///
    /// Each module records its re-export edges as it was built: every `pub
    /// import`, with no `#cfg` filter, because the stdlib build compiles a
    /// module against all its declared imports.
    fn insert_embedded_closure(&mut self, module: &'static CompiledModule) {
        let dotted = module.path.to_dotted();
        if self.holds(&dotted) {
            return;
        }
        for import in &module.imports {
            let imported = ModulePath::from_dotted(&import.path)
                .ok()
                .and_then(|path| crate::stdlib_loader::embedded_module(&path))
                .unwrap_or_else(|| {
                    panic!(
                        "invariant: the stdlib build admits only imports of stdlib modules \
                         (stdlib_topo), but embedded '{dotted}' imports '{}'",
                        import.path
                    )
                });
            self.insert_embedded_closure(imported);
        }
        self.re_exports.record_compiled(module);
        self.topo_order.push(dotted.clone());
        match self.regime {
            DagRegime::Project => {
                self.modules.insert(dotted, module.clone());
            }
            DagRegime::Program => {
                self.embedded_std.insert(dotted, module);
            }
        }
    }

    /// The import tier of a unit whose followed direct imports are `direct`,
    /// in precedence order (resolution-unification D-6, D-7): each direct
    /// import, followed depth-first by every module it re-exports along
    /// followed `pub import` edges, each module once, at its first position.
    /// A direct import that failed to compile is still listed, with no
    /// edges, unless its path is not a module path, which names no module.
    pub(crate) fn visible_imports(&self, direct: &[&str]) -> Vec<String> {
        let mut tier = IndexSet::new();
        for path in direct
            .iter()
            .filter_map(|path| ModulePath::from_dotted(path).ok())
        {
            self.re_exports.extend_closure(&path, &mut tier);
        }
        tier.iter().map(ModulePath::to_dotted).collect()
    }

    /// Add to [`Self::import_files`] the files an import was looked for at:
    /// `candidates` up to the one it `resolved` to, or all of them when none
    /// exists.
    fn record_import_files(&mut self, candidates: [PathBuf; 2], resolved: Option<&PathBuf>) {
        for candidate in candidates {
            let found = resolved == Some(&candidate);
            self.import_files.insert(candidate);
            if found {
                break;
            }
        }
    }

    /// Compile a module and all its transitive dependencies.
    ///
    /// Performs DFS with cycle detection. Returns diagnostics on error.
    ///
    /// Imports with `#cfg(...)` predicates that are not satisfied by `self.cfg`
    /// are skipped entirely (not recursed into, not included in the prelude).
    /// A std-rooted path is followed from the embedded stdlib in both regimes,
    /// never from the filesystem: a bare `std` is a coded
    /// [`DiagnosticCode::BareStdImport`] Error, and a `std.*` path the
    /// embedded stdlib has no module for is a coded
    /// [`DiagnosticCode::UnknownStdModule`] Error.
    ///
    /// **One-shot-on-error semantics:**
    ///
    /// When `compile_module` returns `Err`, the `ModuleDag` is left in a partially-
    /// populated state: any modules compiled *before* the error remain in
    /// `self.modules` and `self.topo_order`. Callers should treat a `ModuleDag`
    /// that has ever returned `Err` as one-shot — discard it and construct a fresh
    /// `ModuleDag::new()` for subsequent attempts rather than retrying on the same
    /// instance.
    pub fn compile_module(
        &mut self,
        module_path: &str,
        resolver: &ModuleResolver,
    ) -> Result<(), Vec<Diagnostic>> {
        // Already compiled — skip
        if self.holds(module_path) {
            return Ok(());
        }

        // Cycle detection
        if let Some(cycle_start) = self.in_progress.get_index_of(module_path) {
            // in_progress is ordered by DFS insertion, so slicing from cycle_start
            // gives only the cycle members, excluding any non-cycle ancestors.
            // Appending module_path at the end closes the cycle visually.
            let chain: Vec<&str> = self.in_progress[cycle_start..]
                .keys()
                .map(String::as_str)
                .collect();
            let mut arrow_chain = chain.join(" -> ");
            arrow_chain.push_str(" -> ");
            arrow_chain.push_str(module_path);
            return Err(vec![Diagnostic::error(format!(
                "circular dependency detected: {}",
                arrow_chain,
            ))]);
        }

        if is_std_import_path(module_path) {
            return self.follow_std(module_path);
        }

        let resolved = resolver.resolve_import_path(module_path);
        self.record_import_files(
            resolver.candidate_files(module_path),
            resolved.as_ref().ok(),
        );
        let fs_path = resolved.map_err(|e| vec![e])?;
        let module_dir = ModuleDir::of_file(&fs_path);

        // Read and parse
        let source = std::fs::read_to_string(&fs_path).map_err(|e| {
            vec![Diagnostic::error(format!(
                "failed to read module '{}' at '{}': {}",
                module_path,
                fs_path.display(),
                e,
            ))]
        })?;

        let module =
            ModulePath::from_dotted(module_path).map_err(|e| diag_invalid_path(module_path, e))?;
        let parsed = self.regime.parse(&source, module.clone());

        // One coded, file-attributed Error per parse error: the failure surfaces
        // on the importing entry, so it must name the file it came from.
        if !parsed.errors.is_empty() {
            return Err(parsed
                .render_errors(&source)
                .into_iter()
                .map(|located| {
                    Diagnostic::error(format!(
                        "parse error in imported module '{}' at {}:{}",
                        module_path,
                        fs_path.display(),
                        located
                    ))
                    .with_code(DiagnosticCode::ImportedModuleParseError)
                })
                .collect());
        }

        // Mark in-progress for cycle detection
        self.in_progress
            .insert(module_path.to_string(), fs_path.clone());

        // Use inner closure to guarantee in_progress cleanup on all exit paths
        let result = (|| -> Result<(CompiledModule, Vec<ModulePath>), Vec<Diagnostic>> {
            // Single pass: compile each import dependency and collect its path,
            // and the path of each `pub import` as a re-export edge.
            // Imports with unsatisfied `#cfg(...)` predicates are skipped entirely.
            let mut import_paths: Vec<String> = Vec::new();
            let mut pub_targets: Vec<ModulePath> = Vec::new();
            for decl in &parsed.declarations {
                if let reify_ast::Declaration::Import(import) = decl {
                    if !self.follows_import(import) {
                        continue;
                    }
                    self.compile_module(&import.path, resolver)?;
                    import_paths.push(import.path.clone());
                    if import.is_pub {
                        pub_targets.push(
                            ModulePath::from_dotted(&import.path)
                                .map_err(|e| diag_invalid_path(&import.path, e))?,
                        );
                    }
                }
            }

            // Block-scope the shared borrows of self.modules so they are
            // dropped before the later self.modules.insert call.
            let compiled = {
                let direct: Vec<&str> = import_paths.iter().map(String::as_str).collect();
                // Every visible module is a direct import or one it re-exports,
                // all compiled during the recursion above. Use .map().expect()
                // so a violation is loud in both debug and release builds.
                let preludes: Vec<&CompiledModule> = self
                    .visible_imports(&direct)
                    .iter()
                    .map(|p| {
                        self.module(p)
                            .expect("invariant: import compiled before prelude collection")
                    })
                    .collect();
                // The DAG as it stands holds the unit's transitive imports.
                let envs = ModuleEnvs::of_graph(self.held_modules());
                self.regime
                    .compile_unit(&parsed, &preludes, &self.cfg, module_dir.as_ref(), &envs)
            };
            Ok((compiled, pub_targets))
        })();

        // Always remove from in-progress, whether the inner block succeeded or failed.
        // shift_remove preserves insertion order of remaining elements, which matters
        // for the cycle error message in sibling-import scenarios.
        self.in_progress.shift_remove(module_path);

        // Propagate error after cleanup
        let (mut compiled, pub_targets) = result?;

        // Enforce module-path declaration (spec §7.1/§7.2, task γ). Std modules
        // are followed from the embedded stdlib above and never reach here;
        // the stdlib build checked their headers already.
        attach_module_path_diag(&mut compiled, &parsed, ExpectedPathOrigin::FileLocation);

        // Record in post-order (only on success)
        self.topo_order.push(module_path.to_string());
        self.modules.insert(module_path.to_string(), compiled);
        self.sources.insert(
            module_path.to_string(),
            ModuleSource {
                module_key: module_path.to_string(),
                path: fs_path,
                source,
            },
        );
        self.re_exports.record(module, pub_targets);

        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn diag_invalid_path_formats_message() {
        use reify_core::Severity;
        // Calls the 2-arg form; "resolving import" is now inlined into the format string.
        let diags = diag_invalid_path("some.path", ModulePathParseError::Empty);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, Severity::Error);
        assert_eq!(
            diags[0].message,
            "invalid module path while resolving import 'some.path': module path must not be empty",
        );
    }
}

/// Compile a project starting from an entry file.
///
/// Builds the full module DAG, detects cycles, and returns modules in
/// topological order (dependencies before dependents).
pub fn compile_project(
    entry_path: &Path,
    resolver: &ModuleResolver,
) -> Result<Vec<CompiledModule>, Vec<Diagnostic>> {
    // Read entry file from disk, then delegate to the public in-memory overload.
    let source = std::fs::read_to_string(entry_path).map_err(|e| {
        vec![Diagnostic::error(format!(
            "failed to read entry file '{}': {}",
            entry_path.display(),
            e,
        ))]
    })?;
    compile_project_with_entry_source(entry_path, &source, resolver)
}

/// Compile a project using a caller-supplied in-memory string for the entry
/// module's source instead of reading `entry_path` from disk.
///
/// This is designed for editor / IDE dirty-buffer compile flows where the
/// user's unsaved edits should be compiled without writing to disk first.
///
/// - **User imports resolve from disk** under `resolver.root`, and
///   `std.*` from the embedded stdlib, exactly as in `compile_project`.
/// - **Only the entry's source is supplied in-memory**; sibling modules are
///   read from the filesystem by the existing `ModuleResolver` machinery.
/// - **`entry_path` need not exist on disk.** Its `file_stem()` is used only
///   to derive the entry module's name (so the module gets the correct path in
///   the compiled output and in topological order).
///
/// Returns modules in topological order (dependencies before dependents), or
/// a non-empty `Vec<Diagnostic>` describing any parse / compile errors in the
/// supplied source or in any transitively imported module.
pub fn compile_project_with_entry_source(
    entry_path: &Path,
    entry_source: &str,
    resolver: &ModuleResolver,
) -> Result<Vec<CompiledModule>, Vec<Diagnostic>> {
    compile_project_with_entry_source_cfg(entry_path, entry_source, resolver, &CfgSet::default())
}

/// Compile a project using a caller-supplied in-memory string for the entry
/// module's source, with an active `CfgSet` for `#cfg(...)` import gating.
///
/// Imports whose `#cfg(...)` predicates are unsatisfied against `cfg` are
/// skipped entirely: not recursed into, not compiled, not included in the
/// entry prelude. An empty `CfgSet` (the default) is vacuously satisfied
/// for all imports, so behaviour is identical to `compile_project_with_entry_source`.
///
/// Returns modules in topological order (dependencies before dependents), or
/// a non-empty `Vec<Diagnostic>` on parse / compile error.
// G-allow: same-file caller only; audit counts cross-file refs
pub fn compile_project_with_entry_source_cfg(
    entry_path: &Path,
    entry_source: &str,
    resolver: &ModuleResolver,
    cfg: &CfgSet,
) -> Result<Vec<CompiledModule>, Vec<Diagnostic>> {
    let module_path = module_path_for_entry(entry_path);
    let entry_key = module_path.0.join(".");
    let parsed = reify_syntax::parse(entry_source, module_path);

    if !parsed.errors.is_empty() {
        return Err(parsed
            .errors
            .iter()
            .map(|e| {
                Diagnostic::error(e.message.clone())
                    .with_code(e.kind.diagnostic_code())
                    .with_label(DiagnosticLabel::new(e.span, "parse error"))
            })
            .collect());
    }

    let mut dag = ModuleDag::with_cfg(cfg.clone());

    // The entry's followed direct imports, through the DAG's one import gate,
    // shared by the compile loop and the prelude so they cannot drift.
    let direct: Vec<&str> = parsed
        .declarations
        .iter()
        .filter_map(|d| match d {
            reify_ast::Declaration::Import(import) if dag.follows_import(import) => {
                Some(import.path.as_str())
            }
            _ => None,
        })
        .collect();

    // Recursively compile the followed imports.
    for import_path in &direct {
        dag.compile_module(import_path, resolver)?;
    }

    // Collect the entry's import tier as prelude so its pub units (and other
    // exported definitions) are visible in the entry module.
    // Block-scope the preludes so the shared borrows of dag.modules are
    // dropped before the mutable borrow in dag.modules.insert below.
    let compiled_entry = {
        let preludes: Vec<&CompiledModule> = dag
            .visible_imports(&direct)
            .iter()
            .map(|path| {
                dag.modules
                    .get(path)
                    .expect("invariant: satisfied import compiled before entry prelude collection")
            })
            .collect();
        let envs = ModuleEnvs::of_graph(dag.held_modules());
        crate::compile_with_prelude_refs(
            &parsed,
            &preludes,
            ModuleDir::of_file(entry_path).as_ref(),
            &envs,
        )
    };
    // Enforce module-path declaration (spec §7.1/§7.2, task γ).
    // parsed.path == module_path_for_entry(entry_path) by construction (D-6).
    // Entry source is always a user module, so no stdlib exclusion needed.
    let mut compiled_entry = compiled_entry;
    attach_module_path_diag(
        &mut compiled_entry,
        &parsed,
        ExpectedPathOrigin::FileLocation,
    );
    dag.topo_order.push(entry_key.clone());
    dag.modules.insert(entry_key, compiled_entry);

    // Return modules in topological order
    let modules: Vec<CompiledModule> = dag
        .topo_order
        .iter()
        .filter_map(|key| dag.modules.remove(key))
        .collect();

    Ok(modules)
}

/// The module path a program entry file compiles as: its file stem, or `main`
/// when the path has no UTF-8 stem.
pub fn module_path_for_entry(entry_path: &Path) -> ModulePath {
    ModulePath::single(
        entry_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("main"),
    )
}

/// `true` iff `path` addresses the standard library (`std` or `std.*`), which
/// resolves through the stdlib rather than the resolver's project root.
pub fn is_std_import_path(path: &str) -> bool {
    path.split('.').next() == Some(crate::name_env::STDLIB_ROOT_SEGMENT)
}

/// The Error for a bare `import std` (stdlib-namespace §10 Q3), naming the
/// importing unit when one declares it; `None` when the program entry does.
fn bare_std_import_diag(importer: Option<(&String, &PathBuf)>) -> Diagnostic {
    let refusal = "bare `import std` is not allowed; write `import std.prelude` for the \
                   curated core, or import the `std.*` module that defines a name";
    let message = match importer {
        None => refusal.to_string(),
        Some((key, path)) => format!("in imported module '{key}' ({}): {refusal}", path.display()),
    };
    Diagnostic::error(message)
        .with_code(DiagnosticCode::BareStdImport)
        .with_candidates(["std.prelude"])
}

/// The Error for a `std.*` path the embedded stdlib has no module for. An
/// embedded-only resolution reads no file, so it names only the dotted path.
fn unknown_std_module_diag(module_path: &str) -> Diagnostic {
    Diagnostic::error(format!(
        "unknown std module '{module_path}': the standard library has no module at that path"
    ))
    .with_code(DiagnosticCode::UnknownStdModule)
}
