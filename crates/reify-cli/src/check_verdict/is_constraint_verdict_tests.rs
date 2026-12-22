//! [`is_constraint_verdict`] judges a diagnostic by its code alone: either
//! constraint-claim code makes it a verdict, whatever its message says.

use super::is_constraint_verdict;
use reify_core::{Diagnostic, DiagnosticCode};

#[test]
fn an_indeterminate_constraint_code_is_a_verdict() {
    let d = Diagnostic::warning("constraint P#constraint[1] indeterminate: undefined inputs: P.x")
        .with_code(DiagnosticCode::ConstraintIndeterminate);
    assert!(is_constraint_verdict(&d));
}

#[test]
fn a_violated_constraint_code_is_a_verdict_even_off_the_claim_grammar() {
    // The `evaluated to non-boolean value` error carries the violation code but
    // not the `constraint <subject> violated` wording.
    let d = Diagnostic::error("constraint P#constraint[0] evaluated to non-boolean value")
        .with_code(DiagnosticCode::ConstraintViolated);
    assert!(is_constraint_verdict(&d));
}

#[test]
fn another_code_is_not_a_verdict_even_in_the_claim_grammar() {
    let d = Diagnostic::error("constraint P#constraint[0] violated")
        .with_code(DiagnosticCode::MissingRequiredMember);
    assert!(!is_constraint_verdict(&d));
}

#[test]
fn an_uncoded_diagnostic_is_not_a_verdict_even_in_the_claim_grammar() {
    let d = Diagnostic::error("constraint P#constraint[0] violated");
    assert!(!is_constraint_verdict(&d));
}
