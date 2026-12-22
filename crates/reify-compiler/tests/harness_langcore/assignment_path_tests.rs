//! The old compiler refuses an assignment in a sub's braces named by a path
//! (`sub m : Mid { leaf.t = auto }`) with a coded error, wherever the braces
//! are written: docs/prds/solve-on-the-core.md leaf ψ₂ (#12082), decision D17.

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only};

/// The leaf's committed target surface.
const FIXTURE: &str = include_str!("../../../../tests/prd-gate/fixtures/claim_by_path_surface.ri");

const REFUSAL: &str = "a path in a sub's braces is not supported on this engine yet";

/// The refusals the old compiler reports for `source`.
fn refusals(module: &reify_compiler::CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::AssignmentPathNotSupported))
        .collect()
}

/// The source text under `diagnostic`'s first label.
fn first_label_text<'s>(diagnostic: &Diagnostic, source: &'s str) -> &'s str {
    let label = diagnostic
        .labels
        .first()
        .unwrap_or_else(|| panic!("the refusal carries a label: {diagnostic:?}"));
    &source[label.span.start as usize..label.span.end as usize]
}

/// Assert `refusal` is an error naming `path`, underlined at `path`.
fn assert_refuses(refusal: &Diagnostic, source: &str, path: &str) {
    assert_eq!(refusal.severity, Severity::Error, "{refusal:?}");
    assert!(refusal.message.contains(REFUSAL), "{}", refusal.message);
    assert!(
        refusal.message.contains(&format!("`{path}`")),
        "the refusal names `{path}`: {}",
        refusal.message
    );
    assert_eq!(first_label_text(refusal, source), path);
}

#[test]
fn the_fixture_refuses_each_path() {
    let module = bootstrap_compile_source_with_stdlib(FIXTURE);
    let refusals = refusals(&module);
    assert_eq!(refusals.len(), 2, "{:?}", module.diagnostics);
    assert_refuses(refusals[0], FIXTURE, "leaf.t");
    assert_refuses(refusals[1], FIXTURE, "mid.leaf.w");

    // No loop took a hop of a path for the whole name.
    for diagnostic in &module.diagnostics {
        if diagnostic.code == Some(DiagnosticCode::AssignmentPathNotSupported) {
            continue;
        }
        assert!(
            !diagnostic.message.contains("no such param"),
            "a hop was read as a parameter's name: {diagnostic:?}"
        );
    }
}

#[test]
fn every_place_a_braces_path_is_written_is_refused() {
    const PREAMBLE: &str = "structure def Leaf { param t : Length = 3mm  param w : Length = 3mm }
structure def Mid { sub leaf : Leaf }
";
    for (label, body, path) in [
        (
            "keyed entry",
            "structure def S { sub vs : Keyed<Mid> { \"k\" => { leaf.t = 4mm } } }",
            "leaf.t",
        ),
        (
            "sub inside a where block",
            "structure def S {
    param on : Bool = true
    where on {
        sub m : Mid { leaf.t = 4mm }
    }
}",
            "leaf.t",
        ),
        (
            "derived body override",
            "structure def S {
    sub a : Mid
    sub b = mirror of a across plane_yz { leaf.t = 1mm }
}",
            "leaf.t",
        ),
        (
            "derived body reset",
            "structure def S {
    sub a : Mid
    sub b = mirror of a across plane_yz { leaf.w = default }
}",
            "leaf.w",
        ),
        (
            "structure nested in a purpose",
            "purpose P(subject : Structure) {
    structure def S { sub m : Mid { leaf.t = 4mm } }
}",
            "leaf.t",
        ),
    ] {
        let source = format!("{PREAMBLE}{body}\n");
        let module = bootstrap_compile_source_with_stdlib(&source);
        let refusals = refusals(&module);
        assert_eq!(refusals.len(), 1, "{label}: {:?}", module.diagnostics);
        assert_refuses(refusals[0], &source, path);
    }
}

#[test]
fn a_one_name_assignment_is_not_refused() {
    let module = bootstrap_compile_source_with_stdlib(
        "structure def Leaf { param t : Length = 3mm }
structure def S { sub m : Leaf { t = 4mm } }
",
    );
    assert!(refusals(&module).is_empty(), "{:?}", module.diagnostics);
    assert!(
        errors_only(&module).is_empty(),
        "{:?}",
        errors_only(&module)
    );
}
