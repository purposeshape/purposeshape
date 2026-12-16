use std::sync::Arc;

use reify_compiler::cfg::CfgSet;
use reify_compiler::program;
use reify_compiler::{CompiledModule, CompiledTypeAlias, CompiledUnit, EntityKind, ValueCellKind};
use reify_constraints::SimpleConstraintChecker;
use reify_eval::CheckResult;
use reify_ast::ParsedModule;
use reify_core::{Type, ValueCellId};
use reify_ir::Value;
use tower_lsp::lsp_types::Url;

use crate::decl_oracle::innermost_member_scope_at;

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

/// Shared analysis context that runs the parse → compile → check pipeline once
/// and provides structured accessors for hover, goto-def, and completions.
pub struct AnalysisContext {
    pub parsed: Arc<ParsedModule>,
    /// The document's module as the engine evaluates it: the evaluation
    /// module `Engine::load` returned for the document's program. It carries
    /// the entry's own diagnostics, units and type aliases, and the program's
    /// user templates, so an imported template's members are visible too.
    ///
    /// The very `Arc` `load` returned: only that module resolves in the loaded
    /// program's environment, so `check` and every later trace run on it.
    pub compiled: Arc<CompiledModule>,
    pub check_result: CheckResult,
    /// Retained post-`check` engine with `set_capture_undef_causes(true)` enabled.
    ///
    /// Retained so that `undef_cause_line` can call `trace_undef_causes` on demand
    /// without a second `eval` pass — `check` already ran `eval` and populated the
    /// snapshot + `last_undef_causes` side-map (PRD ζ design decision §3).
    ///
    /// Send-safe: `ReifyLanguageServer::hover` and `::completion` build and drop
    /// the context inside their blocking-work closure, so it never crosses a
    /// suspend point; Engine is composed of `Send+Sync` parts
    /// (ConstraintChecker + kernels).
    engine: reify_eval::Engine,
}

impl AnalysisContext {
    /// Build a new analysis context by parsing `source` and running the full
    /// compile + check pipeline under the host's default cfg.
    pub fn new(source: &str, uri: &Url) -> Self {
        // Prelude-aware parse so stdlib enum references like `CorrosionClass.C5`
        // disambiguate to `EnumAccess`. See task 2525.
        let parsed = crate::document_parse::parse_document(source, uri);
        Self::from_parsed(Arc::new(parsed), source, uri, &CfgSet::host_default())
    }

    /// Build an analysis context for the document at `uri`, whose text is
    /// `source` and whose parse is `parsed`, compiling it as a program under
    /// `cfg` and running the constraint check.
    ///
    /// This is the shared entry point for the LSP providers: the per-document
    /// parse cache (see [`crate::document::DocumentState::parsed_module`]) hands
    /// the same `Arc<ParsedModule>` to every request for a given document
    /// version, and every span and doc lookup reads it.
    /// [`AnalysisContext::new`] delegates here after parsing.
    ///
    /// **The program compile.** A document backed by a file compiles through
    /// [`program::compile_program`] from `source`, with its imports resolved
    /// from the file's directory, whether or not it imports anything: the
    /// canonical compile `reify check` and the diagnostics pipeline report, so
    /// hover and completion see imported templates, strict stdlib visibility
    /// (NS-V1) and the module-header rule. That call parses `source` again;
    /// its entry path is [`crate::document_parse::document_module_path`]'s, so both
    /// parses describe one module. A document with no file compiles through
    /// [`program::compile_detached_entry`] over `parsed`.
    ///
    /// **Real constraint checker (task #6798, PRD `driver-contract-implementation.md`
    /// leaf pi).** The compile uses the real `SimpleConstraintChecker`, not the
    /// compile-time `CompileTimeIndeterminateChecker` stub, so
    /// hover/completion/goto-def/symbols see the same `auto:`
    /// candidate-feasibility verdicts the CLI does. Full rationale:
    /// `crate::diagnostics::compute_diagnostics_with_state`'s "## Compile-time
    /// checker" doc section.
    pub fn from_parsed(parsed: Arc<ParsedModule>, source: &str, uri: &Url, cfg: &CfgSet) -> Self {
        // `parsed` and `source` must describe one document: the file route
        // compiles `source` while every lookup reads `parsed`. A parse under
        // another module path than the document's is the cheap tell that the
        // pair came from different places.
        debug_assert_eq!(
            parsed.path,
            crate::document_parse::document_module_path(uri),
            "from_parsed: `parsed` must be the parse of the document at `uri`"
        );
        let compiled_program = match uri.to_file_path() {
            Ok(entry_path) => program::compile_program(
                &entry_path,
                source,
                &program::entry_dir_resolver(&entry_path),
                cfg,
                &SimpleConstraintChecker,
            ),
            Err(()) => program::compile_detached_entry(&parsed, cfg, &SimpleConstraintChecker),
        };
        let checker = SimpleConstraintChecker;
        let mut engine = reify_eval::Engine::new(reify_eval::SolverPosture::SolverFree, Box::new(checker), None);
        // The module the engine evaluates the program as. `check`, the
        // eval-readiness guard and every later trace run on this very `Arc`.
        let compiled = engine.load(reify_eval::LoadedProgram::new(compiled_program));
        // Enable undef-cause capture BEFORE `check` so the post-eval snapshot
        // and last_undef_causes side-map are populated by the eval pass that
        // `check` calls internally.  Capture is additive (PRD A1 transparency):
        // check_result.values, determinacy, and constraint outcomes are
        // byte-identical whether or not capture is on — all existing tests
        // continue to pass.
        engine.set_capture_undef_causes(true);

        // Containment (root cause owned by task **#6851**): a FAILED `auto:`
        // type-parameter resolution — and, per `eval_guard::skip_reason`'s
        // "## Blast radius", two shapes with no `auto:` clause at all — leave
        // an unsubstituted `Type::TypeParam` value cell that panics
        // `engine.check` in debug builds. See
        // `reify_eval::first_unrepresentable_cell`'s doc
        // comment for the mechanism. Skip the eval/check pass and hand back an
        // empty `CheckResult`. On the `auto:` shapes `compiled.diagnostics`
        // already carries the user-visible `E_AUTO_TYPE_PARAM_*` error, so
        // hover / completion / goto-def / symbols still surface the real
        // problem; on the compile-clean ones it carries nothing, which is what
        // the editor-visible report below is for. Path-qualified deliberately,
        // so the cross-module borrow of the guard is visible at the call
        // site.
        //
        // BEHAVIOUR: hover and completion over such a file show no computed
        // values, because `check_result.values` is empty. That is the correct
        // degradation — today's alternative is a debug-build crash of the whole
        // LSP process, and in release builds (where
        // `assert_value_cell_types_representable` is elided) a silently wrong
        // `TypeKindMismatch`/`Undef`.
        //
        // `skip_reason` names the offending cell in the server log (throttled
        // — this constructor runs per hover / completion / goto-def / symbols
        // request). The EDITOR-visible half of the report is not pushed here:
        // this site owns no diagnostics list, and `check_result.diagnostics`
        // must stay empty so
        // `tests::auto_resolution_failure_does_not_panic_analysis_context` can
        // still tell a SKIPPED eval pass from a run-and-recovered one. It is
        // delivered instead by `compute_diagnostics_with_state`, which the
        // server runs over the same document on open and on every change, so
        // any file whose AnalysisContext degrades here also carries the
        // file-level Warning from `SkippedEval::diagnostic`. Rendering the
        // offender in the hover panel itself would mean editing `hover.rs`,
        // outside this task's file scope.
        //
        // The five-field literal is spelled out rather than reaching for a
        // `Default` derive on `reify_eval::CheckResult` (which it does not
        // have): adding one would widen this leaf's file set beyond the PRD's
        // "Modules: `reify-lsp`" scope into a hot shared crate, whereas the
        // explicit literal turns any future `CheckResult` field addition into a
        // loud compile error in exactly the place that must then decide what
        // the skipped-eval value should be.
        if crate::diagnostics::eval_guard::skip_reason(&compiled).is_some() {
            return Self {
                parsed,
                compiled,
                check_result: CheckResult {
                    values: Default::default(),
                    constraint_results: Vec::new(),
                    diagnostics: Vec::new(),
                    resolved_params: Default::default(),
                    structured_detail: Vec::new(),
                },
                engine,
            };
        }

        let check_result = engine.check(&compiled);

        Self {
            parsed,
            compiled,
            check_result,
            engine,
        }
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
        self.check_result.values.get(&id)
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
    /// `(entity, member)` using the retained post-`check` engine (which ran with
    /// `set_capture_undef_causes(true)`).  Formats them via the shared
    /// [`reify_eval::format_undef_causes`] and wraps the body as
    /// `"undef because: <body>"` — the LSP-specific framing (PRD §11 Q5 "surfaces wrap").
    ///
    /// Returns `None` when the cause set is empty (cell is determined, or the
    /// cell id is not part of the module).
    pub fn undef_cause_line(&self, entity: &str, member: &str) -> Option<String> {
        let id = ValueCellId::new(entity, member);
        let causes = self.engine.trace_undef_causes(&id);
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
