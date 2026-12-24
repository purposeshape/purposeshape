//! The front door of INV-GEO-1: the one place reify-eval mints the
//! `ValidatedMesh` every mesh-consuming kernel method takes
//! (`docs/prds/v0_6/kernel-interface-typed-seam.md` §4.3).

use reify_core::{Diagnostic, DiagnosticLabel, KernelId, RealizationNodeId, SourceSpan};
use reify_ir::GeometryError;
use reify_ir::Mesh;
use reify_ir::geometry::{MeshContractMode, ValidatedMesh};

/// Admit `mesh` through the mesh contract under `posture`, checking
/// NonDegenerate at twice-area epsilon `tol`. A refusal names
/// `source_kernel` (the kernel that produced the mesh) and drops the mesh.
pub(crate) fn admit_mesh(
    mesh: Mesh,
    tol: f64,
    posture: MeshContractMode,
    source_kernel: KernelId,
) -> Result<ValidatedMesh, GeometryError> {
    mesh.into_validated(tol, posture).map_err(|boxed| {
        let (_, violation) = *boxed;
        GeometryError::from_mesh_violation(source_kernel.as_registry_name(), violation)
    })
}

/// The violation `vm`'s minting posture waived, as the error value a Warn
/// diagnostic renders, naming `source_kernel`; `None` for a waiver-free witness.
pub(crate) fn waiver_error(vm: &ValidatedMesh, source_kernel: KernelId) -> Option<GeometryError> {
    vm.waiver().map(|violation| {
        GeometryError::from_mesh_violation(source_kernel.as_registry_name(), *violation)
    })
}

/// A post-loop realization edge's admission policy (the VolumeMesh and Voxel
/// edges of `Engine::execute_realization_ops`): admit the surface `mesh`,
/// tessellated on `source_kernel`, at NonDegenerate tol 0.0 under the
/// engine's `posture`.
///
/// Both outcomes push one Severity::Warning prefixed
/// `"{edge} realization {realization_id}: "` and labelled at
/// `realization_span`. A waiver is reported and the witness returned. A
/// refusal is reported as leaving the BRep/Mesh fallback and yields `None`,
/// so the edge degrades as it does on its other failures.
pub(crate) fn admit_at_edge(
    mesh: Mesh,
    posture: MeshContractMode,
    source_kernel: KernelId,
    edge: &str,
    realization_id: &RealizationNodeId,
    realization_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ValidatedMesh> {
    let label = || DiagnosticLabel::new(realization_span, "in this realization");
    match admit_mesh(mesh, 0.0, posture, source_kernel) {
        Ok(vm) => {
            if let Some(waived) = waiver_error(&vm, source_kernel) {
                diagnostics.push(
                    Diagnostic::warning(format!(
                        // pdiag:allow — code-less like its edge's degradation warnings; deferred to #12823
                        "{edge} realization {realization_id}: {waived}"
                    ))
                    .with_label(label()),
                );
            }
            Some(vm)
        }
        Err(e) => {
            diagnostics.push(
                Diagnostic::warning(format!(
                    // pdiag:allow — code-less like its edge's degradation warnings; deferred to #12823
                    "{edge} realization {realization_id}: {e}; leaving the BRep/Mesh fallback"
                ))
                .with_label(label()),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, KernelId, RealizationNodeId, Severity, SourceSpan};
    use reify_ir::geometry::{MeshContractMode, MeshInvariant, ValidatedMesh};
    use reify_ir::{GeometryError, Mesh};
    use reify_test_support::mesh_fixtures::{non_finite_triangle_mesh, open_triangle_mesh};
    use reify_test_support::minimal_valid_mesh;

    use super::{admit_at_edge, admit_mesh, waiver_error};

    /// The realization span every `admit_at_edge` test labels.
    const SPAN: SourceSpan = SourceSpan { start: 10, end: 20 };

    /// The suffix a refused admission's warning ends with.
    const FALLBACK: &str = "leaving the BRep/Mesh fallback";

    fn realization_id() -> RealizationNodeId {
        RealizationNodeId::new("part", 0)
    }

    /// `admit_at_edge` on the Voxel edge for an Occt-tessellated `mesh`,
    /// with the diagnostics it pushed onto an empty Vec.
    fn edge(mesh: Mesh, posture: MeshContractMode) -> (Option<ValidatedMesh>, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let admitted = admit_at_edge(
            mesh,
            posture,
            KernelId::Occt,
            "Voxel",
            &realization_id(),
            SPAN,
            &mut diags,
        );
        (admitted, diags)
    }

    /// The one warning `admit_at_edge` pushed: its whole message is
    /// `expected`, it names the source kernel and the mesh contract, and it
    /// is labelled once at the realization span.
    #[track_caller]
    fn assert_one_labelled_warning(diags: &[Diagnostic], expected: &str) {
        assert_eq!(diags.len(), 1, "exactly one diagnostic: {diags:?}");
        let diag = &diags[0];
        assert!(
            matches!(diag.severity, Severity::Warning),
            "a warning, not {:?}",
            diag.severity
        );
        assert_eq!(diag.message, expected);
        assert!(
            diag.message.contains("occt") && diag.message.contains("mesh contract"),
            "the warning names the source kernel and the mesh contract: {:?}",
            diag.message
        );
        assert_eq!(diag.labels.len(), 1, "exactly one label: {:?}", diag.labels);
        assert_eq!(diag.labels[0].span, SPAN);
        assert_eq!(diag.labels[0].message, "in this realization");
    }

    /// The warning a waived admission of `vm` reports: the edge and
    /// realization, then the waiver as `waiver_error` renders it for Occt.
    fn waiver_warning(vm: &ValidatedMesh) -> String {
        let waived = waiver_error(vm, KernelId::Occt).expect("a waived witness");
        format!("Voxel realization {}: {waived}", realization_id())
    }

    /// The warning a refused admission of `mesh` under `posture` reports: the
    /// edge and realization, then `admit_mesh`'s refusal naming Occt, then the
    /// fallback.
    fn refusal_warning(mesh: Mesh, posture: MeshContractMode) -> String {
        let e = admit_mesh(mesh, 0.0, posture, KernelId::Occt).expect_err("a refused mesh");
        format!("Voxel realization {}: {e}; {FALLBACK}", realization_id())
    }

    fn out_of_range_index_triangle() -> Mesh {
        Mesh {
            vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 3],
            normals: None,
        }
    }

    /// The `(kernel, invariant)` of a `MeshContractViolation` error.
    fn refused_invariant(
        result: Result<ValidatedMesh, GeometryError>,
    ) -> (&'static str, MeshInvariant) {
        match result {
            Err(GeometryError::MeshContractViolation {
                kernel, invariant, ..
            }) => (kernel, invariant),
            other => panic!("expected a MeshContractViolation refusal, got {other:?}"),
        }
    }

    #[test]
    fn enforce_admits_a_valid_mesh_with_no_waiver() {
        let vm = admit_mesh(
            minimal_valid_mesh(false),
            0.0,
            MeshContractMode::Enforce,
            KernelId::Occt,
        )
        .expect("a closed, outward-wound tetra satisfies every obligation");
        assert!(vm.waiver().is_none());
        assert!(waiver_error(&vm, KernelId::Occt).is_none());
    }

    #[test]
    fn enforce_refuses_an_open_triangle_naming_the_source_kernel() {
        let result = admit_mesh(
            open_triangle_mesh(),
            0.0,
            MeshContractMode::Enforce,
            KernelId::Occt,
        );
        assert_eq!(refused_invariant(result), ("occt", MeshInvariant::Closed));
    }

    #[test]
    fn warn_admits_an_open_triangle_and_carries_the_waiver() {
        let vm = admit_mesh(
            open_triangle_mesh(),
            0.0,
            MeshContractMode::Warn,
            KernelId::Occt,
        )
        .expect("Warn waives the semantic Closed obligation");
        assert_eq!(
            vm.waiver().map(|v| v.invariant),
            Some(MeshInvariant::Closed)
        );
        let err: GeometryError = waiver_error(&vm, KernelId::Occt)
            .expect("a waived witness renders its waiver as an error value");
        let text = err.to_string();
        assert!(
            text.contains("mesh contract"),
            "the waiver's text must match the handoff diagnostic's: {text}"
        );
        assert_eq!(refused_invariant(Err(err)), ("occt", MeshInvariant::Closed));
    }

    #[test]
    fn warn_still_refuses_a_non_finite_mesh() {
        let result = admit_mesh(
            non_finite_triangle_mesh(),
            0.0,
            MeshContractMode::Warn,
            KernelId::Occt,
        );
        assert_eq!(refused_invariant(result), ("occt", MeshInvariant::Finite));
    }

    #[test]
    fn warn_still_refuses_an_out_of_range_index() {
        let result = admit_mesh(
            out_of_range_index_triangle(),
            0.0,
            MeshContractMode::Warn,
            KernelId::Occt,
        );
        assert_eq!(
            refused_invariant(result),
            ("occt", MeshInvariant::IndexValid)
        );
    }

    #[test]
    fn admit_at_edge_under_enforce_refuses_an_open_triangle_with_one_labelled_fallback_warning() {
        let (admitted, diags) = edge(open_triangle_mesh(), MeshContractMode::Enforce);
        assert!(admitted.is_none(), "Enforce refuses the open triangle");
        assert_one_labelled_warning(
            &diags,
            &refusal_warning(open_triangle_mesh(), MeshContractMode::Enforce),
        );
    }

    #[test]
    fn admit_at_edge_under_warn_admits_an_open_triangle_with_one_labelled_waiver_warning() {
        let (admitted, diags) = edge(open_triangle_mesh(), MeshContractMode::Warn);
        let vm = admitted.expect("Warn waives the open triangle's Closed obligation");
        assert_eq!(
            vm.waiver().map(|v| v.invariant),
            Some(MeshInvariant::Closed)
        );
        assert_one_labelled_warning(&diags, &waiver_warning(&vm));
    }

    /// A Warn refusal degrades like an Enforce one.
    #[test]
    fn admit_at_edge_under_warn_refuses_a_non_finite_mesh_as_a_fallback() {
        let (admitted, diags) = edge(non_finite_triangle_mesh(), MeshContractMode::Warn);
        assert!(admitted.is_none(), "no posture waives Finite");
        assert_one_labelled_warning(
            &diags,
            &refusal_warning(non_finite_triangle_mesh(), MeshContractMode::Warn),
        );
    }

    #[test]
    fn admit_at_edge_admits_a_valid_mesh_silently() {
        let (admitted, diags) = edge(minimal_valid_mesh(false), MeshContractMode::Enforce);
        let vm = admitted.expect("a closed, outward-wound tetra satisfies every obligation");
        assert!(vm.waiver().is_none());
        assert!(
            diags.is_empty(),
            "a clean admission says nothing: {diags:?}"
        );
    }
}
