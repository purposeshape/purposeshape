//! Manifold's `MeshIngest` takes a minted `ValidatedMesh` and trusts it
//! (kernel-interface ζ₂, INV-GEO-1): it builds from the witness's weld and
//! does not re-validate. A waived semantic violation therefore reaches
//! Manifold's own manifoldness check, which still refuses it as
//! `OperationFailed`, never as a second `MeshContractViolation`.

use reify_ir::geometry::{MeshContractMode, MeshInvariant};
use reify_ir::{GeometryError, GeometryKernel, Mesh, MeshIngest};
use reify_kernel_manifold::kernel::ManifoldKernel;
use reify_test_support::mesh_fixtures::{F32_STORAGE_REL, assert_rel, unwelded_prismatic_box_mesh};
use reify_test_support::validated;

/// Enclosed volume of a closed, outward-wound triangle mesh by the divergence
/// theorem (`Σ a · (b × c) / 6`), accumulated in `f64`.
fn enclosed_volume(mesh: &Mesh) -> f64 {
    let p = |i: u32| {
        let k = i as usize * 3;
        [
            f64::from(mesh.vertices[k]),
            f64::from(mesh.vertices[k + 1]),
            f64::from(mesh.vertices[k + 2]),
        ]
    };
    mesh.indices
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let bxc = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            (a[0] * bxc[0] + a[1] * bxc[1] + a[2] * bxc[2]) / 6.0
        })
        .sum()
}

/// A closed box whose 6 faces each carry their own 4 corner copies (the shape
/// OCCT tessellation emits) ingests into Manifold, which builds the solid from
/// the witness's weld: the stored solid encloses exactly `lx·ly·lz`.
///
/// Manifold answers no `GeometryQuery::Volume`, so the volume is read from the
/// handle's own tessellation.
#[test]
fn closed_unwelded_box_witness_ingests_with_its_exact_volume() {
    let (lx, ly, lz) = (2.0_f32, 3.0_f32, 5.0_f32);
    let vm = validated(unwelded_prismatic_box_mesh(lx, ly, lz));
    assert_eq!(
        vm.mesh().vertices.len() / 3,
        24,
        "fixture must be per-face unwelded"
    );

    let mut kernel = ManifoldKernel::new();
    let handle = kernel
        .ingest_mesh(&vm)
        .expect("a closed box witness must ingest into Manifold");

    let stored = kernel
        .tessellate(handle.id, 0.0)
        .expect("the ingested solid must tessellate");
    assert_rel(
        enclosed_volume(&stored),
        f64::from(lx) * f64::from(ly) * f64::from(lz),
        F32_STORAGE_REL,
        "volume of the ingested unwelded box",
    );
}

/// An open box (one face's two triangles dropped) can only be minted under
/// Warn, which waives its Closed violation into the witness. Manifold trusts
/// the witness and does not re-check the contract, so the open surface
/// reaches `Manifold::from_mesh_f64`, whose own manifoldness check refuses it
/// as the generic `OperationFailed`.
#[test]
fn waived_open_box_is_refused_by_from_mesh_f64_not_by_a_second_contract_check() {
    let mut open = unwelded_prismatic_box_mesh(2.0, 3.0, 5.0);
    // Drop the +X face: its two triangles are the last six indices.
    open.indices.truncate(open.indices.len() - 6);

    let vm = open
        .into_validated(0.0, MeshContractMode::Warn)
        .expect("Warn waives the Closed violation of an open, finite, index-valid box");
    assert_eq!(
        vm.waiver().map(|v| v.invariant),
        Some(MeshInvariant::Closed),
        "the Warn mint must carry the waived Closed violation"
    );

    let mut kernel = ManifoldKernel::new();
    match kernel.ingest_mesh(&vm) {
        Err(GeometryError::OperationFailed(msg)) => assert!(
            msg.contains("from_mesh_f64"),
            "the refusal must come from Manifold's own from_mesh_f64 check, got: {msg}"
        ),
        Err(e @ GeometryError::MeshContractViolation { .. }) => panic!(
            "Manifold must trust the witness and not re-validate the mesh contract, got: {e:?}"
        ),
        other => panic!("an open box must not ingest into Manifold, got: {other:?}"),
    }
}
