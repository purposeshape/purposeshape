//! The INV-GEO-4 `GeometryKernel` contract core, instantiated against `GmshKernel`.
//! It also pins the kernel's `reset`: every stored volume mesh is freed.
//! Meshing-service ε #8288 deletes this file together with gmsh's `GeometryKernel` impl (PRD L17).

reify_test_support::assert_kernel_contract!(core;
    reify_kernel_gmsh::GmshKernel::new,
    fixture = none,
    probe = reify_ir::GeometryQuery::Volume,
);

reify_test_support::assert_kernel_contract!(unsupported("Gmsh"); reify_kernel_gmsh::GmshKernel::new);

/// Gmsh's handles name stored volume meshes, which it never tessellates, so
/// this reads them back through `volume_mesh` rather than through the shared
/// tessellation-based reset helper.
#[test]
fn reset_frees_every_stored_volume_mesh() {
    use reify_ir::{
        ElementOrderTag, GeometryKernel, QueryError, VolumeConnectivity, VolumeMesh, VolumeMeshing,
    };

    let one_tet = || VolumeMesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    let mut kernel = reify_kernel_gmsh::GmshKernel::new();
    let before =
        VolumeMeshing::store_volume_mesh(&kernel, one_tet()).expect("Gmsh stores a volume mesh");
    assert!(
        kernel.volume_mesh(before).is_ok(),
        "the stored mesh {before:?} reads back"
    );

    kernel.reset();
    let refused = kernel.volume_mesh(before).map(|_| ());
    assert!(
        matches!(refused, Err(QueryError::InvalidHandle(h)) if h == before),
        "after reset the pre-reset volume mesh {before:?} must be refused with \
         QueryError::InvalidHandle; got {refused:?}"
    );
    let after = VolumeMeshing::store_volume_mesh(&kernel, one_tet())
        .expect("Gmsh stores a volume mesh after reset");
    assert_ne!(
        after, before,
        "the first volume mesh stored after reset reuses the id {before:?}"
    );
}
