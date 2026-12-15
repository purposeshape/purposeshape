//! PRD tooling-front-end §5 B7: the diagnostics emitters walk a `where`/`else`
//! group's members only while the guard selects their arm.

use reify_compiler::cfg::CfgSet;
use reify_core::{ConstraintNodeId, ModulePath};
use reify_ir::Satisfaction;
use tower_lsp::lsp_types::{DiagnosticSeverity, NumberOrString, Range, Url};

use crate::diagnostics::document_compile::{CompiledDocument, compile_document};
use crate::diagnostics::fea_hint::FEA_NOT_EVALUATED_CODE;
use crate::diagnostics::{EvalState, compute_diagnostics_with_state};

const B7_SRC: &str =
    include_str!("../../../../tests/prd-gate/fixtures/tooling_fe_guarded_fea_hint.ri");
const B7_MODULE: &str = "tooling_fe_guarded_fea_hint";

const INSIDE_GUARD: &str = "< 100MPa";
const TOP_LEVEL: &str = "< 1MPa";

fn b7_uri() -> Url {
    Url::parse(&format!("file:///{B7_MODULE}.ri")).expect("valid file URI")
}

fn range_key(range: &Range) -> (u32, u32, u32, u32) {
    (
        range.start.line,
        range.start.character,
        range.end.line,
        range.end.character,
    )
}

/// The id and editor range of `structure`'s one constraint, guarded or not,
/// whose source text contains `needle`.
fn constraint_at(
    document: &CompiledDocument,
    source: &str,
    structure: &str,
    needle: &str,
) -> (ConstraintNodeId, Range) {
    let (index, template) = document
        .module()
        .templates
        .iter()
        .enumerate()
        .find(|(_, t)| t.name == structure)
        .unwrap_or_else(|| panic!("fixture sanity: no template {structure}"));
    let mut matching = template.all_constraints().filter(|tc| {
        let span = tc.constraint.span;
        source[span.start as usize..span.end as usize].contains(needle)
    });
    let found = matching
        .next()
        .unwrap_or_else(|| panic!("fixture sanity: no {structure} constraint has {needle:?}"));
    assert!(
        matching.next().is_none(),
        "fixture sanity: more than one {structure} constraint has {needle:?}"
    );
    (
        found.constraint.id.clone(),
        document.template_span_range(source, index, found.constraint.span),
    )
}

#[test]
fn b7_fea_hint_reaches_a_where_guarded_let_only_while_its_guard_is_true() {
    let uri = b7_uri();
    let result = compute_diagnostics_with_state(&mut EvalState::new(), B7_SRC, &uri);

    let parsed = reify_compiler::parse_with_stdlib(B7_SRC, ModulePath::single(B7_MODULE));
    let document = compile_document(&parsed, B7_SRC, &uri, &CfgSet::host_default());
    let (on_inside, on_inside_range) =
        constraint_at(&document, B7_SRC, "GuardedFeaOn", INSIDE_GUARD);
    let (on_top, on_top_range) = constraint_at(&document, B7_SRC, "GuardedFeaOn", TOP_LEVEL);
    let (off_inside, _) = constraint_at(&document, B7_SRC, "GuardedFeaOff", INSIDE_GUARD);
    let (off_top, _) = constraint_at(&document, B7_SRC, "GuardedFeaOff", TOP_LEVEL);

    let errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
        .collect();
    assert!(
        errors.is_empty(),
        "fixture sanity: Error diagnostics {errors:#?}"
    );
    let check_result = result
        .check_result
        .as_ref()
        .expect("fixture sanity: the pipeline reaches the check stage");
    let satisfaction = |id: &ConstraintNodeId| {
        check_result
            .constraint_results
            .iter()
            .find(|entry| &entry.id == id)
            .map(|entry| entry.satisfaction)
    };
    assert_eq!(satisfaction(&on_inside), Some(Satisfaction::Indeterminate));
    assert_eq!(satisfaction(&on_top), Some(Satisfaction::Indeterminate));
    assert_eq!(
        satisfaction(&off_inside),
        None,
        "the engine checks no constraint of an inactive arm"
    );
    assert_eq!(satisfaction(&off_top), Some(Satisfaction::Indeterminate));

    let mut hinted: Vec<Range> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(NumberOrString::String(FEA_NOT_EVALUATED_CODE.to_string())))
        .map(|d| d.range)
        .collect();
    hinted.sort_by_key(range_key);
    let mut expected = vec![on_inside_range, on_top_range];
    expected.sort_by_key(range_key);
    assert_eq!(hinted, expected);
}
