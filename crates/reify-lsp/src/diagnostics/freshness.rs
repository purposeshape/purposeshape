//! Freshness diagnostics for Pending and Failed cells (arch §7.1, §9.2).

use reify_ir::Freshness;
use tower_lsp::lsp_types;

use crate::analysis::CompiledDocument;
use crate::lsp_diagnostic::{LspDiagnosticCode, lsp_diagnostic};

/// Freshness diagnostics for Pending and Failed cells (arch §7.1, §9.2).
///
/// Final → no emission (success state, no diagnostic by definition).
/// Intermediate → no emission (transient progress; arch §7.2 "naturally quiets";
///   not actionable in an editor — LSP diagnostics are for states users can act on).
/// Pending → WARNING with code [`LspDiagnosticCode::ComputationPending`] (upstream dependency failed).
///   The message includes the chain-root cell name when known, e.g.
///   "computation pending: upstream dependency failed (because Bracket.volume failed)".
///   Falls back to the static string when pending_cause is None (bulk mark_pending
///   paths that intentionally omit a cause; see
///   `reify_eval::cache::CacheStore::mark_pending`).
/// Failed → ERROR with code [`LspDiagnosticCode::ComputationFailed`] (this cell's computation broke).
///
/// A `where`/`else` member is walked while `guard_values` selects its arm.
///
/// Constraint violations are intentionally NOT emitted here — they route through
/// `Satisfaction::Violated` (arch §9.3), not `Freshness::Failed`. The separation
/// regression test `constraint_violation_does_not_produce_computation_failed` pins this.
pub(super) fn freshness_diagnostics(
    engine: &reify_eval::Engine,
    document: &CompiledDocument,
    guard_values: &reify_ir::ValueMap,
    source: &str,
) -> Vec<lsp_types::Diagnostic> {
    // Iterate the compiled templates Vec directly (not a HashMap) so diagnostic
    // ordering is deterministic — same compile-defined cell order on every call.
    // Using a HashMap would yield entries in unstable order, causing flapping in
    // snapshot tests and non-deterministic output for the user.
    let mut diagnostics = Vec::new();
    for (template_index, template) in document.module().templates.iter().enumerate() {
        for vc in template.active_value_cells(guard_values) {
            match engine.freshness(&reify_eval::cache::NodeId::Value(vc.id.clone())) {
                Freshness::Failed { error } => {
                    let range = document.template_span_range(source, template_index, vc.span);
                    diagnostics.push(lsp_diagnostic(
                        lsp_types::DiagnosticSeverity::ERROR,
                        Some(LspDiagnosticCode::ComputationFailed),
                        range,
                        format!("computation failed: {}", error.message()),
                    ));
                }
                Freshness::Pending { .. } => {
                    let range = document.template_span_range(source, template_index, vc.span);
                    // O(1) HashMap lookup on NodeCache::pending_cause. When the
                    // cause is present we embed it in the message so the user sees
                    // which upstream cell failed. Falls back to the historic static
                    // string when None (the bulk path,
                    // `reify_eval::cache::CacheStore::mark_pending`, records no cause).
                    let cause =
                        engine.pending_cause(&reify_eval::cache::NodeId::Value(vc.id.clone()));
                    let message = match cause {
                        Some(node) => format!(
                            "computation pending: upstream dependency failed (because {} failed)",
                            node
                        ),
                        None => "computation pending: upstream dependency failed".to_string(),
                    };
                    diagnostics.push(lsp_diagnostic(
                        lsp_types::DiagnosticSeverity::WARNING,
                        Some(LspDiagnosticCode::ComputationPending),
                        range,
                        message,
                    ));
                }
                Freshness::Final | Freshness::Intermediate { .. } => {
                    // No diagnostic — Final is success, Intermediate is transient (arch §7.2).
                }
            }
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use reify_compiler::cfg::CfgSet;
    use reify_core::ValueCellId;
    use tower_lsp::lsp_types::DiagnosticSeverity;

    use super::*;
    use crate::analysis::{DocumentInput, EngineMode, analyse, new_engine};
    use crate::test_fixtures::test_uri;

    /// Helper: compile `source` the way production does and evaluate it on a
    /// trampoline-free engine twice:
    ///   1. Cold eval (all cells → Final).
    ///   2. Eval with a forced panic on `cell_id` (cell → Failed; cells that
    ///      depend on it → Pending via §9.2 propagation).
    ///
    /// A Failed or Pending cell is unreachable through the public pipeline
    /// (`EvalState::new` registers no trampoline that could fail), so the
    /// freshness tests drive [`freshness_diagnostics`] on this engine
    /// directly.
    ///
    /// `Engine::set_panic_on_eval` needs reify-eval's `test-instrumentation`
    /// feature, enabled by reify-lsp's `[dev-dependencies]`.
    #[cfg(any(test, feature = "test-support"))]
    fn build_engine_with_failed_cell(
        source: &str,
        cell_id: ValueCellId,
    ) -> (reify_eval::Engine, CompiledDocument) {
        let analysis = analyse(
            DocumentInput::parse(source, &test_uri(), &CfgSet::host_default()),
            EngineMode::Untraced,
        );

        let mut engine = new_engine(EngineMode::Untraced);
        let document = analysis.document().loaded_into(&mut engine);

        // Pass 1: cold eval — initialises the cache (all cells → Final).
        let _ = engine.eval(document.module());

        // Inject forced panic and run a second full eval.
        engine.set_panic_on_eval(cell_id);
        let _ = engine.eval(document.module());
        // After pass 2: `cell_id` is Failed; its dependents are Pending.

        (engine, document)
    }

    /// Helper: [`freshness_diagnostics`] over `engine`'s evaluated state, with the
    /// guard valuation taken from the engine's snapshot values.
    #[cfg(any(test, feature = "test-support"))]
    fn freshness_diagnostics_after_eval(
        engine: &reify_eval::Engine,
        document: &CompiledDocument,
        source: &str,
    ) -> Vec<lsp_types::Diagnostic> {
        let guard_values = engine
            .check_snapshot(document.module())
            .expect("snapshot after eval")
            .values;
        freshness_diagnostics(engine, document, &guard_values, source)
    }

    /// (a) [`freshness_diagnostics`] must emit an ERROR diagnostic with
    /// code [`LspDiagnosticCode::ComputationFailed`] for a cell whose freshness is Failed
    /// (forced-panic via test-instrumentation).
    #[cfg(any(test, feature = "test-support"))]
    #[test]
    fn freshness_diagnostics_emits_failed_diagnostic_for_failed_cell() {
        // Force `Bracket.volume` (the only `let` in bracket_source) to fail.
        let volume_id = ValueCellId::new("Bracket", "volume");
        let source = reify_test_support::bracket_source();
        let (engine, document) = build_engine_with_failed_cell(source, volume_id.clone());

        let diagnostics = freshness_diagnostics_after_eval(&engine, &document, source);

        let failed_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.code == Some(LspDiagnosticCode::ComputationFailed.into()))
            .collect();

        assert!(
            !failed_diags.is_empty(),
            "expected at least one 'computation-failed' ERROR diagnostic (got 0); \
             all diagnostics: {:#?}",
            diagnostics
        );

        // Pin that Bracket.volume's source span is among the failed diagnostics,
        // read off the compiled module rather than hardcoded (a line number
        // would drift if bracket_source changes, and stdlib templates may add
        // extra let cells in the future).
        let volume_span = document
            .module()
            .templates
            .iter()
            .flat_map(|t| t.value_cells.iter())
            .find(|vc| vc.id == volume_id)
            .map(|vc| vc.span)
            .expect("Bracket.volume cell must be present in compiled bracket_source");
        let volume_range = crate::convert::span_to_range(source, volume_span);

        let covers_volume = failed_diags.iter().any(|d| d.range == volume_range);
        assert!(
            covers_volume,
            "expected a 'computation-failed' diagnostic anchored at Bracket.volume's range \
             ({:?}); failed diagnostics: {:#?}",
            volume_range, failed_diags
        );
        assert_eq!(
            failed_diags
                .iter()
                .find(|d| d.range == volume_range)
                .unwrap()
                .severity,
            Some(DiagnosticSeverity::ERROR),
            "computation-failed diagnostic for Bracket.volume must have ERROR severity"
        );
    }

    /// (b) [`freshness_diagnostics`] must emit at least one WARNING diagnostic
    /// with code [`LspDiagnosticCode::ComputationPending`] for a cell that is Pending because its
    /// upstream dependency failed (Failed leaf → Pending consumer, arch §9.2).
    ///
    /// Setup: use a custom let-chain source (`S.base` → `S.derived`) so that
    /// `set_panic_on_eval(S.base)` (a let cell) causes `S.base` to fail and
    /// `S.derived` to become Pending.
    ///
    /// Note: `set_panic_on_eval` only affects `let` cells (evaluated in the
    /// let-binding evaluation loop) — not `param` cells.  Hence we use a
    /// dedicated let-chain source rather than bracket_source (where `width` is
    /// a param and would not be affected by `set_panic_on_eval`).
    #[cfg(any(test, feature = "test-support"))]
    #[test]
    fn freshness_diagnostics_emits_pending_diagnostic_for_pending_cell() {
        // Source with a let-chain: S.derived depends on S.base.
        // Forcing S.base (a let) to fail makes S.derived Pending (arch §9.2).
        let source = "structure S {\n    let base = 1.0\n    let derived = base + 1.0\n}";
        let base_id = ValueCellId::new("S", "base");
        let (engine, document) = build_engine_with_failed_cell(source, base_id);

        let diagnostics = freshness_diagnostics_after_eval(&engine, &document, source);

        let pending_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.code == Some(LspDiagnosticCode::ComputationPending.into()))
            .collect();

        assert!(
            !pending_diags.is_empty(),
            "expected at least one 'computation-pending' WARNING diagnostic \
             (S.derived is Pending because S.base failed), \
             got zero; all diagnostics: {:#?}",
            diagnostics
        );
        for d in &pending_diags {
            assert_eq!(
                d.severity,
                Some(DiagnosticSeverity::WARNING),
                "computation-pending diagnostic must have WARNING severity, got {:?}",
                d.severity
            );
        }
    }

    /// (b2) The `computation-pending` diagnostic message must embed the upstream
    /// cell name (e.g. `"S.base"`) so the user sees which dependency failed.
    ///
    /// Setup is identical to the sibling test above: `S.base` → `S.derived`
    /// let-chain; force `S.base` Failed; `S.derived` becomes Pending.
    ///
    /// Asserts:
    ///   (i)   at least one `computation-pending` diagnostic exists.
    ///   (ii)  its `message` starts with the static prefix
    ///         `"computation pending: upstream dependency failed"` (backward-
    ///         compatible prefix that editor integrations may match on).
    ///   (iii) its `message` contains the parenthesized suffix
    ///         `"(because S.base failed)"` — pinning the exact user-visible
    ///         wording the enrichment introduces.
    #[cfg(any(test, feature = "test-support"))]
    #[test]
    fn pending_diagnostic_message_includes_upstream_cell_name() {
        // Same let-chain source and setup as the sibling pending-diagnostic test.
        let source = "structure S {\n    let base = 1.0\n    let derived = base + 1.0\n}";
        let base_id = ValueCellId::new("S", "base");
        let (engine, document) = build_engine_with_failed_cell(source, base_id);

        let diagnostics = freshness_diagnostics_after_eval(&engine, &document, source);

        let pending_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.code == Some(LspDiagnosticCode::ComputationPending.into()))
            .collect();

        // (i) At least one pending diagnostic must exist.
        assert!(
            !pending_diags.is_empty(),
            "expected at least one 'computation-pending' diagnostic \
             (S.derived is Pending because S.base failed); \
             got zero; all diagnostics: {:#?}",
            diagnostics
        );

        for d in &pending_diags {
            // (ii) Prefix must be preserved for backward compatibility.
            assert!(
                d.message
                    .starts_with("computation pending: upstream dependency failed"),
                "computation-pending message must start with the static prefix; \
                 got: {:?}",
                d.message
            );

            // (iii) The parenthesized "(because S.base failed)" suffix must appear
            //       in the message — pins the exact wording the enrichment introduces.
            assert!(
                d.message.contains("(because S.base failed)"),
                "computation-pending message must contain \"(because S.base failed)\" \
                 (parenthesized upstream cell name); got: {:?}",
                d.message
            );
        }
    }
}
