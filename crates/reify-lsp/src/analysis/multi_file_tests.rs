//! Hover and completion compile a file-backed document as a program: an
//! imported module resolves from the entry file's directory, and the entry's
//! text comes from the editor buffer (`main.ri` is never written). A document
//! with no file compiles as a detached entry. Either way the
//! [`AnalysisContext`] reports what the canonical compile reports.

use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_compiler::program;
use reify_constraints::SimpleConstraintChecker;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_ir::Value;
use tower_lsp::lsp_types::{HoverContents, Position, Url};

use crate::analysis::{AnalysisContext, format_value};
use crate::document_parse::parse_document;

const PULLEY_10MM: &str =
    "module parts\npub structure def Pulley {\n    param d : Length = 10mm\n}\n";

/// `dd` takes the imported sub's `d`. Line 4 is `    let dd = p.d`.
const RIG_OVER_PULLEY: &str =
    "module main\nimport parts\nstructure def Rig {\n    sub p = Pulley()\n    let dd = p.d\n}\n";

const TEMPDIR_PREFIX: &str = "reify-lsp-analysis-multifile-";

fn write_parts(dir: &Path) {
    std::fs::write(dir.join("parts.ri"), PULLEY_10MM).expect("write parts.ri");
}

fn file_uri(dir: &Path, name: &str) -> Url {
    Url::from_file_path(dir.join(name)).expect("absolute path")
}

type DiagShape = (Severity, Option<DiagnosticCode>, String);

fn shapes(diagnostics: &[Diagnostic]) -> Vec<DiagShape> {
    diagnostics
        .iter()
        .map(|d| (d.severity, d.code, d.message.clone()))
        .collect()
}

#[test]
fn hover_on_an_importing_entry_shows_the_imported_subs_computed_value() {
    let guard = reify_test_support::prefixed_tempdir(TEMPDIR_PREFIX);
    write_parts(guard.path());
    // The value `Pulley.d` takes when parts.ri is analysed on its own.
    let parts = AnalysisContext::new(PULLEY_10MM, &file_uri(guard.path(), "parts.ri"));
    let pulley_d = parts
        .get_value("Pulley", "d")
        .expect("precondition: parts.ri analysed alone evaluates Pulley.d");
    // Anti-vacuity: a broken import leaves `dd` undef, so an undef `Pulley.d`
    // would make `expected` the ` = undef` that hover shows either way. Pin it
    // to the 10 mm the fixture declares.
    let Value::Scalar { si_value, .. } = pulley_d else {
        panic!("precondition: Pulley.d is a computed Length, got {pulley_d:?}");
    };
    assert!(
        (si_value - 0.01).abs() < 1e-12,
        "precondition: Pulley.d is 10 mm (0.01 m), got {si_value} m"
    );
    let expected = format!(" = {}", format_value(pulley_d));

    let hover = crate::hover::compute_hover(
        RIG_OVER_PULLEY,
        &file_uri(guard.path(), "main.ri"),
        Position::new(4, 9),
    )
    .expect("hover on `dd`");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("hover must be markup, got {:?}", hover.contents);
    };
    assert!(
        markup.value.contains(&expected),
        "hover on `dd` must show the imported Pulley's d{expected:?}, got {:?}",
        markup.value
    );
}

#[test]
fn completion_after_an_imported_sub_offers_the_imported_templates_members() {
    let guard = reify_test_support::prefixed_tempdir(TEMPDIR_PREFIX);
    write_parts(guard.path());
    // Right after `p.` in `    let dd = p.d`.
    let items = crate::completion::compute_completions(
        RIG_OVER_PULLEY,
        &file_uri(guard.path(), "main.ri"),
        Position::new(4, 15),
    );
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(
        labels.contains(&"d"),
        "completion after `p.` must offer the imported Pulley's `d`, got {labels:?}"
    );
}

#[test]
fn analysis_compiles_what_compile_program_compiles() {
    let guard = reify_test_support::prefixed_tempdir(TEMPDIR_PREFIX);
    write_parts(guard.path());
    let cases = [
        ("main.ri", RIG_OVER_PULLEY),
        (
            "plate.ri",
            "structure def Plate {\n    param w : Length = 10mm\n}\n",
        ),
    ];
    for (name, source) in cases {
        let path = guard.path().join(name);
        let canonical = program::compile_program(
            &path,
            source,
            &program::entry_dir_resolver(&path),
            &CfgSet::host_default(),
            &SimpleConstraintChecker,
        );
        let analysed = AnalysisContext::new(source, &file_uri(guard.path(), name));
        assert_eq!(
            shapes(&analysed.compiled.diagnostics),
            shapes(&canonical.entry().diagnostics),
            "{name}: the AnalysisContext must report compile_program's diagnostics"
        );
    }

    let headerless = AnalysisContext::new(
        "structure def Plate {\n    param w : Length = 10mm\n}\n",
        &file_uri(guard.path(), "plate.ri"),
    );
    assert!(
        headerless
            .compiled
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ModuleDeclMissing)),
        "anti-vacuity: a headerless file document carries the module-header Warning, got {:?}",
        shapes(&headerless.compiled.diagnostics)
    );
}

#[test]
fn an_untitled_document_compiles_as_a_detached_entry() {
    let uri = Url::parse("untitled:Untitled-1").expect("untitled uri");
    let source = "structure def Plate {\n    param e : Pressure = 200GPa\n}\n";
    let detached = program::compile_detached_entry(
        &parse_document(source, &uri),
        &CfgSet::host_default(),
        &SimpleConstraintChecker,
    );

    let analysed = AnalysisContext::new(source, &uri);

    assert_eq!(
        shapes(&analysed.compiled.diagnostics),
        shapes(&detached.entry().diagnostics),
        "an untitled document must report compile_detached_entry's diagnostics"
    );
    assert!(
        analysed
            .compiled
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::StdNameNotImported)),
        "strict NS-V1: an unimported stdlib unit (GPa) is reported, got {:?}",
        shapes(&analysed.compiled.diagnostics)
    );
}
