//! E2E tests for the typed mechanism-error seam (task 8835, S6 θ; PRD
//! `docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md` T11).
//!
//! The S6 before-image fixture builds one mechanism whose closing edge is
//! parented to `world()` and one that attaches a solid twice. Every errored
//! mechanism Map is classified through `reify_stdlib::MechanismError`, so each
//! error surfaces as its own coded `Severity::Error` diagnostic, on both
//! `Engine::eval` and `Engine::eval_cached`.
//!
//! The tests key on `DiagnosticCode`, not message text, except for the one
//! "closing edge parented to world()" substring that ties the diagnostic to the
//! fixture's cause.

use reify_core::{Diagnostic, DiagnosticCode, Severity, VersionId};
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

const FIXTURE: &str = include_str!("../../../../tests/prd-gate/fixtures/s6_mechanism_errors.ri");

/// The `Severity::Error` diagnostics in `diagnostics` that carry `code`.
fn errors_with_code(diagnostics: &[Diagnostic], code: DiagnosticCode) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.code == Some(code))
        .collect()
}

/// Assert the fixture's two errors each surface exactly once, coded.
fn assert_both_mechanism_errors_coded(path: &str, diagnostics: &[Diagnostic]) {
    let wpc = errors_with_code(diagnostics, DiagnosticCode::MechanismWorldParentedClosure);
    assert_eq!(
        wpc.len(),
        1,
        "{path} must emit exactly one MechanismWorldParentedClosure Error for the \
         world-parented closing edge; got {}.\nAll diagnostics: {diagnostics:#?}",
        wpc.len(),
    );
    assert!(
        wpc[0].message.contains("closing edge parented to world()"),
        "the MechanismWorldParentedClosure diagnostic must carry the error Map's message, \
         got {:?}",
        wpc[0].message,
    );

    let dup = errors_with_code(diagnostics, DiagnosticCode::MechanismDuplicateSolid);
    assert_eq!(
        dup.len(),
        1,
        "{path} must still emit exactly one MechanismDuplicateSolid Error for the \
         duplicate solid; got {}.\nAll diagnostics: {diagnostics:#?}",
        dup.len(),
    );
}

#[test]
fn eval_codes_world_parented_closure_and_keeps_duplicate_solid() {
    let compiled = bootstrap_parse_and_compile_with_stdlib(FIXTURE);
    let mut engine = make_simple_engine();
    let result = engine.eval(&compiled);

    assert_both_mechanism_errors_coded("Engine::eval", &result.diagnostics);
}

#[test]
fn eval_cached_codes_world_parented_closure_and_keeps_duplicate_solid() {
    let compiled = bootstrap_parse_and_compile_with_stdlib(FIXTURE);
    let mut engine = make_simple_engine();
    let result = engine.eval_cached(&compiled, VersionId(1));

    assert_both_mechanism_errors_coded("Engine::eval_cached", &result.eval_result.diagnostics);
}
