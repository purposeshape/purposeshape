//! Pre-pass helpers for [`crate::compile_with_prelude_refs`]: parse-error
//! forwarding, module-pragma validation, `#no_prelude` shadowing, and the
//! top-of-file `module` declaration check.
//!
//! None of the helpers performs compilation work — that happens in the later
//! phase modules.

use reify_ast::{
    Declaration, FieldDef, FnDef, ParsedModule, TraitDecl, TypeAliasDecl, TypeParamDecl, UnitDecl,
};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, ModulePath, SourceSpan};

use crate::annotations::is_known_module_pragma;
use crate::compile_builder::ctx::{CompilationCtx, EntityNameKind};
use crate::type_resolution::{ResolutionCtx, provisional_type_params};
use crate::types::{CompiledModule, EntityKind};

/// Forward every entry in `parsed.errors` as an ERROR diagnostic on `ctx`.
///
/// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392.
/// A `ParseError` means the CST carried an ERROR or MISSING node, so the lowered AST no
/// longer corresponds to the source: a declaration may have been dropped, or two statements
/// fused into one. Any value computed from such a module is untrustworthy, and the danger is
/// precisely that it is not obviously wrong — a call whose target vanished can resolve to a
/// same-named prelude fn and return a plausible number, or fall through to undef.
///
/// These were warnings, on the reasoning that the parser had produced a partial tree and
/// later phases would raise errors for anything they could not resolve. Measured, that does
/// not hold: a fn-body `let` missing its `;` collapses the whole declaration, every later
/// phase resolves happily against what remains, and the module compiles "clean" with a
/// different answer.
///
/// What the severity buys, stated only as far as it is measured. It ALIGNS the single-module
/// path with the module-DAG path, which already returns `Diagnostic::error` and refuses
/// (`module_dag.rs`'s parse-error arms), so the same malformed source is no longer refused
/// when imported and accepted when compiled alone; and it is real defence-in-depth for
/// LIBRARY consumers that hand a parse-error-bearing `ParsedModule` straight to `compile*`.
///
/// It changes no in-tree PRODUCTION behaviour. The surfaces that PUBLISH these diagnostics
/// all gate on parse errors and return BEFORE compiling — `reify-cli`'s two entry points,
/// `gui/src-tauri/src/engine.rs`, and the only `reify-lsp` entry the running server
/// publishes from, `reify_lsp::diagnostics::compute_document_diagnostics` (called from
/// `ReifyLanguageServer::evaluate_and_forward_logs`, the diagnose-and-publish path of
/// `did_open` / `did_change`), which returns on the document's parse errors (its
/// `parse_stage`) before it touches the per-version analysis. Those gates are LOAD-BEARING,
/// not made redundant by this severity: each converts the parse errors itself, so removing
/// one would start showing an editor user every parse error twice — once converted there,
/// once again as `parse error: …` from here.
///
/// One `reify-lsp` entry point compiles UNGATED, and a new caller must supply its own gate
/// rather than assume one: `reify_lsp::analysis::analyse` compiles ungated and IS live — the
/// `hover` and `completion` handlers both reach it through the per-version memo
/// `DocumentState::analysis` and read it through `AnalysisContext::view`. It is invisible
/// today only because those providers read `compiled.templates` / `type_aliases` and never
/// `compiled.diagnostics`: every production read of `.diagnostics` in `reify-lsp` is in its
/// `diagnostics` module, after the parse gate.
pub(crate) fn forward_parse_errors(ctx: &mut CompilationCtx, parsed: &ParsedModule) {
    for err in &parsed.errors {
        ctx.diagnostics.push(
            Diagnostic::error(format!("parse error: {}", err.message))
                .with_label(DiagnosticLabel::new(err.span, "parse error")),
        );
    }
}

/// Validate module-level pragmas, emitting a warning diagnostic for each unrecognized name.
///
/// Recognized names are the union of [`crate::annotations::KNOWN_BLOCK_PRAGMAS`] and
/// [`crate::annotations::MODULE_ONLY_PRAGMAS`], tested via [`is_known_module_pragma`].
pub(crate) fn validate_module_pragmas(ctx: &mut CompilationCtx, parsed: &ParsedModule) {
    for pragma in &parsed.pragmas {
        if !is_known_module_pragma(&pragma.name) {
            ctx.diagnostics.push(
                Diagnostic::warning(format!("unknown pragma #{}", pragma.name))
                    .with_label(DiagnosticLabel::new(pragma.span, "unknown pragma")),
            );
        }
    }
}

/// Apply the `#no_prelude` module pragma: if present, return an empty prelude
/// slice (shadowing the caller's prelude); otherwise return the caller's
/// prelude unchanged.
///
/// This suppresses ALL prelude-dependent behavior — unit seeding, trait/enum/
/// function resolution, and constraint def imports — by funneling every phase
/// through the returned slice.
pub(crate) fn effective_prelude<'a>(
    parsed: &ParsedModule,
    prelude: &'a [&'a CompiledModule],
) -> &'a [&'a CompiledModule] {
    let has_no_prelude = parsed.pragmas.iter().any(|p| p.name == "no_prelude");
    if has_no_prelude { &[] } else { prelude }
}

/// Where the path a module must declare comes from, so a mismatch names what fixes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExpectedPathOrigin {
    /// Resolved from the file's location: user files and filesystem std modules.
    FileLocation,
    /// The name an embedded stdlib module is registered under in
    /// `stdlib_loader::stdlib_sources()`.
    StdlibRegistration,
}

impl ExpectedPathOrigin {
    fn describe(self) -> &'static str {
        match self {
            Self::FileLocation => "derived from file location",
            Self::StdlibRegistration => "the name it is registered under in stdlib_sources()",
        }
    }
}

/// Check `parsed`'s top-of-file `module` declaration against its resolver-derived
/// `parsed.path`.
///
/// Returns `None` if the declared path matches the expected path (spec §7.1: correct).
/// Returns a Warning coded [`DiagnosticCode::ModuleDeclMissing`] if the file declares none.
/// Returns an Error coded [`DiagnosticCode::ModulePathMismatch`] if the declared path
/// doesn't match; the error names the declaration that fixes it.
/// Either diagnostic is labelled on the `module` declaration, or at the top of the file
/// when it has none.
///
/// It builds the same diagnostic the compile attaches to a file-located module, without
/// a compilation context.
pub fn check_module_path_decl(parsed: &ParsedModule) -> Option<Diagnostic> {
    module_path_decl_diag(parsed, ExpectedPathOrigin::FileLocation)
}

fn module_path_decl_diag(parsed: &ParsedModule, origin: ExpectedPathOrigin) -> Option<Diagnostic> {
    let expected = &parsed.path;
    match parsed.declared_module_path.as_ref() {
        None => Some(
            Diagnostic::warning(format!(
                "W_MODULE_DECL_MISSING: file has no top-of-file `module` declaration; \
                 expected `{}` (spec \u{00a7}7.1)",
                module_declaration(expected)
            ))
            .with_code(DiagnosticCode::ModuleDeclMissing)
            .with_label(DiagnosticLabel::new(
                header_span(parsed),
                format!(
                    "expected `{}` at the top of the file",
                    module_declaration(expected)
                ),
            )),
        ),
        Some(d) if d != expected => Some(
            Diagnostic::error(format!(
                "E_MODULE_PATH_MISMATCH: declared module path '{}' does not match \
                 expected path '{}' ({}); declare `{}` instead (spec \u{00a7}7.1)",
                d.0.join("."),
                expected.0.join("."),
                origin.describe(),
                module_declaration(expected)
            ))
            .with_code(DiagnosticCode::ModulePathMismatch)
            .with_label(DiagnosticLabel::new(
                header_span(parsed),
                format!("declares `{}`", module_declaration(d)),
            )),
        ),
        Some(_) => None,
    }
}

/// Push the module-path diagnostic for `parsed`'s declared module path, if any, onto
/// `compiled`; `origin` says where `parsed.path` came from.
pub(crate) fn attach_module_path_diag(
    compiled: &mut CompiledModule,
    parsed: &ParsedModule,
    origin: ExpectedPathOrigin,
) {
    if let Some(diag) = module_path_decl_diag(parsed, origin) {
        compiled.diagnostics.push(diag);
    }
}

/// Where a header diagnostic points: the `module` declaration, else the top of the file.
fn header_span(parsed: &ParsedModule) -> SourceSpan {
    parsed
        .declarations
        .iter()
        .find_map(|decl| match decl {
            Declaration::Module(m) => Some(m.span),
            _ => None,
        })
        .unwrap_or(SourceSpan::empty(0))
}

/// The source spelling of a top-of-file declaration of `path`, e.g. `module sub.dep`.
fn module_declaration(path: &ModulePath) -> String {
    format!("module {}", path.0.join("."))
}

/// References into `parsed.declarations` collected by [`collect_decl_refs`],
/// partitioned by the phase that consumes them.
///
/// Borrows from `parsed`, so cannot be stored on `CompilationCtx` without
/// infecting ctx with a lifetime parameter (see task 2035 design decision #3).
/// Flows as an explicit value from the orchestrator into the downstream phase
/// functions that consume each field.
pub(crate) struct DeclRefs<'a> {
    pub(crate) fn_refs: Vec<&'a FnDef>,
    pub(crate) trait_refs: Vec<&'a TraitDecl>,
    pub(crate) field_refs: Vec<&'a FieldDef>,
    pub(crate) unit_refs: Vec<&'a UnitDecl>,
    pub(crate) alias_refs: Vec<&'a TypeAliasDecl>,
    /// The structure, occurrence and purpose-nested structure declarations that
    /// define their name first, with their written type parameters: the
    /// constructor table's local structures.
    pub(crate) structure_ctors: Vec<(&'a str, &'a [TypeParamDecl])>,
    /// Every enum declaration, with its written type parameters: the constructor
    /// table's local enums.
    pub(crate) enum_ctors: Vec<(&'a str, &'a [TypeParamDecl])>,
}

/// Single-pass scan over `parsed.declarations` that:
///
/// * pushes each `Enum` into `ctx.enum_defs`,
/// * reserves entity-namespace names for `Field` / `Structure` / `Occurrence`
///   / `Constraint` via `ctx.seen_entity_names` (emitting a duplicate-entity
///   error via `ctx.diagnostics` on collision — spec §4.2.1 unified entity
///   namespace); a `Structure` nested in a `Purpose` reserves its name too,
/// * accumulates borrow-slices of `Fn`, `Trait`, `Field`, `Unit`,
///   `TypeAlias` decls for later phases into the returned [`DeclRefs`],
/// * and collects each `Enum` and each first-defined `Structure` / `Occurrence`
///   / purpose-nested `Structure` with its written type parameters, for the
///   constructor table `names_phase::build_resolution_names` builds.
///
/// `Import` is deliberately untouched — it is handled in the entities phase.
pub(crate) fn collect_decl_refs<'a>(
    ctx: &mut CompilationCtx,
    parsed: &'a ParsedModule,
) -> DeclRefs<'a> {
    let mut refs = DeclRefs {
        fn_refs: Vec::new(),
        trait_refs: Vec::new(),
        field_refs: Vec::new(),
        unit_refs: Vec::new(),
        alias_refs: Vec::new(),
        structure_ctors: Vec::new(),
        enum_ctors: Vec::new(),
    };

    for decl in &parsed.declarations {
        // Parsed decls have unique spans within one module, so `is_first_entity_def`
        // is equivalent to "name absent" here — the span-equality branch is unreachable.
        match decl {
            Declaration::Enum(e) => {
                refs.enum_ctors.push((&e.name, &e.type_params));
                ctx.enum_defs.push(reify_ir::EnumDef {
                    name: e.name.clone(),
                    variants: e
                        .variants
                        .iter()
                        .map(|v| reify_ir::EnumVariantDef::unit(v.name.clone()))
                        .collect(),
                    doc: e.doc.clone(),
                    // β: lower the declared type-param head via the shared converter (INV-1).
                    // A provisional seed, before the module's names exist (the
                    // enum shadow is built from this scan): the type_param_defaults
                    // phase lowers a head with a default again through the full
                    // resolver. Harnesses that call collect_decl_refs directly rely
                    // on this populated head.
                    type_params: provisional_type_params(&e.type_params, &ResolutionCtx::empty()),
                    is_pub: e.is_pub,
                });
            }
            Declaration::Function(fn_def) => {
                refs.fn_refs.push(fn_def);
            }
            Declaration::Trait(trait_decl) => {
                refs.trait_refs.push(trait_decl);
            }
            Declaration::Field(field_def) => {
                if ctx.record_or_report_duplicate(
                    &field_def.name,
                    field_def.span,
                    EntityNameKind::Field,
                ) {
                    refs.field_refs.push(field_def);
                }
            }
            Declaration::Structure(structure) => {
                if ctx.record_or_report_duplicate(
                    &structure.name,
                    structure.span,
                    EntityNameKind::Template(EntityKind::Structure),
                ) {
                    refs.structure_ctors
                        .push((&structure.name, &structure.type_params));
                }
            }
            Declaration::Occurrence(occurrence) => {
                if ctx.record_or_report_duplicate(
                    &occurrence.name,
                    occurrence.span,
                    EntityNameKind::Template(EntityKind::Occurrence),
                ) {
                    refs.structure_ctors
                        .push((&occurrence.name, &occurrence.type_params));
                }
            }
            Declaration::Constraint(constraint) => {
                // Constraints reserve names in the entity namespace (spec §4.2.1)
                // even though constraint compilation is not yet implemented.
                ctx.record_or_report_duplicate(
                    &constraint.name,
                    constraint.span,
                    EntityNameKind::Constraint,
                );
            }
            Declaration::Unit(unit_decl) => {
                refs.unit_refs.push(unit_decl);
            }
            Declaration::TypeAlias(alias_decl) => {
                refs.alias_refs.push(alias_decl);
            }
            Declaration::Purpose(p) => {
                // task 4639: reserve nested structure names in the entity
                // namespace (spec §4.2.1). Compiled by the unified pass in
                // `pass_schedule`'s order; a fn uses one under the same declared-above
                // rule as a top-level structure def
                // (`DiagnosticCode::StructureDeclaredAfterFunction`).
                for s in &p.structures {
                    if ctx.record_or_report_duplicate(
                        &s.name,
                        s.span,
                        EntityNameKind::Template(EntityKind::Structure),
                    ) {
                        refs.structure_ctors.push((&s.name, &s.type_params));
                    }
                }
            }
            // Import handled in pass 2. Module, Default and Joint reserve no
            // entity-namespace name and carry no ref this scan collects.
            Declaration::Import(_)
            | Declaration::Module(_)
            | Declaration::Default(_)
            | Declaration::Joint(_) => {}
        }
    }

    refs
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use reify_ast::ParsedModule;
    use reify_core::{DiagnosticCode, ModulePath, Severity, SourceSpan};

    use super::{check_module_path_decl, collect_decl_refs};
    use crate::compile_builder::ctx::CompilationCtx;

    fn names(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn collect_decl_refs_local_structure_def_names_are_first_def_structures_top_level_and_purpose_nested()
     {
        let src = "\
structure def Top { param a : Real = 1.0 }
occurrence def Op { param p : Real = 0 }
purpose Explore() { structure def InP { param a : Real = 1.0 } }
occurrence def Taken { param p : Real = 0 }
structure def Taken { param b : Real = 2.0 }
";
        let parsed = reify_syntax::parse(src, ModulePath::single("test"));
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse: {:?}",
            parsed.errors
        );
        let mut ctx = CompilationCtx::new();
        collect_decl_refs(&mut ctx, &parsed);

        assert_eq!(
            ctx.local_structure_def_names(),
            names(&["Top", "InP"]),
            "top-level and purpose-nested structures are in; the occurrence `Op` and \
             the structure `Taken` that loses to an earlier occurrence are out"
        );
        assert_eq!(
            ctx.local_entity_names(),
            names(&["Top", "InP", "Op", "Taken"])
        );
    }

    const BODY: &str = "structure def S { param a : Real = 1.0 }\n";

    fn parse_ok(src: &str, path: ModulePath) -> ParsedModule {
        let parsed = reify_syntax::parse(src, path);
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse: {:?}",
            parsed.errors
        );
        parsed
    }

    #[test]
    fn absent_decl_returns_warning_with_expected_path() {
        let parsed = parse_ok(BODY, ModulePath::single("foo"));
        let diag = check_module_path_decl(&parsed)
            .expect("should return Some(diag) for absent declaration");
        assert_eq!(diag.severity, Severity::Warning);
        assert_eq!(diag.code, Some(DiagnosticCode::ModuleDeclMissing));
        assert!(
            diag.message.contains("W_MODULE_DECL_MISSING"),
            "message should contain 'W_MODULE_DECL_MISSING', got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("module foo"),
            "message should name the expected declaration 'module foo', got: {}",
            diag.message
        );
    }

    #[test]
    fn matching_decl_returns_none() {
        let parsed = parse_ok(&format!("module foo\n{BODY}"), ModulePath::single("foo"));
        let result = check_module_path_decl(&parsed);
        assert!(result.is_none(), "should return None when paths match");
    }

    #[test]
    fn mismatched_decl_returns_error_with_both_paths() {
        let parsed = parse_ok(
            &format!("module a.b.c\n{BODY}"),
            ModulePath::from_dotted("sub.dep").unwrap(),
        );
        let diag = check_module_path_decl(&parsed).expect("should return Some(diag) for mismatch");
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(diag.code, Some(DiagnosticCode::ModulePathMismatch));
        assert!(
            diag.message.contains("E_MODULE_PATH_MISMATCH"),
            "message should contain 'E_MODULE_PATH_MISMATCH', got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("a.b.c"),
            "message should name the declared path 'a.b.c', got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("'sub.dep'"),
            "message should name the expected path 'sub.dep', got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("module sub.dep"),
            "message should name the corrective declaration 'module sub.dep', got: {}",
            diag.message
        );
        assert!(
            diag.message.contains("derived from file location"),
            "the public check names the file location as the expected path's source, got: {}",
            diag.message
        );
    }

    #[test]
    fn mismatched_decl_labels_the_module_declaration() {
        let src = format!("// leading comment\nmodule a.b.c\n{BODY}");
        let parsed = parse_ok(&src, ModulePath::from_dotted("sub.dep").unwrap());
        let diag = check_module_path_decl(&parsed).expect("should return Some(diag) for mismatch");
        assert_eq!(diag.labels.len(), 1, "one label, got: {:?}", diag.labels);
        let span = diag.labels[0].span;
        assert_eq!(
            &src[span.start as usize..span.end as usize],
            "module a.b.c",
            "the label marks the `module` declaration, not the top of the file"
        );
    }

    #[test]
    fn absent_decl_labels_the_top_of_the_file() {
        let src = format!("// leading comment\n{BODY}");
        let parsed = parse_ok(&src, ModulePath::single("foo"));
        let diag = check_module_path_decl(&parsed)
            .expect("should return Some(diag) for absent declaration");
        assert_eq!(diag.labels.len(), 1, "one label, got: {:?}", diag.labels);
        assert_eq!(
            diag.labels[0].span,
            SourceSpan::empty(0),
            "the label marks the top of the file, not the first declaration"
        );
    }
}
