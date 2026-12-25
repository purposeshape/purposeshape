//! Compute-node dispatch contract types: `ComputeFn`, `ComputeOutcome`,
//! `StructuredComputeDetail`, `DispatchError`.
//!
//! Moved from `reify-eval`'s `engine_compute.rs` (task A / #4934); the
//! `ComputeDispatchRegistry` consumer and its `Engine::run_compute_dispatch`
//! caller stay behind in `reify-eval` (Engine-bound, not part of this
//! OCCT-free contract crate).
//!
//! See `docs/prds/v0_3/compute-node-contract.md` §4 and §8-γ for the full spec.

use reify_core::{Diagnostic, Severity};
use reify_ir::{OpaqueState, Value};

use crate::CancellationHandle;
use crate::fea_detail::FeaDetail;
use crate::realization::RealizationReadHandle;

/// Function-pointer type for a synchronous compute trampoline.
///
/// Signature (PRD §4):
/// - `value_inputs`: resolved scalar/tensor inputs for this invocation
/// - `realization_inputs`: resolved geometry inputs (read-only handles)
/// - `options`: per-invocation option map (`Value::Map` or `Value::Undef`)
/// - `prior_warm_state`: warm-start state from the previous invocation, if any
/// - `cancellation`: cooperative-cancellation handle; implementations should
///   poll `is_cancelled()` at coarse-grained intervals
///
/// Returns a [`ComputeOutcome`] describing the result, any new warm state,
/// cost metadata, and diagnostics.
///
/// This is a plain function-pointer (`fn`) type, not a boxed trait object,
/// to keep dispatch registration zero-allocation and enable `Copy` semantics
/// (a registry lookup returns `Option<ComputeFn>` directly without a heap read).
pub type ComputeFn = fn(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    options: &Value,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome;

/// Typed structured-detail overlay for a single compute outcome.
///
/// Carries diagnostic detail that cannot be expressed by the flat
/// `Vec<Diagnostic>` channel — e.g. exact rigid-body-mode axes or the element
/// IDs of a degenerate element. Every payload is a contract-owned type: a
/// producer converts its solver's own detail into it, so a consumer reads an
/// overlay without depending on any solver.
///
/// `NO serde` — IPC serialisation is the responsibility of the R3b-2 consumer
/// (`gui/src-tauri` via task #4818); keeping this type serde-free keeps
/// `reify-eval` free of a `serde` feature flag.
///
/// The payload shape (contract-owned `FeaDetail`) is specified by
/// `docs/prds/v0_6/analysis-stratum.md` D5; the channel contract (variant →
/// outcome mapping, GUI IPC mirror) by `docs/prds/v0_4/fea-result-model.md`
/// §4.6.
///
/// `PartialEq` only, not `Eq`: [`FeaDetail`] carries an `f64` centroid.
#[derive(Debug, Clone, PartialEq)]
pub enum StructuredComputeDetail {
    /// An FEA overlay (rigid-body modes, problem elements, an unresolved
    /// selector, a resolved coordinate target).
    Fea(FeaDetail),
}

/// Outcome of a synchronous [`ComputeFn`] invocation.
///
/// See `docs/prds/v0_3/compute-node-contract.md` §4 and §5.
#[derive(Debug)]
pub enum ComputeOutcome {
    /// The computation completed successfully.
    Completed {
        /// The primary result value written to the output value cell.
        result: Value,
        /// Optional warm-start state to donate for the next invocation.
        /// `None` in γ (warm-state lifecycle is deferred to slice ζ/3425).
        new_warm_state: Option<OpaqueState>,
        /// Optional cost estimate in abstract units per byte of output.
        /// Intended for cache-eviction heuristics; `None` means "unknown".
        cost_per_byte: Option<f64>,
        /// Non-fatal diagnostics generated during computation.  Never a
        /// `Severity::Error`, debug-asserted by every Completed constructor
        /// ([`ComputeOutcome::completed`], [`ComputeOutcome::completed_with_warm_state`],
        /// [`ComputeOutcome::completed_with_detail`]); a hand-built literal is
        /// not asserted.  An Error means the outcome is [`ComputeOutcome::Failed`].
        diagnostics: Vec<Diagnostic>,
        /// Typed structured-detail overlays (R3b-1/#4802).  Two targets emit
        /// them on a Completed outcome: FEA-elastic-static (Unconstrained
        /// carries the 6-mode payload on the warned-but-Completed outcome) and
        /// `modal_analysis` (one Info-level `FeaDetail::PointTargetResolved`
        /// per `PointSupport`, coordinate-target-fea ζ #8252).  Empty on every
        /// other target.
        structured_detail: Vec<StructuredComputeDetail>,
    },
    /// The computation was cancelled via the [`CancellationHandle`].
    /// Cancellation lifecycle (`running` field management) is deferred to
    /// slice ε (3424); for γ the cancellation handle is created fresh and
    /// never polled externally.
    Cancelled,
    /// The computation failed; no result value is available.
    Failed {
        /// Diagnostics describing the failure.  At least one is a
        /// `Severity::Error`, debug-asserted when built through
        /// [`ComputeOutcome::failed`]; a hand-built literal is not asserted.
        /// The one exception is the quiet Failed (no diagnostics) for an
        /// input not yet resolved or hydrated.
        diagnostics: Vec<Diagnostic>,
        /// Typed structured-detail overlays (R3b-1/#4802).  Empty on all
        /// targets except FEA-elastic-static (where SingularStiffness carries
        /// ProblemElements on the hard-Failed outcome).
        structured_detail: Vec<StructuredComputeDetail>,
    },
}

impl ComputeOutcome {
    /// A [`ComputeOutcome::Completed`] that donates no warm state and no cost.
    pub fn completed(result: Value, diagnostics: Vec<Diagnostic>) -> Self {
        debug_assert_completed_diagnostics_carry_no_error(&diagnostics);
        Self::Completed {
            result,
            new_warm_state: None,
            cost_per_byte: None,
            diagnostics,
            structured_detail: Vec::new(),
        }
    }

    /// A [`ComputeOutcome::Completed`] that donates `new_warm_state` for the
    /// next invocation.
    pub fn completed_with_warm_state(
        result: Value,
        diagnostics: Vec<Diagnostic>,
        new_warm_state: OpaqueState,
        cost_per_byte: Option<f64>,
    ) -> Self {
        debug_assert_completed_diagnostics_carry_no_error(&diagnostics);
        Self::Completed {
            result,
            new_warm_state: Some(new_warm_state),
            cost_per_byte,
            diagnostics,
            structured_detail: Vec::new(),
        }
    }

    /// A [`ComputeOutcome::Completed`] carrying typed `structured_detail`
    /// overlays beside its diagnostics, donating `new_warm_state` when it is
    /// `Some`.  Like every Completed constructor it debug-asserts that no
    /// diagnostic is a `Severity::Error`, which a hand-built literal would not.
    pub fn completed_with_detail(
        result: Value,
        diagnostics: Vec<Diagnostic>,
        new_warm_state: Option<OpaqueState>,
        cost_per_byte: Option<f64>,
        structured_detail: Vec<StructuredComputeDetail>,
    ) -> Self {
        debug_assert_completed_diagnostics_carry_no_error(&diagnostics);
        Self::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics,
            structured_detail,
        }
    }

    /// A loud [`ComputeOutcome::Failed`]: at least one diagnostic is a
    /// `Severity::Error`.
    pub fn failed(diagnostics: Vec<Diagnostic>) -> Self {
        debug_assert_failed_diagnostics_carry_an_error(&diagnostics);
        Self::Failed {
            diagnostics,
            structured_detail: Vec::new(),
        }
    }
}

fn debug_assert_failed_diagnostics_carry_an_error(diagnostics: &[Diagnostic]) {
    if cfg!(debug_assertions) {
        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Error),
            "a Failed outcome carries at least one Severity::Error diagnostic: a failure \
             with none is built quiet; got {diagnostics:?}"
        );
    }
}

fn debug_assert_completed_diagnostics_carry_no_error(diagnostics: &[Diagnostic]) {
    if cfg!(debug_assertions) {
        let errors: Vec<&str> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            errors.is_empty(),
            "a Completed outcome carries no Severity::Error diagnostic: an Error means \
             the outcome is ComputeOutcome::Failed; offending Error messages: {errors:?}"
        );
    }
}

/// Error returned by `Engine::run_compute_dispatch` when a dispatch does not
/// complete successfully.
///
/// Distinguishes the two terminal non-success outcomes so the lowering site
/// (and tests) can apply the correct cache transition:
///
/// - [`DispatchError::Cancelled`] — the trampoline observed cancellation via
///   its [`CancellationHandle`] and returned [`ComputeOutcome::Cancelled`].
///   The output VCs are **left `Freshness::Pending`** (prior best on display,
///   cache untouched) per PRD §2 / §7.1.  Callers must NOT call `mark_failed`
///   on this path.
///
/// - [`DispatchError::Failed`] — the trampoline returned
///   [`ComputeOutcome::Failed`], or the target string had no registered
///   trampoline.  The output VCs are also left `Pending` (from
///   `begin_compute_dispatch`); the caller owns the `mark_failed` transition.
///
/// See `docs/prds/v0_3/compute-node-contract.md` §2 / §7.1 / §8-ε.
#[derive(Debug)]
pub enum DispatchError {
    /// The trampoline observed `CancellationHandle::is_cancelled` and
    /// returned [`ComputeOutcome::Cancelled`].  Output VCs stay Pending; prior
    /// cache and warm-state are untouched.  The lowering site must NOT call
    /// `mark_failed`; it should journal a non-Changed event and `continue`.
    Cancelled,
    /// The trampoline returned [`ComputeOutcome::Failed`] or the target string
    /// had no registered trampoline.  The first `Vec<Diagnostic>` carries the
    /// trampoline's error diagnostics (or the "no registered trampoline"
    /// synthesised diagnostic); the second carries any typed structured-detail
    /// overlay (R3b-1/#4802).  The lowering site owns `mark_failed`.
    Failed(Vec<Diagnostic>, Vec<StructuredComputeDetail>),
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, Severity};
    use reify_ir::{OpaqueState, Value};

    use super::ComputeOutcome;

    #[test]
    fn completed_passes_result_and_diagnostics_through_and_donates_nothing() {
        let outcome = ComputeOutcome::completed(
            Value::Real(1.5),
            vec![Diagnostic::warning("W_Probe: advisory")],
        );
        let ComputeOutcome::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics,
            structured_detail,
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        assert_eq!(result, Value::Real(1.5));
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, Severity::Warning);
        assert_eq!(diagnostics[0].message, "W_Probe: advisory");
        assert!(new_warm_state.is_none());
        assert_eq!(cost_per_byte, None);
        assert!(structured_detail.is_empty());
    }

    #[test]
    fn completed_with_warm_state_donates_the_state_and_its_cost() {
        let outcome = ComputeOutcome::completed_with_warm_state(
            Value::Real(1.5),
            vec![],
            OpaqueState::new(7_u32, 4),
            Some(0.25),
        );
        let ComputeOutcome::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics,
            structured_detail,
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        assert_eq!(result, Value::Real(1.5));
        assert!(diagnostics.is_empty());
        let state = new_warm_state.expect("the warm state is donated");
        assert_eq!(state.downcast_ref::<u32>(), Some(&7));
        assert_eq!(cost_per_byte, Some(0.25));
        assert!(structured_detail.is_empty());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Severity::Error")]
    fn completed_refuses_an_error_diagnostic() {
        let _ =
            ComputeOutcome::completed(Value::Undef, vec![Diagnostic::error("E_Probe: failure")]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Severity::Error")]
    fn completed_with_warm_state_refuses_an_error_diagnostic() {
        let _ = ComputeOutcome::completed_with_warm_state(
            Value::Undef,
            vec![Diagnostic::error("E_Probe: failure")],
            OpaqueState::new(7_u32, 4),
            None,
        );
    }

    #[test]
    fn completed_with_detail_carries_its_overlays_state_and_cost() {
        use crate::fea_detail::{FeaDetail, PointTargetKind};

        use super::StructuredComputeDetail;

        let overlay = StructuredComputeDetail::Fea(FeaDetail::PointTargetResolved {
            kind: PointTargetKind::Support,
            index: 1,
            node_count: 1,
            centroid: [0.25, 0.5, 0.0],
        });
        let outcome = ComputeOutcome::completed_with_detail(
            Value::Real(1.5),
            vec![Diagnostic::info("I_Probe: resolved")],
            Some(OpaqueState::new(7_u32, 4)),
            Some(0.25),
            vec![overlay.clone()],
        );
        let ComputeOutcome::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics,
            structured_detail,
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        assert_eq!(result, Value::Real(1.5));
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, Severity::Info);
        let state = new_warm_state.expect("the warm state is donated");
        assert_eq!(state.downcast_ref::<u32>(), Some(&7));
        assert_eq!(cost_per_byte, Some(0.25));
        assert_eq!(structured_detail, vec![overlay]);

        let ComputeOutcome::Completed { new_warm_state, .. } =
            ComputeOutcome::completed_with_detail(Value::Undef, vec![], None, None, vec![])
        else {
            panic!("completed_with_detail always builds a Completed outcome");
        };
        assert!(new_warm_state.is_none(), "`None` donates nothing");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Severity::Error")]
    fn completed_with_detail_refuses_an_error_diagnostic() {
        let _ = ComputeOutcome::completed_with_detail(
            Value::Undef,
            vec![Diagnostic::error("E_Probe: failure")],
            None,
            None,
            Vec::new(),
        );
    }

    #[test]
    fn failed_carries_its_diagnostics_and_no_detail() {
        let outcome = ComputeOutcome::failed(vec![
            Diagnostic::error("E_Probe: failure"),
            Diagnostic::warning("W_Probe: advisory"),
        ]);
        let ComputeOutcome::Failed {
            diagnostics,
            structured_detail,
        } = outcome
        else {
            panic!("expected Failed, got {outcome:?}");
        };
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].severity, Severity::Error);
        assert_eq!(diagnostics[0].message, "E_Probe: failure");
        assert_eq!(diagnostics[1].severity, Severity::Warning);
        assert_eq!(diagnostics[1].message, "W_Probe: advisory");
        assert!(structured_detail.is_empty());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Severity::Error")]
    fn failed_refuses_diagnostics_without_an_error() {
        let _ = ComputeOutcome::failed(vec![Diagnostic::warning("W_Probe: advisory")]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Severity::Error")]
    fn failed_refuses_an_empty_diagnostic_list() {
        let _ = ComputeOutcome::failed(vec![]);
    }
}
