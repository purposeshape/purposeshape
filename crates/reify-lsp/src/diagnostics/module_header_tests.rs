//! The module-header rule (spec §7.1), as an LSP client sees it: a file-backed
//! document whose `module` declaration disagrees with its file name gets a
//! coded Error on that declaration, and a headerless one a coded Warning at the
//! top of the file. A document with no file has no expected path, so it gets
//! neither.

use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_core::ModulePath;
use reify_test_support::workspace_root::workspace_root;
use tower_lsp::lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range, Url};

use crate::diagnostics::{DiagnosticsResult, EvalState, compute_diagnostics_with_state};

const MISMATCH: &str = "ModulePathMismatch";
const MISSING: &str = "ModuleDeclMissing";

const WIDGET_BODY: &str = "pub structure Widget { param w : Length = 3mm }\n";

fn diagnose(source: &str, uri: &Url) -> DiagnosticsResult {
    compute_diagnostics_with_state(&mut EvalState::new(), source, uri)
}

fn coded<'a>(result: &'a DiagnosticsResult, code: &str) -> Vec<&'a Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(NumberOrString::String(code.to_string())))
        .collect()
}

fn the_one<'a>(result: &'a DiagnosticsResult, code: &str) -> &'a Diagnostic {
    match coded(result, code)[..] {
        [diagnostic] => diagnostic,
        ref other => panic!(
            "expected exactly one {code} diagnostic, got {other:#?}; all: {:#?}",
            result.diagnostics
        ),
    }
}

fn file_uri(dir: &Path, file_name: &str) -> Url {
    Url::from_file_path(dir.join(file_name)).expect("absolute path")
}

/// BT5 forward, on the PRD fixture: the LSP publishes the CLI's mismatch
/// Error, coded, on the `module` line.
#[test]
fn the_header_mismatch_fixture_shows_a_coded_error_on_its_module_line() {
    let path = workspace_root().join("tests/prd-gate/fixtures/driver_contract_header_mismatch.ri");
    let source = std::fs::read_to_string(&path).expect("read the BT5 fixture");
    let uri = Url::from_file_path(&path).expect("absolute path");
    let parsed = reify_compiler::parse_with_stdlib(
        &source,
        ModulePath::single("driver_contract_header_mismatch"),
    );
    assert!(
        !reify_compiler::program::entry_follows_imports(&parsed, &CfgSet::host_default()),
        "the fixture must follow no import, so it takes the LSP's single-file route, \
         which is the route this rule was missing from"
    );

    let result = diagnose(&source, &uri);

    let mismatch = the_one(&result, MISMATCH);
    assert_eq!(mismatch.severity, Some(DiagnosticSeverity::ERROR));
    assert!(
        mismatch.message.starts_with(
            "E_MODULE_PATH_MISMATCH: declared module path 'totally_wrong_name' does not match \
             expected path 'driver_contract_header_mismatch'"
        ),
        "got: {}",
        mismatch.message
    );
    let (line, text) = source
        .lines()
        .enumerate()
        .find(|(_, text)| text.starts_with("module "))
        .expect("the fixture declares a module");
    assert_eq!(
        mismatch.range,
        Range {
            start: Position::new(line as u32, 0),
            end: Position::new(line as u32, text.len() as u32),
        }
    );
}

#[test]
fn a_headerless_file_backed_document_shows_the_missing_header_warning() {
    let guard = reify_test_support::prefixed_tempdir("reify-lsp-module-header-");
    let uri = file_uri(guard.path(), "widget.ri");

    let result = diagnose(WIDGET_BODY, &uri);

    let missing = the_one(&result, MISSING);
    assert_eq!(missing.severity, Some(DiagnosticSeverity::WARNING));
    assert_eq!(missing.range.start, Position::new(0, 0));
    assert!(
        missing.message.contains("expected `module widget`"),
        "got: {}",
        missing.message
    );
}

/// BT5 reverse: a correct header draws nothing, and neither does any header
/// of a buffer with no file, which has no location to derive a path from.
#[test]
fn a_correct_header_or_an_untitled_buffer_shows_no_header_diagnostic() {
    let guard = reify_test_support::prefixed_tempdir("reify-lsp-module-header-");
    let untitled = Url::parse("untitled:Untitled-1").expect("uri");
    let cases = [
        (
            "correct header",
            file_uri(guard.path(), "widget.ri"),
            format!("module widget\n{WIDGET_BODY}"),
        ),
        (
            "untitled, headed",
            untitled.clone(),
            format!("module totally_wrong_name\n{WIDGET_BODY}"),
        ),
        ("untitled, headerless", untitled, WIDGET_BODY.to_string()),
    ];
    for (label, uri, source) in cases {
        let result = diagnose(&source, &uri);

        assert!(
            result.check_result.is_some(),
            "{label}: the pipeline must run to the end, got {:#?}",
            result.diagnostics
        );
        assert!(
            result
                .diagnostics
                .iter()
                .all(|d| d.severity != Some(DiagnosticSeverity::ERROR)),
            "{label}: the document must be free of any Error, got {:#?}",
            result.diagnostics
        );
        for code in [MISMATCH, MISSING] {
            assert!(
                coded(&result, code).is_empty(),
                "{label}: expected no {code}, got {:#?}",
                result.diagnostics
            );
        }
    }
}

/// A document that follows an import is compiled as a program, which already
/// checks the header: each mismatch, the entry's own or the import's re-homed
/// one, is published once.
#[test]
fn an_importing_document_reports_each_header_diagnostic_once() {
    let parts_body = "pub structure def Pulley {\n    param d : Length = 10mm\n}\n";
    let rig = "import parts\nstructure def Rig {\n    sub p = Pulley()\n}\n";

    let guard = reify_test_support::prefixed_tempdir("reify-lsp-module-header-");
    std::fs::write(
        guard.path().join("parts.ri"),
        format!("module parts\n{parts_body}"),
    )
    .expect("write parts.ri");
    let result = diagnose(
        &format!("module wrong\n{rig}"),
        &file_uri(guard.path(), "main.ri"),
    );
    let mismatch = the_one(&result, MISMATCH);
    assert!(
        mismatch
            .message
            .starts_with("E_MODULE_PATH_MISMATCH: declared module path 'wrong'"),
        "the entry's own mismatch, got: {}",
        mismatch.message
    );

    let guard = reify_test_support::prefixed_tempdir("reify-lsp-module-header-");
    std::fs::write(
        guard.path().join("parts.ri"),
        format!("module nope\n{parts_body}"),
    )
    .expect("write parts.ri");
    let result = diagnose(
        &format!("module main\n{rig}"),
        &file_uri(guard.path(), "main.ri"),
    );
    let mismatch = the_one(&result, MISMATCH);
    assert!(
        mismatch.message.starts_with("in imported module 'parts'")
            && mismatch.message.contains("declared module path 'nope'"),
        "the import's re-homed mismatch, got: {}",
        mismatch.message
    );
}
