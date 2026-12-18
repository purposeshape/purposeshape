use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use reify_compiler::cfg::CfgSet;
use reify_compiler::program;
use reify_compiler::{CompiledModule, CompiledTypeAlias, CompiledUnit, EntityKind, ValueCellKind};
use reify_constraints::SimpleConstraintChecker;
use reify_eval::{CheckResult, UnrepresentableCell};
use reify_ast::ParsedModule;
use reify_core::{Type, ValueCellId};
use reify_ir::Value;
use tower_lsp::lsp_types::Url;

use crate::decl_oracle::innermost_member_scope_at;
use crate::document_parse::{document_module_path, parse_document};

/// A compiled document and its eval-cache key.
mod compiled_document;

pub(crate) use compiled_document::CompiledDocument;

/// Whether an engine built by [`new_engine`] records why a cell is undef.
///
/// Decided once, at construction, so no caller toggles capture on an engine
/// it shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineMode {
    /// Undef-cause capture on: the engine behind a view's
    /// [`AnalysisContext::undef_cause_line`]. Capture is additive (PRD A1
    /// transparency): values, determinacy and constraint outcomes are
    /// identical whether or not it is on.
    Traced,
    /// Undef-cause capture off: the diagnostics pass's incremental engine,
    /// which never traces and so pays nothing for it.
    Untraced,
}

/// A new engine for the LSP: solver-free, the real `SimpleConstraintChecker`
/// at eval time, no geometry kernel and no compute trampoline (the posture
/// `crate::diagnostics::compute_document_diagnostics` documents), with
/// undef-cause capture as `mode` says.
///
/// The one place reify-lsp builds an engine.
pub(crate) fn new_engine(mode: EngineMode) -> reify_eval::Engine {
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        None,
    );
    engine.set_capture_undef_causes(mode == EngineMode::Traced);
    engine
}

/// One document as [`analyse`] reads it: its text, its parse, the file it
/// lives in (none for an `untitled:` buffer) and the cfg it compiles under.
///
/// The entry path is derived from the document's URI. [`DocumentInput::parse`]
/// parses the text here, so the text and the parse describe one document.
/// `with_parse`, this crate's door for a parse it already holds (the
/// per-version cache), takes the two separately: its caller vouches that the
/// parse is the text's, and only their module path is checked.
pub struct DocumentInput<'a> {
    text: &'a str,
    entry_path: Option<PathBuf>,
    parsed: Arc<ParsedModule>,
    cfg: &'a CfgSet,
}

impl<'a> DocumentInput<'a> {
    /// The document at `uri` whose text is `text`, parsed here.
    pub fn parse(text: &'a str, uri: &Url, cfg: &'a CfgSet) -> Self {
        Self::with_parse(text, uri, Arc::new(parse_document(text, uri)), cfg)
    }

    /// The document at `uri` whose text is `text` and whose parse is `parsed`,
    /// as a per-version parse cache hands it over.
    ///
    /// The caller vouches that `parsed` is the parse of `text`; a debug build
    /// checks only that it carries the document's module path.
    pub(crate) fn with_parse(
        text: &'a str,
        uri: &Url,
        parsed: Arc<ParsedModule>,
        cfg: &'a CfgSet,
    ) -> Self {
        // `parsed` and `text` must describe one document: the file route
        // compiles `text` while every lookup reads `parsed`. A parse under
        // another module path than the document's is the cheap tell that the
        // pair came from different places.
        debug_assert_eq!(
            parsed.path,
            document_module_path(uri),
            "DocumentInput: `parsed` must be the parse of the document at `uri`"
        );
        Self {
            text,
            entry_path: uri.to_file_path().ok(),
            parsed,
            cfg,
        }
    }
}

/// The compile of one document version, its eval-readiness verdict, and the
/// check built over it on first use.
///
/// Built by [`analyse`]; shared behind an `Arc` by every reader of one
/// document version (the per-version memo on
/// `crate::document::DocumentState`).
pub struct Analysis {
    parsed: Arc<ParsedModule>,
    compiled: CompiledDocument,
    /// `Some` when the graph carries a cell no engine may evaluate.
    skipped: Option<UnrepresentableCell>,
    mode: EngineMode,
    /// The check and the engine that ran it, built at most once, on the first
    /// view access, and never when `skipped` is `Some`.
    evaluation: OnceLock<Evaluation>,
    /// The census key of the document text, so the lazy check is counted
    /// against the document that was compiled.
    #[cfg(test)]
    census_key: reify_core::ContentHash,
}

/// A completed check and the engine that ran it.
struct Evaluation {
    check: CheckResult,
    /// Retained so that [`Analysis::trace_undef_causes`] can trace on demand
    /// without a second `eval` pass: `check` already ran `eval` and populated
    /// the snapshot and, in [`EngineMode::Traced`], the undef-cause side-map
    /// (PRD ζ design decision §3).
    ///
    /// Behind a `Mutex` because an `Engine` is `Send` but not `Sync`, and an
    /// `Analysis` is shared across request threads.
    engine: Mutex<reify_eval::Engine>,
}

/// Compile the document `input` once, and decide whether its graph may be
/// evaluated.
///
/// **The program compile.** A document backed by a file compiles through
/// [`program::compile_program`] from its text, with its imports resolved
/// from the file's directory, whether or not it imports anything: the
/// canonical compile `reify check` reports, so the diagnostics pass, hover
/// and completion all see imported templates, strict stdlib visibility
/// (NS-V1) and the module-header rule. That call parses the text again; its
/// entry path is `document_module_path`'s, so both parses describe one
/// module. A document with no file compiles through
/// [`program::compile_detached_entry`] over the parse, which follows its
/// `std.*` imports and no user import. These are reify-lsp's only two
/// compile-entry calls (`front-end-compile-entry-lsp` in
/// `tests/infra/test_tooling_front_end_ratchet.py`).
///
/// **Real constraint checker (task #6798, PRD `driver-contract-implementation.md`
/// leaf pi).** The compile uses the real `SimpleConstraintChecker`, not the
/// compile-time `CompileTimeIndeterminateChecker` stub, so every LSP surface
/// sees the same `auto:` candidate-feasibility verdicts the CLI does. Full
/// rationale: `crate::diagnostics::compute_document_diagnostics`'s
/// "## Compile-time checker" doc section.
///
/// **Eval readiness (containment, root cause owned by task #6851).** A FAILED
/// `auto:` type-parameter resolution — and two shapes with no `auto:` clause
/// at all, named in `crate::diagnostics::eval_guard`'s "## Blast radius" —
/// leave an unsubstituted `Type::TypeParam` value cell that panics the engine
/// in debug builds and yields a silently wrong value in release builds. See
/// [`reify_eval::first_unrepresentable_cell`]'s doc for the mechanism. This
/// function asks that predicate once, and [`Analysis::skipped`] carries its
/// answer: every consumer of the analysis skips evaluation on it, and the
/// diagnostics pass reports it.
///
/// No check runs here: [`Analysis::check`] builds it on first use.
pub fn analyse(input: DocumentInput<'_>, mode: EngineMode) -> Analysis {
    let DocumentInput {
        text,
        entry_path,
        parsed,
        cfg,
    } = input;
    let compiled_program = match &entry_path {
        Some(entry_path) => program::compile_program(
            entry_path,
            text,
            &program::entry_dir_resolver(entry_path),
            cfg,
            &SimpleConstraintChecker,
        ),
        None => program::compile_detached_entry(&parsed, cfg, &SimpleConstraintChecker),
    };
    #[cfg(test)]
    let census_key = census::record_compile(text);
    let compiled = CompiledDocument::program(&parsed, compiled_program);
    let skipped = reify_eval::first_unrepresentable_cell(compiled.module());
    Analysis {
        parsed,
        compiled,
        skipped,
        mode,
        evaluation: OnceLock::new(),
        #[cfg(test)]
        census_key,
    }
}

impl Analysis {
    /// The document's parse.
    pub fn parsed(&self) -> &Arc<ParsedModule> {
        &self.parsed
    }

    /// The document's module as the engine evaluates it: its program's
    /// evaluation module. It carries the entry's own diagnostics, units and
    /// type aliases, and the program's user templates, so an imported
    /// template's members are visible too.
    pub fn compiled(&self) -> &Arc<CompiledModule> {
        self.compiled.module()
    }

    /// The compiled document: the module, its program and its eval-cache key,
    /// which the diagnostics pass loads into its own incremental engine.
    pub(crate) fn document(&self) -> &CompiledDocument {
        &self.compiled
    }

    /// The cell that keeps this document's graph from being evaluated, if any.
    pub fn skipped(&self) -> Option<&UnrepresentableCell> {
        self.skipped.as_ref()
    }

    /// The constraint check of this document, built on the first call and
    /// shared by every later one; `None` exactly when [`Self::skipped`] is
    /// `Some`.
    ///
    /// A cold call blocks for one evaluation, and concurrent callers wait for
    /// it rather than evaluating again (single-flight), so callers invoke it
    /// inside their blocking work, never inline on an async executor.
    pub fn check(&self) -> Option<&CheckResult> {
        self.evaluation().map(|evaluation| &evaluation.check)
    }

    /// The complete set of root undef causes of `cell`, from the engine that
    /// ran [`Self::check`]. Empty when the cell is determined, when it is not
    /// part of the module, when evaluation was skipped, or in
    /// [`EngineMode::Untraced`].
    pub fn trace_undef_causes(&self, cell: &ValueCellId) -> Vec<reify_ir::UndefCause> {
        match self.evaluation() {
            Some(evaluation) => evaluation
                .engine
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .trace_undef_causes(cell),
            None => Vec::new(),
        }
    }

    fn evaluation(&self) -> Option<&Evaluation> {
        if self.skipped.is_some() {
            return None;
        }
        Some(self.evaluation.get_or_init(|| {
            let mut engine = new_engine(self.mode);
            // The module the engine evaluates the program as: the very `Arc`
            // `load` returns, which is `Self::compiled`'s, since `load`
            // hands back a `LoadedProgram`'s own evaluation module.
            let loaded = self.compiled.loaded_into(&mut engine);
            let check = engine.check(loaded.module());
            #[cfg(test)]
            census::record_check(self.census_key);
            Evaluation {
                check,
                engine: Mutex::new(engine),
            }
        }))
    }
}

/// Test-only census of compiles and checks, keyed by the document text's
/// content hash so tests running in parallel cannot see each other's counts.
#[cfg(test)]
pub(crate) mod census {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    use reify_core::ContentHash;

    #[derive(Default, Clone, Copy)]
    struct Counts {
        compiles: usize,
        checks: usize,
    }

    static CENSUS: LazyLock<Mutex<HashMap<ContentHash, Counts>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    fn with_counts<T>(key: ContentHash, f: impl FnOnce(&mut Counts) -> T) -> T {
        let mut census = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        f(census.entry(key).or_default())
    }

    pub(super) fn record_compile(text: &str) -> ContentHash {
        let key = ContentHash::of_str(text);
        with_counts(key, |counts| counts.compiles += 1);
        key
    }

    pub(super) fn record_check(key: ContentHash) {
        with_counts(key, |counts| counts.checks += 1);
    }

    /// How many times [`super::analyse`] compiled a document whose text is `text`.
    pub(crate) fn compiles_of(text: &str) -> usize {
        with_counts(ContentHash::of_str(text), |counts| counts.compiles)
    }

    /// How many checks were built for an analysis of a document whose text is `text`.
    pub(crate) fn checks_of(text: &str) -> usize {
        with_counts(ContentHash::of_str(text), |counts| counts.checks)
    }
}

/// The compiled value cell of an entity member: its kind and resolved type.
pub struct ValueCellInfo<'a> {
    /// Whether this is a Param, Let, or Auto.
    pub kind: ValueCellKind,
    /// The resolved type from the compiled module.
    pub cell_type: &'a Type,
}

/// Summary of a top-level entity declaration (structure or occurrence) with member counts.
pub struct EntitySummary<'a> {
    /// The entity name.
    pub name: &'a str,
    /// Number of param declarations (including nested where-blocks and ports).
    pub params: usize,
    /// Number of let declarations (including nested where-blocks and ports).
    pub lets: usize,
    /// Number of constraint declarations (including nested where-blocks and ports).
    pub constraints: usize,
    /// Whether this is a structure or occurrence.
    pub kind: EntityKind,
}

/// A view over one document's [`Analysis`], with structured accessors for
/// hover, goto-def and completions.
///
/// Building one costs two `Arc` clones: the compile and the check it reads
/// are the [`Analysis`]'s, shared by every view of the same document version.
pub struct AnalysisContext {
    pub parsed: Arc<ParsedModule>,
    /// The document's module as the engine evaluates it: the evaluation
    /// module `Engine::load` returns for the document's program. It carries
    /// the entry's own diagnostics, units and type aliases, and the program's
    /// user templates, so an imported template's members are visible too.
    ///
    /// The very `Arc` `load` returns: only that module resolves in the loaded
    /// program's environment, so the check and every later trace run on it.
    pub compiled: Arc<CompiledModule>,
    analysis: Arc<Analysis>,
}

impl AnalysisContext {
    /// A view over a fresh [`analyse`] of `source`, the text of the document
    /// at `uri`, parsed here, under the host's default cfg.
    pub fn new(source: &str, uri: &Url) -> Self {
        let cfg = CfgSet::host_default();
        Self::view(Arc::new(analyse(
            DocumentInput::parse(source, uri, &cfg),
            EngineMode::Traced,
        )))
    }

    /// A view over `analysis`.
    pub fn view(analysis: Arc<Analysis>) -> Self {
        Self {
            parsed: Arc::clone(analysis.parsed()),
            compiled: Arc::clone(analysis.compiled()),
            analysis,
        }
    }

    /// The document's constraint check, built on the first call for its
    /// [`Analysis`] and shared by every view of it; `None` exactly when
    /// evaluation was skipped ([`Analysis::skipped`]).
    ///
    /// BEHAVIOUR when skipped: hover and completion show no computed values.
    /// That is the correct degradation — the alternative is a debug-build
    /// crash of the whole LSP process, and in release builds (where
    /// `assert_value_cell_types_representable` is elided) a silently wrong
    /// `TypeKindMismatch`/`Undef`. The diagnostics pass over the same
    /// document version carries the editor-visible Warning that explains it
    /// (`SkippedEval::diagnostic`).
    pub fn check_result(&self) -> Option<&CheckResult> {
        self.analysis.check()
    }

    /// The compiled value cell of `member` in the template named `owner`.
    ///
    /// The compiler separates members into two collections: the template's
    /// `value_cells` (top-level params, lets and autos) and its
    /// `guarded_groups` (members declared inside `where cond { ... } else
    /// { ... }` blocks, flattened with parent-guard pointers, so a flat walk
    /// visits every nesting depth). Both are searched.
    ///
    /// Returns `None` if no such template or value cell exists.
    pub fn value_cell(&self, owner: &str, member: &str) -> Option<ValueCellInfo<'_>> {
        let template = self.compiled.templates.iter().find(|t| t.name == owner)?;
        template
            .all_value_cells()
            .find(|vc| vc.id.member == member)
            .map(|vc| ValueCellInfo {
                kind: vc.kind,
                cell_type: &vc.cell_type,
            })
    }

    /// Look up the doc comment for a top-level entity (structure, fn, trait, enum, or
    /// type alias) by name.
    ///
    /// Returns `None` if the entity has no doc comment or doesn't exist.
    pub fn find_entity_doc(&self, name: &str) -> Option<&str> {
        for decl in &self.parsed.declarations {
            match decl {
                reify_ast::Declaration::Structure(s) if s.name == name => {
                    return s.doc.as_deref();
                }
                reify_ast::Declaration::Occurrence(o) if o.name == name => {
                    return o.doc.as_deref();
                }
                reify_ast::Declaration::Function(f) if f.name == name => {
                    return f.doc.as_deref();
                }
                reify_ast::Declaration::Trait(t) if t.name == name => return t.doc.as_deref(),
                reify_ast::Declaration::Enum(e) if e.name == name => return e.doc.as_deref(),
                reify_ast::Declaration::TypeAlias(t) if t.name == name => return t.doc.as_deref(),
                _ => {}
            }
        }
        None
    }

    /// Look up a user-declared type alias by name in the compiled module.
    ///
    /// Scoped to the OPEN DOCUMENT's own declarations: `TypeAliasRegistry::into_compiled`
    /// (reify-compiler type_resolution.rs) excludes prelude-seeded aliases, so stdlib
    /// aliases never appear here and no LSP surface built on this can leak them.
    ///
    /// `resolved_type` being `None` on the returned entry is expected and
    /// non-exceptional, not an error: the alias DFS runs before structures and traits
    /// are compiled and passes empty structure/trait name sets, so an entity-named
    /// alias (`type F = Fit`, see #6259) and every parameterized alias resolve to
    /// `None` while still compiling clean. Task #6341.
    pub fn find_type_alias(&self, name: &str) -> Option<&CompiledTypeAlias> {
        self.compiled.type_aliases.iter().find(|a| a.name == name)
    }

    /// Look up a user-declared unit by name in the compiled module.
    ///
    /// Scoped to the OPEN DOCUMENT's own declarations, the same way
    /// [`Self::find_type_alias`] is, and for a directly verifiable reason:
    /// `compile_builder/units_phase.rs` seeds the entry's imported std units into
    /// `ctx.unit_registry` and pushes only the module's OWN `unit` declarations
    /// onto `compiled_units`, so no LSP surface built on this can leak a stdlib
    /// unit.
    ///
    /// `None` here is expected and non-exceptional, not an error: a module-local
    /// unit whose name duplicates a prelude unit is rejected with "duplicate unit
    /// declaration ... already defined in stdlib prelude" and never pushed, so the
    /// declaration exists in the AST while the compiled entry does not. Callers
    /// must degrade (render the signature alone) rather than treat it as a bug.
    /// Task #6500.
    pub fn find_unit(&self, name: &str) -> Option<&CompiledUnit> {
        self.compiled.units.iter().find(|u| u.name == name)
    }

    /// Return value cell members for a specific structure/occurrence: (name, kind, type).
    pub fn member_names_for_structure(&self, name: &str) -> Vec<(&str, ValueCellKind, &Type)> {
        let mut result = Vec::new();
        for template in &self.compiled.templates {
            if template.name != name {
                continue;
            }
            for vc in template.all_value_cells() {
                result.push((vc.id.member.as_str(), vc.kind, &vc.cell_type));
            }
        }
        result
    }

    /// Return all value cell members: (name, kind, type).
    pub fn member_names(&self) -> Vec<(&str, ValueCellKind, &Type)> {
        let mut result = Vec::new();
        for template in &self.compiled.templates {
            for vc in template.all_value_cells() {
                result.push((vc.id.member.as_str(), vc.kind, &vc.cell_type));
            }
        }
        result
    }

    /// Return all structure/occurrence declarations with member counts.
    pub fn entity_names(&self) -> Vec<EntitySummary<'_>> {
        let mut result = Vec::new();
        for decl in &self.parsed.declarations {
            let (members, name, kind) = match decl {
                reify_ast::Declaration::Structure(s) => {
                    (&s.members, s.name.as_str(), EntityKind::Structure)
                }
                reify_ast::Declaration::Occurrence(o) => {
                    (&o.members, o.name.as_str(), EntityKind::Occurrence)
                }
                _ => continue,
            };
            let (param_count, let_count, constraint_count) = count_members_recursive(members);
            result.push(EntitySummary {
                name,
                params: param_count,
                lets: let_count,
                constraints: constraint_count,
                kind,
            });
        }
        result
    }

    /// Look up an evaluated value from the check result.
    pub fn get_value(&self, entity: &str, member: &str) -> Option<&Value> {
        let id = ValueCellId::new(entity, member);
        self.check_result()?.values.get(&id)
    }

    /// Return the name of the innermost member-owning entity whose span
    /// contains `offset`: a structure nested in a purpose when the offset is
    /// inside it, otherwise the enclosing structure/occurrence/trait/purpose.
    /// `None` outside every declaration, or inside one that owns no members.
    pub fn enclosing_decl_name_at(&self, offset: usize) -> Option<&str> {
        innermost_member_scope_at(&self.parsed.declarations, offset).map(|scope| scope.owner)
    }

    /// Return a cause-set line for an undef member, or `None` when determined.
    ///
    /// Traces the complete set of root [`reify_ir::UndefCause`]s for the cell
    /// `(entity, member)` using the engine that ran the [`Analysis`]'s check
    /// ([`Analysis::trace_undef_causes`]), which captures causes only in
    /// [`EngineMode::Traced`].  Formats them via the shared
    /// [`reify_eval::format_undef_causes`] and wraps the body as
    /// `"undef because: <body>"` — the LSP-specific framing (PRD §11 Q5 "surfaces wrap").
    ///
    /// Returns `None` when the cause set is empty (cell is determined, the
    /// cell id is not part of the module, evaluation was skipped, or the
    /// analysis is untraced).
    pub fn undef_cause_line(&self, entity: &str, member: &str) -> Option<String> {
        let id = ValueCellId::new(entity, member);
        let causes = self.analysis.trace_undef_causes(&id);
        reify_eval::format_undef_causes(&causes).map(|body| format!("undef because: {body}"))
    }

    /// Synthesise the union type for a match-arm cluster member named `name`.
    ///
    /// When `enclosing_decl` is `Some`, only the named template is searched;
    /// when `None`, returns the first match across all templates.
    ///
    /// A cluster member's union is a freshly-built `Type::Union(arms[].arm_type.clone())`
    /// with no home in the compiled module, so it is returned by value rather
    /// than by reference — this avoids lifetime gymnastics that a by-ref variant
    /// would require (design decision D1 in plan.json).
    ///
    /// Returns `None` when:
    /// - `enclosing_decl` is `Some` but the named template doesn't exist, or
    /// - no group with the given `name` is present in `match_arm_groups`.
    ///
    /// Hover renders a `sub` binding through this: cluster subs live in
    /// `sub_components`, not `value_cells`/`guarded_groups`, so
    /// [`AnalysisContext::value_cell`] never finds them (task #3567).
    pub fn find_match_arm_group_union(
        &self,
        name: &str,
        enclosing_decl: Option<&str>,
    ) -> Option<Type> {
        for template in &self.compiled.templates {
            if let Some(target) = enclosing_decl
                && template.name != target
            {
                continue;
            }
            if let Some(group) = template.match_arm_groups.iter().find(|g| g.name == name) {
                let arm_types: Vec<Type> =
                    group.arms.iter().map(|a| a.arm_type.clone()).collect();
                return Some(Type::Union(arm_types));
            }
        }
        None
    }

    /// Surface the ΔDOF contract for a geometric-relation builtin call named
    /// `name`, scoped to the enclosing declaration (the structure/occurrence the
    /// hover cursor sits in). Returns `name(ArgTys) -> Relation removes N`, or
    /// `None` if no such relation call is present in that scope
    /// (geometric-relations γ, task 4383).
    ///
    /// A thin pass-through to the compiler-side traversal
    /// [`reify_compiler::relation_signatures::relation_contract_for_call`], which
    /// keeps `CompiledExprKind` matching inside reify-compiler rather than
    /// exposing the IR's expression internals across the crate boundary.
    pub fn relation_contract(&self, name: &str, enclosing_decl: Option<&str>) -> Option<String> {
        reify_compiler::relation_signatures::relation_contract_for_call(
            &self.compiled,
            name,
            enclosing_decl,
        )
    }
}

/// Recursively count Param, Let, and Constraint members, including those
/// nested inside `GuardedGroup.members` and `GuardedGroup.else_members`.
///
/// Returns `(param_count, let_count, constraint_count)`.
// G-allow: same-file caller only; audit counts cross-file refs
pub fn count_members_recursive(members: &[reify_ast::MemberDecl]) -> (usize, usize, usize) {
    let mut params = 0;
    let mut lets = 0;
    let mut constraints = 0;
    for member in members {
        match member {
            reify_ast::MemberDecl::Param(_) => params += 1,
            reify_ast::MemberDecl::Let(_) => lets += 1,
            reify_ast::MemberDecl::Constraint(_) => constraints += 1,
            reify_ast::MemberDecl::GuardedGroup(g) => {
                let (p, l, c) = count_members_recursive(&g.members);
                params += p;
                lets += l;
                constraints += c;
                let (p, l, c) = count_members_recursive(&g.else_members);
                params += p;
                lets += l;
                constraints += c;
            }
            reify_ast::MemberDecl::Port(port) => {
                let (p, l, c) = count_members_recursive(&port.members);
                params += p;
                lets += l;
                constraints += c;
            }
            _ => {}
        }
    }
    (params, lets, constraints)
}

/// Format a `Value` for user-friendly display in hover tooltips.
///
/// Delegates to [`Value::format_hover()`] — the canonical implementation lives
/// on Value itself so that adding a new variant only requires editing value.rs.
pub fn format_value(value: &Value) -> String {
    value.format_hover()
}

#[cfg(test)]
mod multi_file_tests;

#[cfg(test)]
mod tests;
