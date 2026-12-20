//! PRD tooling-front-end §5 B7: the diagnostics emitters walk a `where`/`else`
//! group's members only while the guard selects their arm.

use reify_compiler::cfg::CfgSet;
use reify_constraints::SimpleConstraintChecker;
use reify_core::{ConstraintNodeId, ValueCellId, VersionId};
use reify_eval::SolverPosture;
use reify_eval::cache::{CachedResult, NodeId};
use reify_eval::deps::DependencyTrace;
use reify_ir::{DeterminacyState, ErrorRef, Satisfaction, Value};
use tower_lsp::lsp_types::{DiagnosticSeverity, Range, Url};

use crate::analysis::{CompiledDocument, DocumentInput, EngineMode, analyse};
use crate::diagnostics::freshness::freshness_diagnostics;
use crate::diagnostics::{EvalState, compute_diagnostics_with_state};
use crate::lsp_diagnostic::LspDiagnosticCode;
use crate::test_fixtures::test_uri;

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

    let cfg = CfgSet::host_default();
    let analysis = analyse(
        DocumentInput::parse(B7_SRC, &uri, &cfg),
        EngineMode::Untraced,
    );
    let document = analysis.document();
    let (on_inside, on_inside_range) =
        constraint_at(document, B7_SRC, "GuardedFeaOn", INSIDE_GUARD);
    let (on_top, on_top_range) = constraint_at(document, B7_SRC, "GuardedFeaOn", TOP_LEVEL);
    let (off_inside, _) = constraint_at(document, B7_SRC, "GuardedFeaOff", INSIDE_GUARD);
    let (off_top, _) = constraint_at(document, B7_SRC, "GuardedFeaOff", TOP_LEVEL);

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
        .filter(|d| d.code == Some(LspDiagnosticCode::FeaNotEvaluated.into()))
        .map(|d| d.range)
        .collect();
    hinted.sort_by_key(range_key);
    let mut expected = vec![on_inside_range, on_top_range];
    expected.sort_by_key(range_key);
    assert_eq!(hinted, expected);
}

const FRESHNESS_SRC: &str = "structure G {
    param on : Bool = true
    let base = 1.0
    where on {
        let inner = base + 1.0
        let inner_next = inner + 1.0
    } else {
        let other = base + 2.0
    }
}";

/// Drives `freshness::freshness_diagnostics` directly, as its own tests in
/// `diagnostics/freshness.rs` do: no public route puts a cell in Failed or
/// Pending. `Engine::eval` records no cache entry for a guarded `let`, so
/// the states are seeded through the test-instrumentation cache seam.
#[test]
fn freshness_reports_a_guarded_member_of_the_active_arm_only() {
    let cfg = CfgSet::host_default();
    let analysis = analyse(
        DocumentInput::parse(FRESHNESS_SRC, &test_uri(), &cfg),
        EngineMode::Untraced,
    );
    let mut engine = reify_eval::Engine::new(
        SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        None,
    );
    let document = analysis.document().loaded_into(&mut engine);
    let _ = engine.eval(document.module());

    let node = |member: &str| NodeId::Value(ValueCellId::new("G", member));
    let cache = engine.cache_store_mut();
    for (version, member) in [(1, "inner"), (2, "inner_next"), (3, "other")] {
        cache.record_evaluation(
            node(member),
            CachedResult::Value(Value::Undef, DeterminacyState::Undetermined),
            VersionId(version),
            DependencyTrace::default(),
        );
    }
    assert!(cache.mark_failed(&node("inner"), ErrorRef::new("seeded")));
    assert!(cache.mark_pending(&node("inner_next")));
    assert!(cache.mark_failed(&node("other"), ErrorRef::new("seeded")));

    let check_result = engine
        .check_snapshot(document.module())
        .expect("snapshot after eval");
    let diagnostics =
        freshness_diagnostics(&engine, &document, &check_result.values, FRESHNESS_SRC);

    let (index, template) = document
        .module()
        .templates
        .iter()
        .enumerate()
        .find(|(_, t)| t.name == "G")
        .expect("fixture sanity: template G");
    let range_of = |member: &str| {
        let decl = template
            .all_value_cells()
            .find(|vc| vc.id.member == member)
            .unwrap_or_else(|| panic!("fixture sanity: no member {member}"));
        document.template_span_range(FRESHNESS_SRC, index, decl.span)
    };
    let ranges_coded = |code: LspDiagnosticCode| -> Vec<Range> {
        diagnostics
            .iter()
            .filter(|d| d.code == Some(code.into()))
            .map(|d| d.range)
            .collect()
    };

    assert_eq!(
        ranges_coded(LspDiagnosticCode::ComputationFailed),
        [range_of("inner")]
    );
    assert_eq!(
        ranges_coded(LspDiagnosticCode::ComputationPending),
        [range_of("inner_next")]
    );
    let other = range_of("other");
    assert!(
        diagnostics.iter().all(|d| d.range != other),
        "the else arm is inactive, so `other` gets no diagnostic: {diagnostics:#?}"
    );
}
