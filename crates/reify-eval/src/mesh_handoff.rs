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
                        // pdiag:allow — code-less like its edge's degradation warnings; debt: task 12823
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
                    // pdiag:allow — code-less like its edge's degradation warnings; debt: task 12823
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
    use reify_core::KernelId;
    use reify_ir::geometry::{MeshContractMode, MeshInvariant, ValidatedMesh};
    use reify_ir::{GeometryError, Mesh};
    use reify_test_support::mesh_fixtures::open_triangle_mesh;
    use reify_test_support::minimal_valid_mesh;

    use super::{admit_mesh, waiver_error};

    fn nan_triangle() -> Mesh {
        Mesh {
            vertices: vec![f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            normals: None,
        }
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
        let result = admit_mesh(nan_triangle(), 0.0, MeshContractMode::Warn, KernelId::Occt);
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
}
