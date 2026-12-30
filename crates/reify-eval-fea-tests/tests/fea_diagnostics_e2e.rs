//! End-to-end integration tests for FEA diagnostic mapping (task 2929).
//!
//! Tests the full `.ri` → bootstrap_parse_and_compile_with_stdlib → make_simple_engine
//! → register_compute_fns → engine.eval pipeline for each diagnostic fixture.
//!
//! Strategy (per plan):
//!   - Fixtures that are `.ri`-triggerable (no-loads, no-supports, thin-body,
//!     and an exhausted CG cap: `fea_cg_cap_exhausted.ri` with its
//!     `fea_cg_cap_sufficient.ri` control, task 8244) are tested e2e against
//!     the assembled eval harness.
//!   - Singular/degenerate meshes are covered by solver-side classifier unit
//!     tests in reify-solver-elastic/src/diagnostics.rs and conversion unit
//!     tests in reify-eval/src/compute_targets/fea_diagnostics.rs.
//!
//! Convention (matching solve_elastic_static_e2e.rs):
//!   - Never assert spans or labels.
//!   - Assert: severity + code + key message substring.
//!
//! Deliberate exception (task 4089 / PRD B10): the
//! `under_constrained_present_but_unhonored_support_emits_labeled_warning`
//! test below DOES assert on `d.labels` — it is the one fixture whose whole
//! purpose is pinning the new per-Support `.ri` source-span provenance
//! (`@@source_span` overlay, `reify-ir` value.rs) threaded end-to-end through
//! the elastic-static trampoline. All other tests in this file keep the
//! original span/label-free convention.

use reify_core::{DiagnosticCode, Severity};
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

// ── step-5: RED — no-loads fixture ───────────────────────────────────────────
//
// Fails until step-6 wires the no-loads detection in the trampoline.
//
// (step-6 GREEN is done; this test now passes.)

/// No-loads fixture: a structure with a FixedSupport but zero loads.
///
/// Expects:
/// - No `Severity::Error` diagnostics.
/// - Exactly one `Severity::Warning` diagnostic with
///   `code == Some(DiagnosticCode::FeaNoLoads)` and message containing "No loads".
#[test]
fn no_loads_fixture_emits_fea_no_loads_warning() {
    let source = include_str!("fixtures/fea_no_loads.ri");
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);

    // No error-severity diagnostics.
    let errors: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics from no-loads fixture, got: {:#?}",
        errors
    );

    // Exactly one FeaNoLoads warning with the expected message substring.
    let fea_no_loads: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning && d.code == Some(DiagnosticCode::FeaNoLoads))
        .collect();
    assert_eq!(
        fea_no_loads.len(),
        1,
        "expected exactly one FeaNoLoads warning, got {}: {:#?}",
        fea_no_loads.len(),
        eval_result.diagnostics
    );
    assert!(
        fea_no_loads[0].message.contains("No loads"),
        "FeaNoLoads message must contain 'No loads', got: {}",
        fea_no_loads[0].message
    );
}

// ── step-7: RED — no-supports fixture ────────────────────────────────────────
//
// Fails until step-8 wires the under-constrained detection in the trampoline.

/// No-supports fixture: a structure with a PointLoad but an EMPTY supports list.
///
/// Expects:
/// - No `Severity::Error` diagnostics (the root face is auto-clamped by the
///   cantilever model so the solve still returns an ElasticResult).
/// - Exactly one `Severity::Warning` diagnostic with
///   `code == Some(DiagnosticCode::FeaUnderConstrained)` and message containing
///   "supports".
#[test]
fn no_supports_fixture_emits_fea_under_constrained_warning() {
    let source = include_str!("fixtures/fea_no_supports.ri");
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);

    // No error-severity diagnostics (the cantilever still solves via auto-clamp).
    let errors: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics from no-supports fixture, got: {:#?}",
        errors
    );

    // Exactly one FeaUnderConstrained warning with the expected message substring.
    let under_constrained: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| {
            d.severity == Severity::Warning && d.code == Some(DiagnosticCode::FeaUnderConstrained)
        })
        .collect();
    assert_eq!(
        under_constrained.len(),
        1,
        "expected exactly one FeaUnderConstrained warning, got {}: {:#?}",
        under_constrained.len(),
        eval_result.diagnostics
    );
    assert!(
        under_constrained[0].message.contains("supports"),
        "FeaUnderConstrained message must contain 'supports', got: {}",
        under_constrained[0].message
    );

    // task 4089 regression guard: the empty-supports branch has no support
    // entity to reference, so it must keep emitting span=None (no label) even
    // now that the present-but-unhonored-support branch (below) attaches one.
    assert!(
        under_constrained[0].labels.is_empty(),
        "empty-supports FeaUnderConstrained must carry NO label (span stays None), got: {:#?}",
        under_constrained[0].labels
    );
}

// ── task 4089 step-9: RED — under-constrained PRESENT-but-unhonored support
//    (B10) e2e ────────────────────────────────────────────────────────────
//
// Fails until step-10 confirms the end-to-end wiring (step-8 already wires
// the trampoline; this test pins the full parse → compile → eval pipeline
// threads the FixedSupport's `.ri` construction-site span through into the
// emitted diagnostic's label).

/// Under-constrained-support fixture: a structure with a PointLoad and a
/// single PRESENT `FixedSupport(target: face(body, "tip"))` — a non-root selector the
/// synthetic cantilever auto-clamp does not honor.
///
/// Expects:
/// - No `Severity::Error` diagnostics (the root face is still auto-clamped by
///   the cantilever model so the solve still returns an ElasticResult).
/// - Exactly one `Severity::Warning` diagnostic with
///   `code == Some(DiagnosticCode::FeaUnderConstrained)` and message
///   containing "supports".
/// - Exactly one `DiagnosticLabel` whose span start falls within the
///   fixture's `FixedSupport(target: face(body, "tip"))` construction-site location —
///   i.e. the offending support's `.ri` source span (task 4089 / PRD B10).
#[test]
fn under_constrained_present_but_unhonored_support_emits_labeled_warning() {
    let source = include_str!("fixtures/fea_under_constrained_support.ri");
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);

    // No error-severity diagnostics (the cantilever still solves via auto-clamp).
    let errors: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics from under-constrained-support fixture, got: {:#?}",
        errors
    );

    // Exactly one FeaUnderConstrained warning with the expected message substring.
    let under_constrained: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| {
            d.severity == Severity::Warning && d.code == Some(DiagnosticCode::FeaUnderConstrained)
        })
        .collect();
    assert_eq!(
        under_constrained.len(),
        1,
        "expected exactly one FeaUnderConstrained warning, got {}: {:#?}",
        under_constrained.len(),
        eval_result.diagnostics
    );
    assert!(
        under_constrained[0].message.contains("supports"),
        "FeaUnderConstrained message must contain 'supports', got: {}",
        under_constrained[0].message
    );

    // Exactly one label, referencing the offending FixedSupport's `.ri` span.
    let labels = &under_constrained[0].labels;
    assert_eq!(
        labels.len(),
        1,
        "present-but-unhonored-support FeaUnderConstrained must carry exactly one label, got: {:#?}",
        labels
    );

    // The offending support's construction-site location: from the start of
    // the `FixedSupport` callee name through the end of its ctor call
    // (`FixedSupport(target: face(body, "tip"))`). Search for the exact ctor-call text
    // (not the bare word "FixedSupport"), which also appears earlier in this
    // fixture's doc-comment prose — a bare-word search would match that
    // comment instead of the actual `let mount = FixedSupport(target: face(body, "tip"))`
    // construction site.
    let ctor_call_text = "FixedSupport(target: face(body, \"tip\"))";
    let offset = source
        .find(ctor_call_text)
        .expect("fixture must contain the FixedSupport ctor call site") as u32;
    let ctor_end = offset + ctor_call_text.len() as u32;

    let span = labels[0].span;
    assert!(
        span.start >= offset && span.start <= ctor_end,
        "label span.start ({}) must fall within the FixedSupport ctor call's \
         source location [{}, {}], got span: {:?}",
        span.start,
        offset,
        ctor_end,
        span
    );
}

// ── step-9: RED — thin-body fixture ──────────────────────────────────────────
//
// Fails (thin_body_fixture test) until step-10 wires thin_body_advisory.
// The cantilever_smoke guard passes even before step-10 (no FeaThinBody emitted).

/// Thin-body fixture: plate with aspect ratio ≈ 100 (1000mm × 1000mm × 10mm).
///
/// Expects:
/// - Exactly one `Severity::Warning` diagnostic with
///   `code == Some(DiagnosticCode::FeaThinBody)` and message referencing
///   "element_order" (part of the actionable text from the triage table).
#[test]
fn thin_body_fixture_emits_fea_thin_body_warning() {
    let source = include_str!("fixtures/fea_thin_body.ri");
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);

    let thin_body: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning && d.code == Some(DiagnosticCode::FeaThinBody))
        .collect();
    assert_eq!(
        thin_body.len(),
        1,
        "expected exactly one FeaThinBody warning, got {}: {:#?}",
        thin_body.len(),
        eval_result.diagnostics
    );
    assert!(
        thin_body[0].message.contains("element_order"),
        "FeaThinBody message must reference 'element_order', got: {}",
        thin_body[0].message
    );
}

/// Standard cantilever (ratio = max_dim/min_dim = 1.0m/0.1m = 10, exactly at
/// threshold) must NOT trigger FeaThinBody — the advisory fires only when ratio
/// STRICTLY exceeds the threshold.
#[test]
fn cantilever_smoke_does_not_emit_fea_thin_body() {
    let source = include_str!("../../../examples/fea_cantilever_smoke.ri");
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);

    let thin_body: Vec<_> = eval_result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaThinBody))
        .collect();
    assert!(
        thin_body.is_empty(),
        "standard cantilever (ratio=10, at threshold) must not emit FeaThinBody, got: {:#?}",
        thin_body
    );
}

// ── task 8244: the user's CG cap is honored, and exhausting it fails ────────

/// `engine.check` of a CG-cap fixture under the registered trampoline.
fn check_cg_cap_fixture(source: &str) -> reify_eval::CheckResult {
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine.check(&compiled)
}

/// The cantilever needs about 718 CG iterations; `max_iter: 50` on the
/// iterative tier must fail the solve with one E_FEA_CG_CAP_EXHAUSTED Error, leave the
/// result cell without an ElasticResult and the stress constraint undecided.
#[test]
fn an_exhausted_cg_cap_fails_the_solve_and_leaves_its_constraint_undecided() {
    let check = check_cg_cap_fixture(include_str!("fixtures/fea_cg_cap_exhausted.ri"));

    let errors: Vec<_> = check
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let [error] = errors.as_slice() else {
        panic!("expected exactly one Error, got: {:#?}", check.diagnostics);
    };
    assert_eq!(error.code, Some(DiagnosticCode::FeaCgCapExhausted), "{error:#?}");
    for needle in ["E_FEA_CG_CAP_EXHAUSTED", "50/50"] {
        assert!(
            error.message.contains(needle),
            "the cap Error must contain {needle:?}, got: {}",
            error.message
        );
    }

    let result = check
        .values
        .get(&reify_core::ValueCellId::new("FeaCgCapExhausted", "result"));
    assert!(
        !matches!(result, Some(reify_ir::Value::StructureInstance(_))),
        "a refused solve must not leave an ElasticResult, got: {result:?}"
    );

    assert!(
        !check.constraint_results.is_empty(),
        "the stress constraint must be checked"
    );
    for entry in &check.constraint_results {
        assert_eq!(
            entry.satisfaction,
            reify_ir::Satisfaction::Indeterminate,
            "constraint {:?} reads the refused result and must stay undecided",
            entry.id
        );
    }
}

/// The same cantilever under `max_iter: 5000` converges within the cap on the
/// iterative tier, spending more iterations than the exhausted fixture's 50.
/// The fixture names no tier, so the test adds it.
#[test]
fn a_sufficient_cg_cap_converges_within_it() {
    const OPTIONS: &str = "ElasticOptions(max_iter: 5000)\n";
    let fixture = include_str!("fixtures/fea_cg_cap_sufficient.ri");
    assert_eq!(fixture.matches(OPTIONS).count(), 1, "one options call");
    let check = check_cg_cap_fixture(&fixture.replace(
        OPTIONS,
        "ElasticOptions(max_iter: 5000, linear_solver: LinearSolver.Iterative)\n",
    ));

    let errors: Vec<_> = check
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "expected no Error, got: {errors:#?}");

    let Some(reify_ir::Value::StructureInstance(result)) = check
        .values
        .get(&reify_core::ValueCellId::new("FeaCgCapSufficient", "result"))
    else {
        panic!("expected an ElasticResult in FeaCgCapSufficient.result");
    };
    assert_eq!(
        result.fields.get(&"converged".to_string()),
        Some(&reify_ir::Value::Bool(true))
    );
    match result.fields.get(&"iterations".to_string()) {
        Some(reify_ir::Value::Int(n)) => assert!(
            50 < *n && *n <= 5000,
            "iterations {n} must exceed the exhausted cap 50 and fit under 5000"
        ),
        other => panic!("iterations must be an Int, got {other:?}"),
    }
}
