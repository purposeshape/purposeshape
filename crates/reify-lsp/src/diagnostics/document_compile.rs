//! Compile one LSP document under strict stdlib visibility (stdlib-namespace
//! NS-V1, κ #5503), as the CLI and the GUI compile it: a file-backed entry
//! that follows an import as a program, a file-backed one that follows none
//! single-file, with the module-header check `reify check` applies, and a
//! document with no file as a detached entry, which follows its `std.*`
//! imports and no user import.

use reify_ast::ParsedModule;
use reify_compiler::CompiledModule;
use reify_compiler::cfg::CfgSet;
use reify_compiler::program;
use reify_constraints::SimpleConstraintChecker;
use tower_lsp::lsp_types::Url;

use crate::analysis::CompiledDocument;

/// Compile `parsed`, the parse of `source` addressed by `uri`, under `cfg`.
pub(super) fn compile_document(
    parsed: &ParsedModule,
    source: &str,
    uri: &Url,
    cfg: &CfgSet,
) -> CompiledDocument {
    match uri.to_file_path() {
        Ok(entry_path) if program::entry_follows_imports(parsed, cfg) => CompiledDocument::program(
            parsed,
            program::compile_program_with_parsed_entry(
                &entry_path,
                source,
                parsed,
                &program::entry_dir_resolver(&entry_path),
                cfg,
                &SimpleConstraintChecker,
            ),
        ),
        Ok(_) => CompiledDocument::single_file(compile_import_free_file(parsed, cfg)),
        Err(()) => CompiledDocument::program(
            parsed,
            program::compile_detached_entry(parsed, cfg, &SimpleConstraintChecker),
        ),
    }
}

/// A file-backed document that follows no import, compiled single-file with
/// the module-header check a file entry carries: what `program::compile_program`
/// reports for it (I1).
pub(super) fn compile_import_free_file(parsed: &ParsedModule, cfg: &CfgSet) -> CompiledModule {
    let mut module = program::compile_single_file(parsed, cfg, &SimpleConstraintChecker);
    module
        .diagnostics
        .extend(reify_compiler::check_module_path_decl(parsed));
    module
}

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, ModulePath, Severity, SourceSpan};

    use super::*;

    type DiagShape = (Severity, Option<DiagnosticCode>, String, Vec<SourceSpan>);

    fn diag_shapes(module: &CompiledModule) -> Vec<DiagShape> {
        module
            .diagnostics
            .iter()
            .map(|d| {
                (
                    d.severity,
                    d.code,
                    d.message.clone(),
                    d.labels.iter().map(|l| l.span).collect(),
                )
            })
            .collect()
    }

    fn parse(stem: &str, source: &str) -> ParsedModule {
        reify_compiler::parse_with_stdlib(source, ModulePath::single(stem))
    }

    /// A file-backed document that follows no import compiles single-file to
    /// what the canonical program compile reports for its entry (I1): the
    /// same diagnostics, the module-header one included, and the same
    /// content hash.
    #[test]
    fn a_document_that_follows_no_import_compiles_single_file() {
        let body = "structure def Plate {\n    param w : Length = 10mm\n}\n";
        let cases = [
            ("headerless", body.to_string()),
            (
                "cfg-gated-out user import",
                format!("#cfg(target = \"wasm\")\nimport ghost\n{body}"),
            ),
        ];
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-doc-compile-");
        let entry_path = guard.path().join("solo.ri");
        let uri = Url::from_file_path(&entry_path).expect("uri");
        let cfg = CfgSet::host_default();
        for (label, source) in cases {
            let parsed = parse("solo", &source);

            let document = compile_document(&parsed, &source, &uri, &cfg);
            let program_entry = program::compile_program_with_parsed_entry(
                &entry_path,
                &source,
                &parsed,
                &program::entry_dir_resolver(&entry_path),
                &cfg,
                &SimpleConstraintChecker,
            )
            .into_entry();

            assert!(
                document.loaded_program().is_none(),
                "{label}: the document must take the single-file route"
            );
            assert!(
                diag_shapes(&program_entry)
                    .iter()
                    .any(|(_, code, _, _)| *code == Some(DiagnosticCode::ModuleDeclMissing)),
                "{label}: the headerless entry must carry the header Warning, \
                 or this cannot tell the route from bare compile_single_file"
            );
            assert_eq!(
                diag_shapes(document.module()),
                diag_shapes(&program_entry),
                "{label}: diagnostics"
            );
            assert_eq!(
                document.module().content_hash,
                program_entry.content_hash,
                "{label}: content hash"
            );
        }
    }

    const GPA_BODY: &str = "structure def Plate {\n    param e : Pressure = 200GPa\n}\n";

    fn errors(document: &CompiledDocument) -> Vec<&reify_core::Diagnostic> {
        document
            .module()
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect()
    }

    /// Strict visibility (stdlib-namespace κ #5503): an import-free file
    /// writing a std unit draws the NS-V2 fix-it Error.
    #[test]
    fn an_import_free_document_writing_a_std_unit_gets_the_fixit() {
        let uri = Url::parse("file:///reify-lsp-routing/plate.ri").expect("uri");
        let parsed = parse("plate", GPA_BODY);

        let document = compile_document(&parsed, GPA_BODY, &uri, &CfgSet::host_default());

        assert!(
            errors(&document)
                .iter()
                .any(|d| d.code == Some(DiagnosticCode::StdNameNotImported)),
            "{:#?}",
            document.module().diagnostics
        );
    }

    /// A file-backed document whose only import is a std module follows it
    /// as a program and is clean.
    #[test]
    fn a_document_importing_its_std_unit_module_compiles_as_a_clean_program() {
        let guard = reify_test_support::prefixed_tempdir("reify-lsp-doc-compile-");
        let source = format!("module plate\nimport std.si_units\n{GPA_BODY}");
        let uri = Url::from_file_path(guard.path().join("plate.ri")).expect("uri");
        let parsed = parse("plate", &source);

        let document = compile_document(&parsed, &source, &uri, &CfgSet::host_default());

        assert!(
            document.loaded_program().is_some(),
            "a std import is followed, so the document is a program"
        );
        assert!(
            errors(&document).is_empty(),
            "{:#?}",
            document.module().diagnostics
        );
    }

    /// A document with no file follows its std imports and never a user
    /// import: `import std.prelude` brings `GPa` in, and `import parts` is
    /// not resolved, so neither draws an Error.
    #[test]
    fn an_untitled_document_follows_only_its_std_imports() {
        let uri = Url::parse("untitled:Untitled-1").expect("uri");
        let source = format!("import std.prelude\nimport parts\n{GPA_BODY}");
        let parsed = parse("untitled", &source);

        let document = compile_document(&parsed, &source, &uri, &CfgSet::host_default());

        assert!(
            errors(&document).is_empty(),
            "{:#?}",
            document.module().diagnostics
        );
    }
}
