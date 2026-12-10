#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, Severity};

    use super::{shift_at_eigenvalue_error, shift_skipped_modes_warning};

    #[test]
    fn the_skipped_modes_warning_is_coded_and_names_sigma() {
        let diag = shift_skipped_modes_warning(2.5);
        assert_eq!(diag.severity, Severity::Warning);
        assert_eq!(diag.code, Some(DiagnosticCode::ShiftSkippedModes));
        assert!(diag.message.starts_with("W_ShiftSkippedModes:"), "{}", diag.message);
        assert!(diag.message.contains("2.5"), "{}", diag.message);
    }

    #[test]
    fn the_shift_at_eigenvalue_error_is_coded_and_names_sigma() {
        let diag = shift_at_eigenvalue_error(-3.25);
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(diag.code, Some(DiagnosticCode::ShiftAtEigenvalue));
        assert!(diag.message.starts_with("E_ShiftAtEigenvalue:"), "{}", diag.message);
        assert!(diag.message.contains("-3.25"), "{}", diag.message);
    }
}
