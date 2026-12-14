//! The LSP's reporting of `reify-eval`'s eval-readiness answer,
//! [`reify_eval::first_unrepresentable_cell`].
//!
//! Both LSP production entry points,
//! [`crate::diagnostics::compute_diagnostics_with_state`] and
//! `crate::analysis::AnalysisContext::from_parsed`, ask [`skip_reason`]
//! immediately before they would hand a compiled module to the engine, and skip
//! their eval/check pass when it answers `Some`. This contains the
//! unrepresentable-value-cell panic whose root cause is task **#6851**'s; the
//! module is that task's caller-side "fix-site 2", scoped to `reify-lsp`.
//! `reify-eval` owns the question; what this module owns is how the LSP tells
//! the user and the server log that it skipped eval.

use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use reify_core::ContentHash;
use reify_eval::UnrepresentableCell;
use tower_lsp::lsp_types;

/// Fingerprint of the last skip reported to the server log.
///
/// Log throttling, not state: a document left in the guarded state is
/// re-compiled on every keystroke AND on every hover / completion /
/// goto-definition / document-symbols request (`server.rs` builds a fresh
/// `AnalysisContext` per request), so an unthrottled line per call makes the
/// very files that most need a legible log the least legible ones. Zero is
/// both the initial value and "nothing reported yet"; a first skip whose
/// fingerprint is genuinely zero costs one log line, once, in 2^-64 of cases.
static LAST_REPORTED_SKIP: AtomicU64 = AtomicU64::new(0);

/// Why the eval/check pass was skipped for a document, and the ONE place that
/// renders that reason for a human — server log and editor alike.
///
/// The two production entry points hold two different return types and so
/// keep two different early-return bodies, but the reason they return early
/// is one thing and is spelled once here. Before this type the predicate call
/// and a character-for-character identical two-line `eprintln!` were
/// triplicated across `compute_diagnostics_with_state`, `compute_diagnostics`
/// and `AnalysisContext::from_parsed`, with the shared wording enforced only
/// by convention.
pub(crate) struct SkippedEval {
    cell: UnrepresentableCell,
}

impl SkippedEval {
    /// The offending cell, phrased once for both audiences.
    fn cell_description(&self) -> String {
        format!(
            "value cell `{}` has unrepresentable cell_type {:?}",
            self.cell.id, self.cell.cell_type
        )
    }

    /// The EDITOR-visible half of the report: a file-level Warning saying the
    /// document lost its eval pass.
    ///
    /// Without it the guard degrades mutely on the shapes that carry no
    /// compile diagnostic of their own. The two such shapes are named in
    /// [`skip_reason`]'s "## Blast radius" section — a
    /// generic structure merely DECLARED, and an explicit
    /// `Bearing<GasketSeal>()` instantiation — and both were measured
    /// compile-CLEAN while their graphs carry a `TypeParam` cell. On those
    /// inputs "the compile-stage `E_AUTO_TYPE_PARAM_*` error is still the
    /// actionable signal" is simply false: there is no such error, so every
    /// eval-time diagnostic, every constraint result and (via the same guard
    /// in `AnalysisContext::from_parsed`) every hover/completion computed
    /// value would vanish for the whole document with nothing but a line on
    /// the server's stderr. Pinned by
    /// `crate::diagnostics::tests::compile_clean_unrepresentable_graph_is_contained_and_reported`.
    ///
    /// Range is the start of the document, matching `convert_diagnostic`'s
    /// own fallback for a label-less diagnostic: the offender is a value cell
    /// in the evaluation graph, which carries no source span here.
    ///
    /// Warning, not Error: the file may be perfectly valid `.ri` that the
    /// compiler accepted, and the LSP is reporting its own reduced service
    /// rather than a defect in the source.
    pub(crate) fn diagnostic(&self) -> lsp_types::Diagnostic {
        lsp_types::Diagnostic {
            range: lsp_types::Range {
                start: lsp_types::Position::new(0, 0),
                end: lsp_types::Position::new(0, 0),
            },
            severity: Some(lsp_types::DiagnosticSeverity::WARNING),
            code: Some(lsp_types::NumberOrString::String(
                "EvalSkippedUnrepresentableCell".to_string(),
            )),
            message: format!(
                "constraint checking and computed values are unavailable for this \
                 file: {} — that type has no runtime value (typically an unresolved \
                 generic type parameter), so evaluation was skipped rather than fed \
                 a graph it cannot evaluate (task #6851)",
                self.cell_description()
            ),
            source: Some("reify".to_string()),
            ..Default::default()
        }
    }

    /// The SERVER-LOG half: one line per distinct (document content,
    /// offending cell), so a document parked in the guarded state does not
    /// emit a line per keystroke and per hover.
    ///
    /// Still `eprintln!` rather than `tracing::warn!` deliberately, despite
    /// this crate depending on `tracing`: nothing installs a `Subscriber` on
    /// the LSP's production path (`crate::run_server`, reached from
    /// `reify lsp`), so a `tracing` event would be DROPPED in the field.
    /// `convert.rs`'s `tracing::debug!` is opt-in protocol debugging and can
    /// afford that; a guard that silently blanks a document's eval pass
    /// cannot.
    fn report_to_log(&self, content_hash: ContentHash) {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (content_hash, &self.cell).hash(&mut hasher);
        let fingerprint = hasher.finish();
        if LAST_REPORTED_SKIP.swap(fingerprint, Ordering::Relaxed) == fingerprint {
            return;
        }
        eprintln!(
            "[reify-lsp] skipping eval/check: {} (task #6851)",
            self.cell_description()
        );
    }
}

/// `Some(reason)` when `compiled`'s evaluation graph must NOT be fed to the
/// engine, already reported to the server log — the form both production
/// entry points call.
///
/// The question is [`reify_eval::first_unrepresentable_cell`]'s, and so is its
/// derivation: why it asks the evaluation graph rather than the compile
/// diagnostics or the templates, and its two-stage cost model. This function
/// folds in the reporting, so the guard's observability policy has ONE
/// definition rather than one per call site. The caller decides only what to
/// DO about it: `diagnostics.rs`'s `compute_diagnostics_with_state` pushes
/// [`SkippedEval::diagnostic`] and returns its partial diagnostics,
/// `AnalysisContext::from_parsed` returns an empty `CheckResult`.
///
/// The report names WHICH cell suppressed the eval/check pass. Without it the
/// degradation is silent: the document loses every eval-time diagnostic and
/// every constraint result (and in `analysis.rs`, every hover/completion
/// computed value), making "my constraints stopped being checked"
/// indistinguishable in the field from "the engine thinks they're satisfied".
///
/// ## Cost on the warm path
///
/// `compute_diagnostics_with_state` takes the `content_unchanged` branch on a
/// repeat request, where the gated work is `eval_cached` + `check_snapshot`,
/// and asks this function on every such request. The predicate's allocation-free
/// first stage answers healthy modules without building a graph, so the
/// repeat path does not duplicate `eval_cached`'s own graph build; only a
/// module that actually carries a candidate pays for the exact walk.
///
/// ## Blast radius: wider than `auto:`, deliberately
///
/// Because the predicate asks about the graph rather than about `auto:`
/// resolution, the guard also contains two PRE-EXISTING crash shapes that have
/// nothing to do with task #6798's checker swap, both measured to panic
/// `Engine::check`: an explicit generic instantiation
/// (`sub b = Bearing<GasketSeal>()` with `param seal : T`), and a generic
/// structure that is merely DECLARED and never instantiated. Containing them
/// is a strict improvement — the alternative on those inputs is a dead
/// language server — but the root cause stays task #6851's.
///
/// Both compile CLEAN, which is what makes them the sharp end of this claim
/// rather than a footnote to it: there is no compile diagnostic to explain
/// the skipped eval pass, so [`SkippedEval::diagnostic`] has to. Pinned at the
/// entry points by
/// `crate::diagnostics::tests::compile_clean_unrepresentable_graph_is_contained_and_reported`,
/// `crate::diagnostics::tests::b8_prd_unrepresentable_generic_fixture_skips_eval_and_warns`
/// and
/// `crate::analysis::tests::compile_clean_unrepresentable_graph_yields_empty_check_result`.
///
/// ## Why narrow rather than the CLI's blanket error gate
///
/// `reify-cli` skips eval on `any(|d| d.severity == Severity::Error)`
/// (`crates/reify-cli/src/main.rs`). The LSP deliberately evaluates THROUGH
/// non-fatal compile errors so keystroke-time eval diagnostics keep flowing
/// while the user is mid-edit. A compile error that leaves the graph
/// representable does not suppress eval here — pinned at the production entry
/// points by
/// `crate::diagnostics::tests::non_auto_compile_error_still_yields_eval_diagnostics`.
pub(crate) fn skip_reason(compiled: &reify_compiler::CompiledModule) -> Option<SkippedEval> {
    let cell = reify_eval::first_unrepresentable_cell(compiled)?;
    let reason = SkippedEval { cell };
    reason.report_to_log(compiled.content_hash);
    Some(reason)
}
