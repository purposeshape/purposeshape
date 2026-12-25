// crates/reify-eval/src/compute_targets/fea_diagnostics.rs
//
// Maps a solver-side `FeaFailure` to a `reify_core::Diagnostic`, and its
// structured detail to the contract-owned `reify_compute_contract::FeaDetail`
// payload. Front ends read those payload types from reify-eval's crate root.
//
// This module lives in reify-eval because:
//   - reify-solver-elastic has no reify-core dependency (neutral types only).
//   - reify-eval depends on BOTH reify-solver-elastic AND reify-core.
//   - The mapping is therefore the natural glue layer here.
//
// Most callers pass `span = None` (per the Leo-ratified relaxed scope
// 2026-05-30, esc-2929-40 option B). As of task 4089 (PRD B10), the
// elastic-static trampoline's present-but-unhonored-support under-constrained
// branch (`elastic_static.rs`) passes `Some(span)` — the offending
// `FixedSupport`'s `.ri` construction-site span, read off the
// `@@source_span` overlay (`StructureInstanceData::source_span`, reify-ir
// value.rs) via `first_instance_source_span`. All other call sites are
// unchanged and still pass `None`. The `span: Option<SourceSpan>` parameter
// is kept for future-proofing beyond this one wired case: the label is only
// attached when `span` is `Some`.

use reify_compute_contract::{ElementId, FeaDetail, RigidBodyMode};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};
use reify_solver_elastic::{DofDirection, FeaDiagnosticDetail, FeaFailure};

/// The contract's coordinate-target kind, carried by
/// [`FeaDetail::PointTargetResolved`].
///
/// Re-exported at this module path because a front end that depends only on
/// reify-eval must name it to build that payload (the GUI's IPC mirror tests),
/// and the crate-root re-export list in lib.rs is on the old-evaluation-core
/// hold (#10510). Production consumers never need the name: they read
/// [`PointTargetKind::stdlib_name`] off the value.
pub use reify_compute_contract::PointTargetKind;

/// Map a `FeaFailure` to a `reify_core::Diagnostic`.
///
/// - `message` is taken verbatim from `failure.message()`.
/// - `severity` is `Severity::Error` when `failure.is_error()`, else `Severity::Warning`.
/// - `code` is set to the corresponding `DiagnosticCode::Fea*` variant.
/// - A `DiagnosticLabel` is appended only when `span` is `Some`; most callers
///   pass `None` (per esc-2929-40 relaxed scope), except the elastic-static
///   trampoline's present-but-unhonored-support case (task 4089 / PRD B10).
pub fn fea_diagnostic_to_core(failure: &FeaFailure, span: Option<SourceSpan>) -> Diagnostic {
    let message = failure.message();
    let code = match failure {
        FeaFailure::UnderConstrained { .. } => DiagnosticCode::FeaUnderConstrained,
        FeaFailure::SingularStiffness(_) => DiagnosticCode::FeaSingularStiffness,
        FeaFailure::CgCapExhausted(_) => DiagnosticCode::FeaCgCapExhausted,
        FeaFailure::NoLoads => DiagnosticCode::FeaNoLoads,
        FeaFailure::LoadOnInterior { .. } => DiagnosticCode::FeaLoadOnInterior,
        FeaFailure::SelectorNoMatch { .. } => DiagnosticCode::FeaSelectorNoMatch,
        FeaFailure::ThinBody { .. } => DiagnosticCode::FeaThinBody,
    };

    let mut diag = if failure.is_error() {
        Diagnostic::error(message.clone())
    } else {
        Diagnostic::warning(message.clone())
    }
    .with_code(code);

    if let Some(s) = span {
        diag = diag.with_label(DiagnosticLabel::new(s, message));
    }

    diag
}

/// Map a `FeaFailure` to its optional structured overlay, as the
/// contract-owned [`FeaDetail`] payload.
///
/// `None` when the failure carries no geometry, or when a problem element's
/// id does not fit the contract's u32 [`ElementId`]: the overlay is dropped
/// whole rather than pointing at a different element, and the failure's
/// diagnostic still reports.
pub fn fea_structured_detail(failure: &FeaFailure) -> Option<FeaDetail> {
    failure.structured_detail().and_then(fea_detail_from_solver)
}

/// Map any solver-side structured detail onto the contract-owned
/// [`FeaDetail`] payload: a [`FeaFailure`]'s overlay (through
/// [`fea_structured_detail`]) or the Info-level `PointTargetResolved` a modal
/// solve emits. `None` when an id or count does not fit the contract's u32:
/// the overlay is dropped whole rather than pointing at something else.
pub(crate) fn fea_detail_from_solver(detail: FeaDiagnosticDetail) -> Option<FeaDetail> {
    match detail {
        FeaDiagnosticDetail::Unconstrained { rigid_body_modes } => Some(FeaDetail::Unconstrained {
            rigid_body_modes: rigid_body_modes
                .into_iter()
                .map(rigid_body_mode_from_solver)
                .collect(),
        }),
        FeaDiagnosticDetail::ProblemElements { ids } => ids
            .into_iter()
            .map(|id| match u32::try_from(id.0) {
                Ok(narrow) => Some(ElementId(narrow)),
                Err(_) => {
                    tracing::warn!(
                        element_id = id.0,
                        "FEA problem element id does not fit in u32; dropping the overlay"
                    );
                    None
                }
            })
            .collect::<Option<Vec<_>>>()
            .map(|ids| FeaDetail::ProblemElements { ids }),
        FeaDiagnosticDetail::UnresolvedSelector { selector_path } => {
            Some(FeaDetail::UnresolvedSelector { selector_path })
        }
        FeaDiagnosticDetail::PointTargetResolved {
            kind,
            index,
            node_count,
            centroid,
        } => match (u32::try_from(index), u32::try_from(node_count)) {
            (Ok(index), Ok(node_count)) => Some(FeaDetail::PointTargetResolved {
                kind: point_target_kind_from_solver(kind),
                index,
                node_count,
                centroid,
            }),
            _ => {
                tracing::warn!(
                    index,
                    node_count,
                    "FEA point-target index or node count does not fit in u32; \
                     dropping the overlay"
                );
                None
            }
        },
    }
}

fn point_target_kind_from_solver(kind: reify_solver_elastic::PointTargetKind) -> PointTargetKind {
    match kind {
        reify_solver_elastic::PointTargetKind::Support => PointTargetKind::Support,
        reify_solver_elastic::PointTargetKind::Force => PointTargetKind::Force,
        reify_solver_elastic::PointTargetKind::Mass => PointTargetKind::Mass,
    }
}

fn rigid_body_mode_from_solver(direction: DofDirection) -> RigidBodyMode {
    match direction {
        DofDirection::TranslationX => RigidBodyMode::TranslationX,
        DofDirection::TranslationY => RigidBodyMode::TranslationY,
        DofDirection::TranslationZ => RigidBodyMode::TranslationZ,
        DofDirection::RotationX => RigidBodyMode::RotationX,
        DofDirection::RotationY => RigidBodyMode::RotationY,
        DofDirection::RotationZ => RigidBodyMode::RotationZ,
    }
}

// ── Unit tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use reify_compute_contract::{ElementId, FeaDetail, RigidBodyMode};
    use reify_core::{DiagnosticCode, Severity, SourceSpan};
    use reify_solver_elastic::{DegenerateTet, FeaFailure};

    use super::{fea_diagnostic_to_core, fea_structured_detail};

    // ── DiagnosticCode mapping ─────────────────────────────────────────────

    #[test]
    fn no_loads_maps_to_fea_no_loads_code() {
        let f = FeaFailure::NoLoads;
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaNoLoads));
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.message, f.message());
    }

    #[test]
    fn under_constrained_maps_to_fea_under_constrained_code() {
        let f = FeaFailure::UnderConstrained { support_count: 0 };
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaUnderConstrained));
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.message, f.message());
    }

    #[test]
    fn thin_body_maps_to_fea_thin_body_code() {
        let f = FeaFailure::ThinBody {
            aspect_ratio: 100.0,
        };
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaThinBody));
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.message, f.message());
    }


    fn cg_cap_exhausted() -> FeaFailure {
        FeaFailure::CgCapExhausted(reify_solver_elastic::CgCapExhausted {
            iterations: 50,
            max_iter: 50,
            relative_residual: 3.25e-4,
            tolerance: 1e-6,
        })
    }

    #[test]
    fn cg_cap_exhausted_maps_to_an_error_coded_fea_cg_cap_exhausted() {
        let f = cg_cap_exhausted();
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaCgCapExhausted));
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.message, f.message());
    }

    #[test]
    fn singular_stiffness_maps_to_fea_singular_stiffness_code() {
        let f = FeaFailure::SingularStiffness(DegenerateTet {
            element_id: 5,
            quality: 0.0,
        });
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaSingularStiffness));
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.message, f.message());
    }

    #[test]
    fn load_on_interior_maps_to_fea_load_on_interior_code() {
        let f = FeaFailure::LoadOnInterior {
            selector: "mid".to_string(),
        };
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaLoadOnInterior));
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.message, f.message());
    }

    #[test]
    fn selector_no_match_maps_to_fea_selector_no_match_code() {
        let f = FeaFailure::SelectorNoMatch {
            selector: "oops".to_string(),
            nearest: None,
        };
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(d.code, Some(DiagnosticCode::FeaSelectorNoMatch));
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.message, f.message());
    }

    // ── Span handling ──────────────────────────────────────────────────────

    #[test]
    fn span_none_produces_no_labels() {
        let f = FeaFailure::NoLoads;
        let d = fea_diagnostic_to_core(&f, None);
        assert!(
            d.labels.is_empty(),
            "span=None must produce no labels, got: {:?}",
            d.labels
        );
    }

    #[test]
    fn span_some_produces_exactly_one_label_with_matching_span() {
        let f = FeaFailure::NoLoads;
        let span = SourceSpan::new(3, 10);
        let d = fea_diagnostic_to_core(&f, Some(span));
        assert_eq!(
            d.labels.len(),
            1,
            "span=Some must produce exactly one label, got {:?}",
            d.labels.len()
        );
        assert_eq!(
            d.labels[0].span, span,
            "label span must match the passed SourceSpan"
        );
    }

    // ── Severity cross-check for all advisory variants ────────────────────

    #[test]
    fn all_advisory_variants_produce_warning() {
        let advisories: Vec<FeaFailure> = vec![
            FeaFailure::NoLoads,
            FeaFailure::UnderConstrained { support_count: 0 },
            FeaFailure::ThinBody {
                aspect_ratio: 100.0,
            },
        ];
        for f in &advisories {
            let d = fea_diagnostic_to_core(f, None);
            assert_eq!(
                d.severity,
                Severity::Warning,
                "expected Warning for {:?}, got {:?}",
                f,
                d.severity
            );
        }
    }

    #[test]
    fn all_error_variants_produce_error() {
        let errors: Vec<FeaFailure> = vec![
            FeaFailure::SingularStiffness(DegenerateTet {
                element_id: 0,
                quality: 0.0,
            }),
            FeaFailure::LoadOnInterior {
                selector: "x".to_string(),
            },
            FeaFailure::SelectorNoMatch {
                selector: "x".to_string(),
                nearest: None,
            },
            cg_cap_exhausted(),
        ];
        for f in &errors {
            let d = fea_diagnostic_to_core(f, None);
            assert_eq!(
                d.severity,
                Severity::Error,
                "expected Error for {:?}, got {:?}",
                f,
                d.severity
            );
        }
    }

    // ── Message passthrough ────────────────────────────────────────────────

    #[test]
    fn message_equals_failure_message() {
        let f = FeaFailure::ThinBody { aspect_ratio: 42.5 };
        let d = fea_diagnostic_to_core(&f, None);
        assert_eq!(
            d.message,
            f.message(),
            "fea_diagnostic_to_core must use failure.message() verbatim"
        );
    }

    // ── fea_structured_detail: solver failure → contract payload ──────────

    fn singular_stiffness_at(element_id: usize) -> FeaFailure {
        FeaFailure::SingularStiffness(DegenerateTet {
            element_id,
            quality: 0.0,
        })
    }

    #[test]
    fn fea_structured_detail_maps_under_constrained_to_all_six_rigid_body_modes() {
        let expected_modes = vec![
            RigidBodyMode::TranslationX,
            RigidBodyMode::TranslationY,
            RigidBodyMode::TranslationZ,
            RigidBodyMode::RotationX,
            RigidBodyMode::RotationY,
            RigidBodyMode::RotationZ,
        ];
        assert_eq!(
            fea_structured_detail(&FeaFailure::UnderConstrained { support_count: 0 }),
            Some(FeaDetail::Unconstrained {
                rigid_body_modes: expected_modes.clone(),
            }),
        );
        assert_eq!(expected_modes, RigidBodyMode::ALL.to_vec());
    }

    #[test]
    fn fea_structured_detail_maps_singular_stiffness_to_its_problem_element() {
        assert_eq!(
            fea_structured_detail(&singular_stiffness_at(5)),
            Some(FeaDetail::ProblemElements {
                ids: vec![ElementId(5)],
            }),
        );
    }

    #[test]
    fn fea_structured_detail_maps_selector_no_match_to_its_selector_path() {
        let failure = FeaFailure::SelectorNoMatch {
            selector: "oops".to_string(),
            nearest: Some("top".to_string()),
        };
        assert_eq!(
            fea_structured_detail(&failure),
            Some(FeaDetail::UnresolvedSelector {
                selector_path: "oops".to_string(),
            }),
        );
    }

    #[test]
    fn fea_structured_detail_is_none_for_non_geometric_failures() {
        let non_geometric = [
            FeaFailure::NoLoads,
            cg_cap_exhausted(),
            FeaFailure::ThinBody {
                aspect_ratio: 100.0,
            },
            FeaFailure::LoadOnInterior {
                selector: "mid".to_string(),
            },
        ];
        for failure in &non_geometric {
            assert_eq!(fea_structured_detail(failure), None, "for {failure:?}");
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn fea_structured_detail_drops_an_element_id_beyond_u32() {
        let largest = u32::MAX as usize;
        assert_eq!(
            fea_structured_detail(&singular_stiffness_at(largest)),
            Some(FeaDetail::ProblemElements {
                ids: vec![ElementId(u32::MAX)],
            }),
        );
        assert_eq!(
            fea_structured_detail(&singular_stiffness_at(largest + 1)),
            None
        );
    }

    // ── fea_detail_from_solver: PointTargetResolved (ζ #8252) ──────────────

    use super::fea_detail_from_solver;
    use reify_compute_contract::PointTargetKind;
    use reify_solver_elastic::{FeaDiagnosticDetail, PointTargetKind as SolverPointTargetKind};

    fn point_target_resolved(
        kind: SolverPointTargetKind,
        index: usize,
        node_count: usize,
    ) -> FeaDiagnosticDetail {
        FeaDiagnosticDetail::PointTargetResolved {
            kind,
            index,
            node_count,
            centroid: [0.1, 0.148, 0.006],
        }
    }

    #[test]
    fn fea_detail_from_solver_maps_point_target_resolved_to_the_contract_payload() {
        let centroid = [0.1, 0.148, 0.006];
        match fea_detail_from_solver(point_target_resolved(SolverPointTargetKind::Support, 2, 1)) {
            Some(FeaDetail::PointTargetResolved {
                kind,
                index,
                node_count,
                centroid: got,
            }) => {
                assert_eq!(kind, PointTargetKind::Support);
                assert_eq!(index, 2u32);
                assert_eq!(node_count, 1u32);
                assert_eq!(
                    got.map(f64::to_bits),
                    centroid.map(f64::to_bits),
                    "the centroid must cross the boundary bit-identical"
                );
            }
            other => panic!("expected a PointTargetResolved payload, got {other:?}"),
        }
    }

    #[test]
    fn fea_detail_from_solver_maps_every_point_target_kind() {
        for (solver, contract) in [
            (SolverPointTargetKind::Support, PointTargetKind::Support),
            (SolverPointTargetKind::Force, PointTargetKind::Force),
            (SolverPointTargetKind::Mass, PointTargetKind::Mass),
        ] {
            match fea_detail_from_solver(point_target_resolved(solver, 0, 1)) {
                Some(FeaDetail::PointTargetResolved { kind, .. }) => {
                    assert_eq!(kind, contract, "for solver kind {solver:?}")
                }
                other => panic!("expected a PointTargetResolved payload, got {other:?}"),
            }
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn fea_detail_from_solver_drops_a_point_target_count_beyond_u32() {
        let largest = u32::MAX as usize;
        assert!(
            fea_detail_from_solver(point_target_resolved(
                SolverPointTargetKind::Support,
                largest,
                largest
            ))
            .is_some(),
            "non-vacuity: the largest u32 index and node count must map"
        );
        assert_eq!(
            fea_detail_from_solver(point_target_resolved(
                SolverPointTargetKind::Support,
                largest + 1,
                1
            )),
            None,
            "an index beyond u32 must drop the overlay, never wrap"
        );
        assert_eq!(
            fea_detail_from_solver(point_target_resolved(
                SolverPointTargetKind::Support,
                0,
                largest + 1
            )),
            None,
            "a node count beyond u32 must drop the overlay, never wrap"
        );
    }
}
