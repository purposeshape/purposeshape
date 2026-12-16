use super::*;

use reify_core::SourceSpan;
use reify_ir::CompiledExprKind;

/// `make_poison_literal` pushes the supplied `Diagnostic` into the vec and
/// returns `CompiledExpr::literal(Value::Undef, Type::Error)`.
///
/// Verifies the new by-construction invariant: the helper is responsible for
/// the push, so callers no longer need the `let n = diagnostics.len()` /
/// `diagnostics.push(...)` / `make_poison_literal(diagnostics, n)` pattern.
#[test]
fn make_poison_literal_pushes_error_diagnostic_and_returns_poison_literal() {
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let result = make_poison_literal(
        &mut diagnostics,
        Diagnostic::error("root cause")
            .with_label(DiagnosticLabel::new(SourceSpan::prelude(), "here")),
    );
    // Diagnostic was pushed internally.
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[0].message, "root cause");
    // Returned expr is the poison literal.
    assert_eq!(result.result_type, Type::Error);
    assert!(
        matches!(result.kind, CompiledExprKind::Literal(_)),
        "expected Literal kind, got: {:?}",
        result.kind
    );
}

/// `make_poison_literal` fires the `debug_assert!` when given a diagnostic
/// whose severity is not `Severity::Error`.
///
/// The new API enforces the "push paired with poison" invariant by
/// construction: the helper itself pushes, so the only check left is that
/// callers don't accidentally pass a Warning or Info diagnostic.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "severity")]
fn make_poison_literal_panics_with_non_error_severity_diagnostic() {
    make_poison_literal(&mut vec![], Diagnostic::warning("not an error"));
}

/// `make_poison_type` pushes the supplied `Diagnostic` into the vec and
/// returns `Type::Error`.
///
/// Mirrors `make_poison_literal_pushes_error_diagnostic_and_returns_poison_literal`
/// for the parallel `make_poison_type` helper so both helpers have explicit
/// positive-behavior coverage.
#[test]
fn make_poison_type_pushes_error_diagnostic_and_returns_type_error() {
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let result = make_poison_type(
        &mut diagnostics,
        Diagnostic::error("ICE: no bounds")
            .with_label(DiagnosticLabel::new(SourceSpan::prelude(), "here")),
    );
    // Diagnostic was pushed internally.
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[0].message, "ICE: no bounds");
    // Returned type is the poison sentinel.
    assert_eq!(result, Type::Error);
}

/// `make_poison_type` fires the `debug_assert!` when given a diagnostic
/// whose severity is not `Severity::Error`.
///
/// Mirrors `make_poison_literal_panics_with_non_error_severity_diagnostic`
/// for the Type helper so both helpers have explicit panic-contract coverage.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "severity")]
fn make_poison_type_panics_with_non_error_severity_diagnostic() {
    let _ = make_poison_type(&mut vec![], Diagnostic::info("wrong severity"));
}
