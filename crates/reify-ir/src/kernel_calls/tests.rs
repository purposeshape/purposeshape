use crate::dense_sdf::{DenseSdfGrid, ImplicitOptions};
use crate::geometry::{MeshContractMode, ValidatedMesh};
use crate::kernel_calls;
use crate::{
    BRepKind, ElementOrderTag, ExportError, ExportFormat, GeometryError, GeometryHandle,
    GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, InterpolationKind, Mesh,
    MeshIngest, MultiBody, QueryError, SampledField, SampledGridKind, TessError,
    TopologyExtraction, Value, VolumeConnectivity, VolumeMesh, VolumeMeshing, VoxelResolution,
    VoxelSurfacing, Voxelization,
};
use reify_core::hash::ContentHash;

/// Serves [`TopologyExtraction`], [`MultiBody`], [`MeshIngest`],
/// [`Voxelization`], [`VoxelSurfacing`] and [`VolumeMeshing`] through its
/// accessors and overrides no flat method, so an answer it gives came
/// through the accessor. Every answer is derived from the arguments.
struct ServingKernel;

impl TopologyExtraction for ServingKernel {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle, GeometryHandleId(10)])
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle, GeometryHandleId(20)])
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle, GeometryHandleId(30)])
    }
}

impl MultiBody for ServingKernel {
    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError> {
        match op {
            GeometryOp::Split { target, .. } => Ok(vec![*target, GeometryHandleId(40)]),
            other => Err(GeometryError::OperationFailed(format!(
                "ServingKernel splits only Split ops, got {other:?}"
            ))),
        }
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        Ok(GeometryHandle {
            id: GeometryHandleId(100 + handles.len() as u64),
            repr: Some(BRepKind::Compound),
        })
    }
}

impl MeshIngest for ServingKernel {
    fn ingest_mesh(&mut self, mesh: &ValidatedMesh) -> Result<GeometryHandle, GeometryError> {
        Ok(mesh_handle(1000 + mesh.mesh().indices.len() as u64))
    }

    fn register_mesh_handle(
        &mut self,
        mesh: &ValidatedMesh,
    ) -> Result<GeometryHandle, GeometryError> {
        Ok(mesh_handle(2000 + mesh.mesh().indices.len() as u64))
    }
}

impl Voxelization for ServingKernel {
    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &ValidatedMesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError> {
        Ok(mesh_handle(
            resolution_echo(resolution) + mesh.mesh().indices.len() as u64,
        ))
    }

    fn densify_grid_to_sampled(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError> {
        Ok(sampled_field_named(format!("densified-{}", handle.0)))
    }

    fn ingest_dense_sdf(
        &mut self,
        _grid: &DenseSdfGrid,
        _opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "ServingKernel does not ingest dense SDF grids".into(),
        ))
    }
}

impl VoxelSurfacing for ServingKernel {
    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        Ok(Mesh {
            vertices: vec![
                handle.0 as f32,
                iso_level as f32,
                f32::from(u8::from(adaptive)),
            ],
            indices: vec![],
            normals: None,
        })
    }

    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash {
        ContentHash(u128::from(iso_level.to_bits()) * 2 + u128::from(adaptive))
    }
}

impl VolumeMeshing for ServingKernel {
    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        Ok(tagged_tet(vec![handle.0 as f32], ElementOrderTag::P1))
    }

    fn mesh_surface_to_volume(
        &self,
        surface: &ValidatedMesh,
        element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        Ok(tagged_tet(surface.mesh().vertices.clone(), element_order))
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        _surface: &ValidatedMesh,
        element_order: ElementOrderTag,
        face_anchors: &[(GeometryHandleId, [f64; 3])],
        match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        Ok(tagged_tet(
            vec![face_anchors.len() as f32, match_tolerance as f32],
            element_order,
        ))
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        Ok(GeometryHandleId(5000 + vm.vertices.len() as u64))
    }
}

impl GeometryKernel for ServingKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "ServingKernel does not execute".into(),
        ))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "ServingKernel does not query".into(),
        ))
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::InvalidHandle(handle))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "ServingKernel does not tessellate".into(),
        ))
    }

    fn reset(&mut self) {}

    fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
        Some(self)
    }

    fn multi_body(&mut self) -> Option<&mut dyn MultiBody> {
        Some(self)
    }

    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        Some(self)
    }

    fn voxelization(&mut self) -> Option<&mut dyn Voxelization> {
        Some(self)
    }

    fn voxel_surfacing(&self) -> Option<&dyn VoxelSurfacing> {
        Some(self)
    }

    fn volume_meshing(&self) -> Option<&dyn VolumeMeshing> {
        Some(self)
    }

    crate::no_kernel_capabilities!(
        op_history,
        shape_release,
        brep_probe,
        batch_query,
        optioned_export,
        topology_tessellation,
        attribute_hook
    );
}

/// Serves [`MeshIngest`] and nothing else (in particular no
/// [`Voxelization`]), and overrides no flat method. Its answers differ from
/// [`ServingKernel`]'s so a test can tell which kernel answered.
struct MeshIngestOnlyKernel;

impl MeshIngest for MeshIngestOnlyKernel {
    fn ingest_mesh(&mut self, mesh: &ValidatedMesh) -> Result<GeometryHandle, GeometryError> {
        Ok(mesh_handle(7000 + mesh.mesh().indices.len() as u64))
    }

    fn register_mesh_handle(
        &mut self,
        mesh: &ValidatedMesh,
    ) -> Result<GeometryHandle, GeometryError> {
        Ok(mesh_handle(8000 + mesh.mesh().indices.len() as u64))
    }
}

impl GeometryKernel for MeshIngestOnlyKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "MeshIngestOnlyKernel does not execute".into(),
        ))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "MeshIngestOnlyKernel does not query".into(),
        ))
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::InvalidHandle(handle))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "MeshIngestOnlyKernel does not tessellate".into(),
        ))
    }

    fn reset(&mut self) {}

    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        Some(self)
    }

    crate::no_kernel_capabilities!(
        topology_extraction,
        multi_body,
        op_history,
        voxelization,
        shape_release,
        voxel_surfacing,
        volume_meshing,
        brep_probe,
        batch_query,
        optioned_export,
        topology_tessellation,
        attribute_hook
    );
}

/// Serves no capability.
struct NoCapabilityKernel;

impl GeometryKernel for NoCapabilityKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(
            "NoCapabilityKernel does not execute".into(),
        ))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(
            "NoCapabilityKernel does not query".into(),
        ))
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::InvalidHandle(handle))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(
            "NoCapabilityKernel does not tessellate".into(),
        ))
    }

    fn reset(&mut self) {}

    crate::no_kernel_capabilities!();
}

/// A mesh-repr handle (no B-rep sub-shape) with id `id`.
fn mesh_handle(id: u64) -> GeometryHandle {
    GeometryHandle {
        id: GeometryHandleId(id),
        repr: None,
    }
}

/// [`ServingKernel`]'s at-resolution id base: one per [`VoxelResolution`]
/// variant, plus the requested length in whole millimetres, so the answer
/// echoes the resolution it was asked for.
fn resolution_echo(resolution: VoxelResolution) -> u64 {
    match resolution {
        VoxelResolution::HonestFloor => 3000,
        VoxelResolution::TargetVoxelSize(size) => 4000 + (size * 1000.0).round() as u64,
        VoxelResolution::MinFeature(feature) => 6000 + (feature * 1000.0).round() as u64,
    }
}

/// A one-sample 1D field named `name`.
fn sampled_field_named(name: String) -> SampledField {
    SampledField {
        name,
        kind: SampledGridKind::Regular1D,
        bounds_min: vec![0.0],
        bounds_max: vec![0.0],
        spacing: vec![1.0],
        axis_grids: vec![vec![0.0]],
        interpolation: InterpolationKind::Linear,
        data: vec![0.0],
        oob_emitted: std::sync::atomic::AtomicBool::new(false),
    }
}

/// A one-tet volume mesh of `order` whose vertex buffer is `tag`, so a test
/// can read back which arguments produced it.
fn tagged_tet(tag: Vec<f32>, order: ElementOrderTag) -> VolumeMesh {
    VolumeMesh {
        vertices: tag,
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 0, 0, 0],
            order,
        },
        normals: None,
        boundary: None,
    }
}

/// The closed, outward-wound unit tetrahedron (twelve indices): satisfies
/// every mesh-contract obligation.
fn closed_tetra() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        normals: None,
    }
}

/// [`closed_tetra`] minted as the witness the mesh-consuming methods take.
fn validated_tetra() -> ValidatedMesh {
    closed_tetra()
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect("the closed tetra satisfies every mesh-contract obligation")
}

fn split_op(target: GeometryHandleId) -> GeometryOp {
    GeometryOp::Split {
        target,
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    }
}

/// The facade's topology-extraction absent error: a `QueryFailed` whose text
/// opens with `topology extraction` and closes with `not supported by this
/// kernel`. Asserted by fragments so the whole text keeps one home.
fn assert_topology_extraction_absent(result: Result<Vec<GeometryHandleId>, QueryError>) {
    match result {
        Err(QueryError::QueryFailed(msg)) => {
            assert!(
                msg.starts_with("topology extraction"),
                "absent text should open with `topology extraction`, got {msg:?}"
            );
            assert!(
                msg.ends_with("not supported by this kernel"),
                "absent text should close with `not supported by this kernel`, got {msg:?}"
            );
        }
        other => panic!("expected QueryError::QueryFailed, got {other:?}"),
    }
}

fn assert_operation_failed(result: Result<impl std::fmt::Debug, GeometryError>, expected: &str) {
    match result {
        Err(GeometryError::OperationFailed(msg)) => assert_eq!(msg, expected),
        other => panic!("expected GeometryError::OperationFailed({expected:?}), got {other:?}"),
    }
}

#[test]
fn extract_calls_route_to_the_served_topology_extraction() {
    let h = GeometryHandleId(7);
    let mut kernel = ServingKernel;

    assert_eq!(
        kernel_calls::extract_edges(&mut kernel, h).unwrap(),
        vec![h, GeometryHandleId(10)]
    );
    assert_eq!(
        kernel_calls::extract_faces(&mut kernel, h).unwrap(),
        vec![h, GeometryHandleId(20)]
    );
    assert_eq!(
        kernel_calls::extract_vertices(&mut kernel, h).unwrap(),
        vec![h, GeometryHandleId(30)]
    );
}

#[test]
fn extract_calls_through_a_dyn_kernel_give_the_same_answer() {
    let h = GeometryHandleId(7);
    let mut serving = ServingKernel;
    let kernel: &mut dyn GeometryKernel = &mut serving;

    assert_eq!(
        kernel_calls::extract_edges(kernel, h).unwrap(),
        vec![h, GeometryHandleId(10)]
    );
    assert_eq!(
        kernel_calls::extract_faces(kernel, h).unwrap(),
        vec![h, GeometryHandleId(20)]
    );
    assert_eq!(
        kernel_calls::extract_vertices(kernel, h).unwrap(),
        vec![h, GeometryHandleId(30)]
    );
}

#[test]
fn extract_calls_without_topology_extraction_answer_the_absent_error() {
    let h = GeometryHandleId(7);
    let mut kernel = NoCapabilityKernel;

    assert_topology_extraction_absent(kernel_calls::extract_edges(&mut kernel, h));
    assert_topology_extraction_absent(kernel_calls::extract_faces(&mut kernel, h));
    assert_topology_extraction_absent(kernel_calls::extract_vertices(&mut kernel, h));

    let kernel: &mut dyn GeometryKernel = &mut NoCapabilityKernel;
    assert_topology_extraction_absent(kernel_calls::extract_edges(kernel, h));
}

#[test]
fn multi_body_calls_route_to_the_served_multi_body() {
    let target = GeometryHandleId(3);
    let mut kernel = ServingKernel;

    assert_eq!(
        kernel_calls::execute_split(&mut kernel, &split_op(target)).unwrap(),
        vec![target, GeometryHandleId(40)]
    );
    let compound =
        kernel_calls::make_compound(&mut kernel, &[GeometryHandleId(1), GeometryHandleId(2)])
            .unwrap();
    assert_eq!(compound.id, GeometryHandleId(102));
    assert_eq!(compound.repr, Some(BRepKind::Compound));

    let kernel: &mut dyn GeometryKernel = &mut ServingKernel;
    assert_eq!(
        kernel_calls::execute_split(kernel, &split_op(target)).unwrap(),
        vec![target, GeometryHandleId(40)]
    );
    assert_eq!(
        kernel_calls::make_compound(kernel, &[GeometryHandleId(1)])
            .unwrap()
            .id,
        GeometryHandleId(101)
    );
}

#[test]
fn multi_body_calls_without_multi_body_answer_the_absent_error() {
    let mut kernel = NoCapabilityKernel;

    assert_operation_failed(
        kernel_calls::execute_split(&mut kernel, &split_op(GeometryHandleId(3))),
        "execute_split not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::make_compound(&mut kernel, &[GeometryHandleId(1)]),
        "make_compound not supported by this kernel",
    );
}

fn assert_query_failed(result: Result<impl std::fmt::Debug, QueryError>, expected: &str) {
    match result {
        Err(QueryError::QueryFailed(msg)) => assert_eq!(msg, expected),
        other => panic!("expected QueryError::QueryFailed({expected:?}), got {other:?}"),
    }
}

#[test]
fn mesh_ingest_calls_route_to_the_served_mesh_ingest() {
    let mut kernel = ServingKernel;

    assert_eq!(
        kernel_calls::ingest_mesh(&mut kernel, &validated_tetra())
            .unwrap()
            .id,
        GeometryHandleId(1012)
    );
    assert_eq!(
        kernel_calls::register_mesh_handle(&mut kernel, &validated_tetra())
            .unwrap()
            .id,
        GeometryHandleId(2012)
    );

    let kernel: &mut dyn GeometryKernel = &mut ServingKernel;
    assert_eq!(
        kernel_calls::ingest_mesh(kernel, &validated_tetra()).unwrap().id,
        GeometryHandleId(1012)
    );
    assert_eq!(
        kernel_calls::register_mesh_handle(kernel, &validated_tetra())
            .unwrap()
            .id,
        GeometryHandleId(2012)
    );
}

#[test]
fn voxelization_calls_route_to_the_served_voxelization() {
    let mut kernel = ServingKernel;

    assert_eq!(
        kernel_calls::ingest_mesh_at_resolution(
            &mut kernel,
            &validated_tetra(),
            VoxelResolution::HonestFloor
        )
        .unwrap()
        .id,
        GeometryHandleId(3012)
    );
    assert_eq!(
        kernel_calls::densify_grid_to_sampled(&mut kernel, GeometryHandleId(9))
            .unwrap()
            .name,
        "densified-9"
    );

    let kernel: &mut dyn GeometryKernel = &mut ServingKernel;
    assert_eq!(
        kernel_calls::ingest_mesh_at_resolution(
            kernel,
            &validated_tetra(),
            VoxelResolution::MinFeature(0.002)
        )
        .unwrap()
        .id,
        GeometryHandleId(6014)
    );
    assert_eq!(
        kernel_calls::densify_grid_to_sampled(kernel, GeometryHandleId(11))
            .unwrap()
            .name,
        "densified-11"
    );
}

#[test]
fn ingest_mesh_at_resolution_prefers_voxelization_over_mesh_ingest() {
    // ServingKernel serves both; the Voxelization answer (resolution-derived)
    // wins over its MeshIngest answer (1012).
    let mut kernel = ServingKernel;
    assert_eq!(
        kernel_calls::ingest_mesh_at_resolution(
            &mut kernel,
            &validated_tetra(),
            VoxelResolution::TargetVoxelSize(0.01)
        )
        .unwrap()
        .id,
        GeometryHandleId(4022)
    );
}

#[test]
fn ingest_mesh_at_resolution_without_voxelization_falls_back_to_mesh_ingest() {
    // The resolution is advisory: a kernel that serves MeshIngest but no
    // Voxelization ingests plainly, whatever the request.
    let mut kernel = MeshIngestOnlyKernel;
    for resolution in [
        VoxelResolution::HonestFloor,
        VoxelResolution::TargetVoxelSize(0.01),
        VoxelResolution::MinFeature(0.002),
    ] {
        assert_eq!(
            kernel_calls::ingest_mesh_at_resolution(&mut kernel, &validated_tetra(), resolution)
                .unwrap()
                .id,
            GeometryHandleId(7012),
            "{resolution:?} must fall back to MeshIngest::ingest_mesh"
        );
    }

    let kernel: &mut dyn GeometryKernel = &mut MeshIngestOnlyKernel;
    assert_eq!(
        kernel_calls::ingest_mesh_at_resolution(kernel, &validated_tetra(), VoxelResolution::HonestFloor)
            .unwrap()
            .id,
        GeometryHandleId(7012)
    );
}

#[test]
fn densify_on_a_mesh_ingest_only_kernel_answers_the_absent_error() {
    // The fallback is ingest_mesh_at_resolution's alone.
    let mut kernel = MeshIngestOnlyKernel;
    assert_query_failed(
        kernel_calls::densify_grid_to_sampled(&mut kernel, GeometryHandleId(1)),
        "densify_grid_to_sampled not supported by this kernel",
    );
}

#[test]
fn voxel_surfacing_calls_route_to_the_served_voxel_surfacing() {
    let kernel = ServingKernel;
    let surfaced =
        kernel_calls::realize_mesh_from_voxel(&kernel, GeometryHandleId(4), 0.5, true).unwrap();
    assert_eq!(surfaced.vertices, vec![4.0, 0.5, 1.0]);

    let kernel: &dyn GeometryKernel = &ServingKernel;
    let surfaced =
        kernel_calls::realize_mesh_from_voxel(kernel, GeometryHandleId(6), 0.25, false).unwrap();
    assert_eq!(surfaced.vertices, vec![6.0, 0.25, 0.0]);
}

#[test]
fn volume_meshing_calls_route_to_the_served_volume_meshing() {
    let kernel = ServingKernel;

    assert_eq!(
        kernel_calls::volume_mesh(&kernel, GeometryHandleId(12))
            .unwrap()
            .vertices,
        vec![12.0]
    );
    let surface = validated_tetra();
    let produced =
        kernel_calls::mesh_surface_to_volume(&kernel, &surface, ElementOrderTag::P2).unwrap();
    assert_eq!(
        produced.vertices,
        surface.mesh().vertices,
        "the serving impl must receive the witness's mesh"
    );
    assert_eq!(produced.element_order(), Some(ElementOrderTag::P2));

    let anchors = [
        (GeometryHandleId(1), [0.0, 0.0, 0.0]),
        (GeometryHandleId(2), [1.0, 0.0, 0.0]),
    ];
    let attributed = kernel_calls::mesh_surface_to_volume_attributed(
        &kernel,
        &surface,
        ElementOrderTag::P1,
        &anchors,
        0.5,
    )
    .unwrap();
    assert_eq!(attributed.vertices, vec![2.0, 0.5]);
    assert_eq!(attributed.element_order(), Some(ElementOrderTag::P1));

    assert_eq!(
        kernel_calls::store_volume_mesh(&kernel, tagged_tet(vec![0.0; 6], ElementOrderTag::P1))
            .unwrap(),
        GeometryHandleId(5006)
    );

    let kernel: &dyn GeometryKernel = &ServingKernel;
    assert_eq!(
        kernel_calls::volume_mesh(kernel, GeometryHandleId(13))
            .unwrap()
            .vertices,
        vec![13.0]
    );
    assert_eq!(
        kernel_calls::store_volume_mesh(kernel, tagged_tet(vec![0.0; 3], ElementOrderTag::P1))
            .unwrap(),
        GeometryHandleId(5003)
    );
}

#[test]
fn mesh_voxel_and_volume_calls_without_the_capability_answer_the_absent_error() {
    let h = GeometryHandleId(1);
    let mut kernel = NoCapabilityKernel;

    assert_operation_failed(
        kernel_calls::ingest_mesh(&mut kernel, &validated_tetra()),
        "ingest_mesh not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::register_mesh_handle(&mut kernel, &validated_tetra()),
        "register_mesh_handle not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::ingest_mesh_at_resolution(
            &mut kernel,
            &validated_tetra(),
            VoxelResolution::HonestFloor,
        ),
        "ingest_mesh_at_resolution not supported by this kernel",
    );
    assert_query_failed(
        kernel_calls::densify_grid_to_sampled(&mut kernel, h),
        "densify_grid_to_sampled not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::realize_mesh_from_voxel(&kernel, h, 0.0, false),
        "realize_mesh_from_voxel not supported by this kernel",
    );
    assert_query_failed(
        kernel_calls::volume_mesh(&kernel, h),
        "volume_mesh not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::mesh_surface_to_volume(&kernel, &validated_tetra(), ElementOrderTag::P1),
        "mesh_surface_to_volume not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::mesh_surface_to_volume_attributed(
            &kernel,
            &validated_tetra(),
            ElementOrderTag::P1,
            &[],
            0.1,
        ),
        "mesh_surface_to_volume_attributed not supported by this kernel",
    );
    assert_operation_failed(
        kernel_calls::store_volume_mesh(&kernel, tagged_tet(vec![0.0; 3], ElementOrderTag::P1)),
        "store_volume_mesh not supported by this kernel",
    );

    // The same answers through trait objects, for a `&mut` and a `&`
    // capability each.
    let kernel: &mut dyn GeometryKernel = &mut NoCapabilityKernel;
    assert_operation_failed(
        kernel_calls::ingest_mesh(kernel, &validated_tetra()),
        "ingest_mesh not supported by this kernel",
    );
    let kernel: &dyn GeometryKernel = &NoCapabilityKernel;
    assert_query_failed(
        kernel_calls::volume_mesh(kernel, h),
        "volume_mesh not supported by this kernel",
    );
}
