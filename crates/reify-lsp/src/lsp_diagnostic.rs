#[cfg(test)]
mod tests {
    use tower_lsp::lsp_types::{DiagnosticSeverity, NumberOrString, Position, Range};

    use super::{LspDiagnosticCode, lsp_diagnostic};

    #[test]
    fn lsp_diagnostic_publishes_reify_source_and_the_given_fields() {
        let range = Range::new(Position::new(3, 4), Position::new(5, 6));
        let d = lsp_diagnostic(
            DiagnosticSeverity::ERROR,
            Some(LspDiagnosticCode::ComputationFailed),
            range,
            "msg".to_string(),
        );
        assert_eq!(d.source.as_deref(), Some("reify"));
        assert_eq!(d.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(d.range, range);
        assert_eq!(d.message, "msg");
        assert_eq!(
            d.code,
            Some(NumberOrString::from(LspDiagnosticCode::ComputationFailed))
        );
        assert!(d.related_information.is_none());
        assert!(d.data.is_none());
        assert!(d.tags.is_none());
        assert!(d.code_description.is_none());
    }

    #[test]
    fn a_codeless_diagnostic_carries_no_code() {
        let d = lsp_diagnostic(
            DiagnosticSeverity::WARNING,
            None,
            Range::default(),
            "msg".to_string(),
        );
        assert!(d.code.is_none());
        assert_eq!(d.source.as_deref(), Some("reify"));
    }

    /// The client-visible wire values that editor filters match on: the one
    /// place a test spells them.
    #[test]
    fn each_lsp_code_publishes_its_wire_string() {
        let table = [
            (LspDiagnosticCode::ComputationFailed, "computation-failed"),
            (LspDiagnosticCode::ComputationPending, "computation-pending"),
            (LspDiagnosticCode::FeaNotEvaluated, "fea-not-evaluated"),
            (
                LspDiagnosticCode::EvalSkippedUnrepresentableCell,
                "EvalSkippedUnrepresentableCell",
            ),
        ];
        for (code, wire) in table {
            assert_eq!(code.as_str(), wire);
            assert_eq!(
                NumberOrString::from(code),
                NumberOrString::String(wire.to_string())
            );
        }
    }
}
