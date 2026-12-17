//! `MockGeometryKernel` and `VolumeMeshProducerKernel` serve the mesh-ingest,
//! voxel-surfacing and volume-meshing capabilities through their accessors,
//! so `reify_ir::kernel_calls` reaches them. The mock serves mesh ingest only
//! once `with_mesh_ingest` configures it, minting ids from the first id the
//! caller picks and logging them in `ingested_handles_ref()`.

mod mock_kernel_fixtures;

use std::collections::BTreeSet;

use mock_kernel_fixtures::{box_op, unit_tet};
use reify_ir::{
    ElementOrderTag, GeometryError, GeometryHandleId, GeometryKernel, KernelCapability, Mesh,
    QueryError, TessError, VolumeMesh, VoxelResolution, kernel_calls,
    unsupported_attributed_volume_meshing,
};
use reify_test_support::kernel_capabilities::served_capabilities;
use reify_test_support::mocks::MockGeometryKernel;
use reify_test_support::volume_mesh_producer::VolumeMeshProducerKernel;

fn triangle() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    }
}

fn ids(raw: &[u64]) -> Vec<GeometryHandleId> {
    raw.iter().copied().map(GeometryHandleId).collect()
}

/// The message of the `OperationFailed` that `result` must be.
fn operation_failed_message<T: std::fmt::Debug>(result: Result<T, GeometryError>) -> String {
    match result {
        Err(GeometryError::OperationFailed(msg)) => msg,
        other => panic!("expected GeometryError::OperationFailed(_), got {other:?}"),
    }
}

/// The text of `unsupported_attributed_volume_meshing::<K>()`.
fn attributed_absence_message<K: ?Sized>() -> String {
    operation_failed_message::<()>(Err(unsupported_attributed_volume_meshing::<K>()))
}

#[test]
fn mock_serves_voxel_surfacing_and_volume_meshing_and_mesh_ingest_only_when_configured() {
    let served = served_capabilities(&mut MockGeometryKernel::new());
    for capability in [
        KernelCapability::VoxelSurfacing,
        KernelCapability::VolumeMeshing,
    ] {
        assert!(
            served.contains(&capability),
            "Mock serves {capability:?}; served {served:?}"
        );
    }
    for capability in [KernelCapability::MeshIngest, KernelCapability::Voxelization] {
        assert!(
            !served.contains(&capability),
            "an unconfigured Mock does not serve {capability:?}; served {served:?}"
        );
    }

    let served = served_capabilities(&mut MockGeometryKernel::new().with_mesh_ingest(1000));
    assert!(
        served.contains(&KernelCapability::MeshIngest),
        "with_mesh_ingest serves MeshIngest; served {served:?}"
    );
    assert!(
        !served.contains(&KernelCapability::Voxelization),
        "with_mesh_ingest serves no Voxelization; served {served:?}"
    );
}

#[test]
fn with_mesh_ingest_mints_from_the_first_id_and_logs_every_minted_id_in_call_order() {
    let mock = MockGeometryKernel::new().with_mesh_ingest(1000);
    let ingested = mock.ingested_handles_ref();
    let mut kernel: Box<dyn GeometryKernel> = Box::new(mock);

    let first = kernel_calls::ingest_mesh(kernel.as_mut(), &triangle()).unwrap();
    let second = kernel_calls::register_mesh_handle(kernel.as_mut(), &triangle()).unwrap();
    let third = kernel_calls::ingest_mesh(kernel.as_mut(), &triangle()).unwrap();

    assert_eq!(
        vec![first.id, second.id, third.id],
        ids(&[1000, 1001, 1002]),
        "ingest_mesh and register_mesh_handle share one counter"
    );
    assert_eq!(*ingested.lock().unwrap(), ids(&[1000, 1001, 1002]));
}

#[test]
fn a_minted_ingest_id_is_live_under_strict_handles() {
    let mut kernel: Box<dyn GeometryKernel> = Box::new(
        MockGeometryKernel::new()
            .with_mesh_ingest(1000)
            .strict_handles(),
    );

    let minted = kernel_calls::ingest_mesh(kernel.as_mut(), &triangle())
        .unwrap()
        .id;

    let surfaced = kernel_calls::realize_mesh_from_voxel(kernel.as_ref(), minted, 0.0, false);
    assert!(
        surfaced.is_ok(),
        "a minted ingest id is live; got {surfaced:?}"
    );
    let tessellated = kernel.tessellate(minted, 0.1);
    assert!(
        tessellated.is_ok(),
        "a minted ingest id is live; got {tessellated:?}"
    );

    let unminted = GeometryHandleId(1001);
    let refused = kernel.tessellate(unminted, 0.1);
    assert!(
        matches!(refused, Err(TessError::InvalidHandle(id)) if id == unminted),
        "an id the ingest counter has not reached is still refused; got {refused:?}"
    );
}

#[test]
fn without_with_mesh_ingest_ingest_answers_the_facade_absent_error() {
    let mut kernel = MockGeometryKernel::new();
    assert_eq!(
        operation_failed_message(kernel_calls::ingest_mesh(&mut kernel, &triangle())),
        "ingest_mesh not supported by this kernel"
    );
    assert_eq!(
        operation_failed_message(kernel_calls::register_mesh_handle(&mut kernel, &triangle())),
        "register_mesh_handle not supported by this kernel"
    );
}

#[test]
fn ingest_mesh_at_resolution_on_a_mesh_ingest_mock_mints_like_ingest_mesh() {
    let mock = MockGeometryKernel::new().with_mesh_ingest(2000);
    let ingested = mock.ingested_handles_ref();
    let mut kernel = mock;

    let handle = kernel_calls::ingest_mesh_at_resolution(
        &mut kernel,
        &triangle(),
        VoxelResolution::MinFeature(0.001),
    )
    .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2000));
    assert_eq!(*ingested.lock().unwrap(), ids(&[2000]));
}

#[test]
fn mock_voxel_surfacing_surfaces_a_live_handle_and_hashes_options_distinctly() {
    let mut kernel = MockGeometryKernel::new();
    let live = kernel.execute(&box_op()).unwrap().id;

    let surfaced = kernel_calls::realize_mesh_from_voxel(&kernel, live, 0.0, false)
        .expect("the mock surfaces any live handle");
    assert!(
        !surfaced.indices.is_empty(),
        "the surfaced mesh is non-empty"
    );

    let surfacing = kernel
        .voxel_surfacing()
        .expect("the mock serves VoxelSurfacing");
    let hashes: Vec<_> = [(0.0, false), (0.0, true), (0.5, false), (0.5, true)]
        .into_iter()
        .map(|(iso_level, adaptive)| surfacing.surface_options_content_hash(iso_level, adaptive))
        .collect();
    let distinct: BTreeSet<u128> = hashes.iter().map(|hash| hash.0).collect();
    assert_eq!(
        distinct.len(),
        hashes.len(),
        "each (iso_level, adaptive) pair hashes differently: {hashes:?}"
    );
    assert!(
        !distinct.contains(&0),
        "no options hash is the NO_OPTIONS sentinel: {hashes:?}"
    );
}

#[test]
fn mock_volume_meshing_reads_back_its_output_and_refuses_production() {
    let mut kernel = MockGeometryKernel::new()
        .with_volume_mesh_output(unit_tet())
        .strict_handles();
    let live = kernel.execute(&box_op()).unwrap().id;

    assert_eq!(
        kernel_calls::volume_mesh(&kernel, live).unwrap().vertices,
        unit_tet().vertices
    );
    let unknown = GeometryHandleId(42);
    let refused = kernel_calls::volume_mesh(&kernel, unknown);
    assert!(
        matches!(refused, Err(QueryError::InvalidHandle(id)) if id == unknown),
        "a strict mock refuses an unknown handle; got {refused:?}"
    );

    let produced = operation_failed_message(kernel_calls::mesh_surface_to_volume(
        &kernel,
        &triangle(),
        ElementOrderTag::P1,
    ));
    assert!(
        produced.contains("MockGeometryKernel"),
        "the refusal names the mock: {produced:?}"
    );
    let stored = operation_failed_message(kernel_calls::store_volume_mesh(&kernel, unit_tet()));
    assert!(
        stored.contains("MockGeometryKernel"),
        "the refusal names the mock: {stored:?}"
    );
    assert_eq!(
        operation_failed_message(kernel_calls::mesh_surface_to_volume_attributed(
            &kernel,
            &triangle(),
            ElementOrderTag::P1,
            &[(GeometryHandleId(1), [0.0, 0.0, 0.0])],
            1e-6,
        )),
        attributed_absence_message::<MockGeometryKernel>()
    );
}

fn tet(apex_z: f32) -> VolumeMesh {
    let mut mesh = unit_tet();
    mesh.vertices[11] = apex_z;
    mesh
}

#[test]
fn volume_mesh_producer_serves_exactly_volume_meshing() {
    assert_eq!(
        served_capabilities(&mut VolumeMeshProducerKernel::new(tet(1.0))),
        BTreeSet::from([KernelCapability::VolumeMeshing])
    );
    assert_eq!(
        served_capabilities(&mut VolumeMeshProducerKernel::write_only(tet(1.0))),
        BTreeSet::from([KernelCapability::VolumeMeshing])
    );
}

#[test]
fn volume_mesh_producer_meshes_stores_and_reads_back_through_the_facade() {
    let producer = VolumeMeshProducerKernel::new(tet(2.0));
    let kernel: &dyn GeometryKernel = &producer;

    let meshed = kernel_calls::mesh_surface_to_volume(kernel, &triangle(), ElementOrderTag::P1)
        .expect("the producer meshes any surface");
    assert_eq!(meshed.vertices, tet(2.0).vertices);

    let first = kernel_calls::store_volume_mesh(kernel, tet(3.0)).unwrap();
    let second = kernel_calls::store_volume_mesh(kernel, tet(4.0)).unwrap();
    assert_ne!(first, second);
    assert_eq!(
        kernel_calls::volume_mesh(kernel, first).unwrap().vertices,
        tet(3.0).vertices
    );
    assert_eq!(
        kernel_calls::volume_mesh(kernel, second).unwrap().vertices,
        tet(4.0).vertices
    );

    let foreign = GeometryHandleId(1);
    let refused = kernel_calls::volume_mesh(kernel, foreign);
    assert!(
        matches!(refused, Err(QueryError::InvalidHandle(id)) if id == foreign),
        "a handle the producer did not mint reads back nothing; got {refused:?}"
    );

    assert_eq!(
        operation_failed_message(kernel_calls::mesh_surface_to_volume_attributed(
            kernel,
            &triangle(),
            ElementOrderTag::P1,
            &[(GeometryHandleId(1), [0.0, 0.0, 0.0])],
            1e-6,
        )),
        attributed_absence_message::<VolumeMeshProducerKernel>()
    );
}

#[test]
fn write_only_volume_mesh_producer_stores_but_reads_back_nothing_through_the_facade() {
    let producer = VolumeMeshProducerKernel::write_only(tet(1.0));

    let minted = kernel_calls::store_volume_mesh(&producer, tet(2.0))
        .expect("a write-only producer still stores");

    let read_back = kernel_calls::volume_mesh(&producer, minted);
    assert!(
        matches!(read_back, Err(QueryError::QueryFailed(_))),
        "a write-only producer reads nothing back; got {read_back:?}"
    );
}
