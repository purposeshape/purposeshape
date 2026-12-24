//! The two diagnostics a shift-honouring eigensolve emits, one canonical
//! template each, shared by `solver::buckling` and `modal_analysis` so their
//! wording cannot drift.
//!
//! The canonical forms are defined on `reify_core::DiagnosticCode::ShiftSkippedModes`
//! and `reify_core::DiagnosticCode::ShiftAtEigenvalue`.

use reify_core::{Diagnostic, DiagnosticCode};

/// `W_ShiftSkippedModes`: the result is a window around `sigma`, not the bottom
/// of the spectrum. Pass the σ the solve actually used (`EigenSolverResult::shift`).
/// The template's optional count is omitted, which is correct on every path.
pub(crate) fn shift_skipped_modes_warning(sigma: f64) -> Diagnostic {
    Diagnostic::warning(format!(
        "W_ShiftSkippedModes: the shift sigma = {sigma} skipped mode(s) nearer \
         zero than the window it returned; the result is a window around \
         sigma, not the bottom of the spectrum"
    ))
    .with_code(DiagnosticCode::ShiftSkippedModes)
}

/// `E_ShiftAtEigenvalue`: the eigensolver's singular-shift failure at `sigma`,
/// so the author must move σ. The message does not restate the honesty limit on
/// [`reify_solver_elastic::ShiftInvertFailure::ShiftAtEigenvalue`] (#7617).
pub(crate) fn shift_at_eigenvalue_error(sigma: f64) -> Diagnostic {
    Diagnostic::error(format!(
        "E_ShiftAtEigenvalue: the shift sigma = {sigma} lies on an \
         eigenvalue of the pencil, so K − sigma·B is singular; move \
         sigma off the eigenvalue"
    ))
    .with_code(DiagnosticCode::ShiftAtEigenvalue)
}

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, Severity};

    use super::{shift_at_eigenvalue_error, shift_skipped_modes_warning};

    #[test]
    fn the_skipped_modes_warning_is_coded_and_names_sigma() {
        let diag = shift_skipped_modes_warning(2.5);
        assert_eq!(diag.severity, Severity::Warning);
        assert_eq!(diag.code, Some(DiagnosticCode::ShiftSkippedModes));
        assert!(
            diag.message.starts_with("W_ShiftSkippedModes:"),
            "{}",
            diag.message
        );
        assert!(diag.message.contains("2.5"), "{}", diag.message);
    }

    #[test]
    fn the_shift_at_eigenvalue_error_is_coded_and_names_sigma() {
        let diag = shift_at_eigenvalue_error(-3.25);
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(diag.code, Some(DiagnosticCode::ShiftAtEigenvalue));
        assert!(
            diag.message.starts_with("E_ShiftAtEigenvalue:"),
            "{}",
            diag.message
        );
        assert!(diag.message.contains("-3.25"), "{}", diag.message);
    }
}
