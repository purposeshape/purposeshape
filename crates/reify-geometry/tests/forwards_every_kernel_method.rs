//! The delegating kernels `SingleKernelHolder` and test support's
//! `ObservingKernel` must forward every `GeometryKernel` method to their
//! inner kernel, and with no kernel registered `SingleKernelHolder` must
//! answer every method as `Unregistered` does: no accessor serves a
//! capability, and each flat method returns its trait default. The core
//! methods and the capability accessors have no default, so omitting one
//! does not compile; a flat method's default still silently masks a missing
//! forward, so this guard enumerates the trait's methods from reify-ir's
//! source: a new trait method fails
//! `harness_calls_every_trait_method_exactly_once` until `call_every_method`
//! calls it, and fails each `*_forwards_every_method_to_inner_kernel` test
//! until `RecordingKernel` overrides it and the delegator forwards it.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use reify_core::hash::ContentHash;
use reify_geometry::SingleKernelHolder;
use reify_ir::{
    AttributeHistory, BRepKind, BRepProbe, BatchQuery, BoundaryTopology, DenseSdfGrid,
    ElementOrderTag, ExportError, ExportFormat, ExportOptions, ExportWarning, FeatureId,
    GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery,
    ImplicitOptions, KernelAttributeHook, KernelAttributeOutcome, KernelCapability, Mesh,
    MeshIngest, MultiBody, OpControl, OpHistory, OptionedExport, QueryError, SampledField,
    ShapeRelease, TessError, TessellatedBody, TopologyAttributeTable, TopologyExtraction,
    TopologyTessellation, Value, VolumeConnectivity, VolumeMesh, VolumeMeshing, VoxelResolution,
    VoxelSurfacing, Voxelization, has_capability,
};
use reify_test_support::kernel_capabilities::{geometry_kernel_method_names, served_capabilities};
use reify_test_support::kernel_doubles::ObservingKernel;
use strum::IntoEnumIterator;

/// Records every method invoked on it, and answers each with a value that is
/// not the trait default's and is derived from its arguments, so a forward
/// that drops the call, substitutes the default, or passes the wrong argument
/// changes the observed output.
struct RecordingKernel {
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl RecordingKernel {
    fn new() -> (Self, Arc<Mutex<Vec<&'static str>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        (Self { log: log.clone() }, log)
    }

    fn record(&self, name: &'static str) {
        self.log.lock().unwrap().push(name);
    }

    /// An answer for a method whose success type has no room for its
    /// arguments: the error message echoes them verbatim.
    fn echoed(method: &str, args: &dyn std::fmt::Debug) -> GeometryError {
        GeometryError::OperationFailed(format!("{method} {args:?}"))
    }

    fn solid(id: u64) -> GeometryHandle {
        GeometryHandle {
            id: GeometryHandleId(id),
            repr: Some(BRepKind::Solid),
        }
    }

    fn tets(vertices: Vec<f32>, order: ElementOrderTag) -> VolumeMesh {
        VolumeMesh {
            vertices,
            connectivity: VolumeConnectivity::Tet {
                indices: vec![],
                order,
            },
            normals: None,
            boundary: None,
        }
    }
}

impl KernelAttributeHook for RecordingKernel {
    fn propagate_attributes(
        &self,
        _table: &mut TopologyAttributeTable,
        _op: &GeometryOp,
        _parent_handles: &[GeometryHandleId],
        _result_handle: GeometryHandleId,
        _splitting_feature_id: &FeatureId,
    ) -> Result<KernelAttributeOutcome, QueryError> {
        Ok(KernelAttributeOutcome::Propagated)
    }
}

impl GeometryKernel for RecordingKernel {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        self.record("execute");
        Err(Self::echoed("execute", op))
    }

    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        <Self as OpHistory>::execute_with_history(self, op)
    }

    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        <Self as OpHistory>::execute_with_history_controlled(self, op, control)
    }

    fn reset(&mut self) {
        self.record("reset");
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        <Self as ShapeRelease>::release(self, handle)
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.record("query");
        Ok(Value::String(format!("query {query:?}")))
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        <Self as BatchQuery>::query_many(self, queries)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        self.record("export");
        write!(writer, "export {handle:?} {format:?}")
            .map_err(|e| ExportError::IoError(e.to_string()))
    }

    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        <Self as OptionedExport>::export_with_options(self, handle, format, options, writer)
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.record("tessellate");
        Ok(Mesh {
            vertices: vec![handle.0 as f32, tolerance as f32],
            indices: vec![],
            normals: None,
        })
    }

    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        <Self as TopologyTessellation>::tessellate_with_topology(self, handle, tolerance)
    }

    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as TopologyExtraction>::extract_edges(self, handle)
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as TopologyExtraction>::extract_faces(self, handle)
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as TopologyExtraction>::extract_vertices(self, handle)
    }

    fn densify_grid_to_sampled(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError> {
        <Self as Voxelization>::densify_grid_to_sampled(self, handle)
    }

    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError> {
        <Self as MultiBody>::execute_split(self, op)
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        <Self as MultiBody>::make_compound(self, handles)
    }

    fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        <Self as MeshIngest>::ingest_mesh(self, mesh)
    }

    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &Mesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError> {
        <Self as Voxelization>::ingest_mesh_at_resolution(self, mesh, resolution)
    }

    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        <Self as MeshIngest>::register_mesh_handle(self, mesh)
    }

    fn ingest_dense_sdf(
        &mut self,
        grid: &DenseSdfGrid,
        opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError> {
        <Self as Voxelization>::ingest_dense_sdf(self, grid, opts)
    }

    fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> {
        self.record("attribute_hook");
        Some(self)
    }

    fn measure_mesh_deviation(&self, handle: GeometryHandleId, mesh: &Mesh) -> Option<f64> {
        <Self as BRepProbe>::measure_mesh_deviation(self, handle, mesh)
    }

    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        <Self as VolumeMeshing>::volume_mesh(self, handle)
    }

    fn mesh_surface_to_volume(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        <Self as VolumeMeshing>::mesh_surface_to_volume(self, surface, element_order)
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
        face_anchors: &[(GeometryHandleId, [f64; 3])],
        match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        <Self as VolumeMeshing>::mesh_surface_to_volume_attributed(
            self,
            surface,
            element_order,
            face_anchors,
            match_tolerance,
        )
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        <Self as VolumeMeshing>::store_volume_mesh(self, vm)
    }

    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        <Self as BRepProbe>::closest_point_on_shape(self, handle, point)
    }

    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        <Self as BRepProbe>::vertex_point(self, handle)
    }

    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        <Self as VoxelSurfacing>::realize_mesh_from_voxel(self, handle, iso_level, adaptive)
    }

    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash {
        <Self as VoxelSurfacing>::surface_options_content_hash(self, iso_level, adaptive)
    }

    fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
        self.record("topology_extraction");
        Some(self)
    }

    fn multi_body(&mut self) -> Option<&mut dyn MultiBody> {
        self.record("multi_body");
        Some(self)
    }

    fn op_history(&mut self) -> Option<&mut dyn OpHistory> {
        self.record("op_history");
        Some(self)
    }

    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        self.record("mesh_ingest");
        Some(self)
    }

    fn voxelization(&mut self) -> Option<&mut dyn Voxelization> {
        self.record("voxelization");
        Some(self)
    }

    fn shape_release(&mut self) -> Option<&mut dyn ShapeRelease> {
        self.record("shape_release");
        Some(self)
    }

    fn voxel_surfacing(&self) -> Option<&dyn VoxelSurfacing> {
        self.record("voxel_surfacing");
        Some(self)
    }

    fn volume_meshing(&self) -> Option<&dyn VolumeMeshing> {
        self.record("volume_meshing");
        Some(self)
    }

    fn brep_probe(&self) -> Option<&dyn BRepProbe> {
        self.record("brep_probe");
        Some(self)
    }

    fn batch_query(&self) -> Option<&dyn BatchQuery> {
        self.record("batch_query");
        Some(self)
    }

    fn optioned_export(&self) -> Option<&dyn OptionedExport> {
        self.record("optioned_export");
        Some(self)
    }

    fn topology_tessellation(&self) -> Option<&dyn TopologyTessellation> {
        self.record("topology_tessellation");
        Some(self)
    }
}

impl OpHistory for RecordingKernel {
    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        self.record("execute_with_history");
        Err(Self::echoed("execute_with_history", op))
    }

    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        self.record("execute_with_history_controlled");
        Err(Self::echoed(
            "execute_with_history_controlled",
            &(op, control.is_cancelled()),
        ))
    }
}

impl ShapeRelease for RecordingKernel {
    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        self.record("release");
        Err(Self::echoed("release", &handle))
    }
}

impl BatchQuery for RecordingKernel {
    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        self.record("query_many");
        Ok(queries
            .iter()
            .map(|q| Value::String(format!("query_many {q:?}")))
            .collect())
    }
}

impl OptionedExport for RecordingKernel {
    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        self.record("export_with_options");
        write!(
            writer,
            "export_with_options {handle:?} {format:?} {options:?}"
        )
        .map_err(|e| ExportError::IoError(e.to_string()))?;
        Ok(Vec::new())
    }
}

impl TopologyTessellation for RecordingKernel {
    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        self.record("tessellate_with_topology");
        Ok(TessellatedBody {
            mesh: Mesh {
                vertices: vec![handle.0 as f32, tolerance as f32],
                indices: vec![],
                normals: None,
            },
            topology: BoundaryTopology {
                face_of_triangle: vec![],
                edges: vec![],
                vertices: vec![],
                solids: vec![],
            },
        })
    }
}

impl TopologyExtraction for RecordingKernel {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.record("extract_edges");
        Ok(vec![handle, GeometryHandleId(10)])
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.record("extract_faces");
        Ok(vec![handle, GeometryHandleId(11)])
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.record("extract_vertices");
        Ok(vec![handle, GeometryHandleId(12)])
    }
}

impl MultiBody for RecordingKernel {
    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError> {
        self.record("execute_split");
        Err(Self::echoed("execute_split", op))
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        self.record("make_compound");
        Err(Self::echoed("make_compound", &handles))
    }
}

impl MeshIngest for RecordingKernel {
    fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.record("ingest_mesh");
        Ok(Self::solid(30 + mesh.vertices.len() as u64))
    }

    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.record("register_mesh_handle");
        Ok(Self::solid(mesh.vertices.len() as u64))
    }
}

impl Voxelization for RecordingKernel {
    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &Mesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError> {
        self.record("ingest_mesh_at_resolution");
        Err(Self::echoed(
            "ingest_mesh_at_resolution",
            &(resolution, &mesh.vertices),
        ))
    }

    fn densify_grid_to_sampled(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError> {
        self.record("densify_grid_to_sampled");
        Err(QueryError::QueryFailed(format!(
            "recorded densify for {handle:?}"
        )))
    }

    fn ingest_dense_sdf(
        &mut self,
        grid: &DenseSdfGrid,
        opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError> {
        self.record("ingest_dense_sdf");
        Err(Self::echoed("ingest_dense_sdf", &(grid, opts)))
    }
}

impl BRepProbe for RecordingKernel {
    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        self.record("vertex_point");
        Ok([handle.0 as f64, 0.0, 0.0])
    }

    fn measure_mesh_deviation(&self, handle: GeometryHandleId, mesh: &Mesh) -> Option<f64> {
        self.record("measure_mesh_deviation");
        Some(handle.0 as f64 + mesh.vertices.len() as f64)
    }

    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        self.record("closest_point_on_shape");
        Ok([point[0] + handle.0 as f64, point[1], point[2]])
    }
}

impl VolumeMeshing for RecordingKernel {
    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        self.record("volume_mesh");
        Ok(Self::tets(vec![handle.0 as f32], ElementOrderTag::P1))
    }

    fn mesh_surface_to_volume(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        self.record("mesh_surface_to_volume");
        Ok(Self::tets(surface.vertices.clone(), element_order))
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
        face_anchors: &[(GeometryHandleId, [f64; 3])],
        match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        self.record("mesh_surface_to_volume_attributed");
        let mut vertices = surface.vertices.clone();
        vertices.extend(face_anchors.iter().map(|(h, p)| h.0 as f32 + p[0] as f32));
        vertices.push(match_tolerance as f32);
        Ok(Self::tets(vertices, element_order))
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        self.record("store_volume_mesh");
        Ok(GeometryHandleId(100 + vm.vertices.len() as u64))
    }
}

impl VoxelSurfacing for RecordingKernel {
    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        self.record("realize_mesh_from_voxel");
        Ok(Mesh {
            vertices: vec![handle.0 as f32, iso_level as f32, adaptive as u8 as f32],
            indices: vec![],
            normals: None,
        })
    }

    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash {
        self.record("surface_options_content_hash");
        ContentHash(1 + iso_level.to_bits() as u128 + adaptive as u128)
    }
}

/// Forwards its core methods by hand and every capability accessor by
/// `forward_kernel_capabilities!`, so the macro alone decides whether an
/// accessor reaches the inner kernel.
struct MacroForwarder {
    inner: RecordingKernel,
}

impl GeometryKernel for MacroForwarder {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        self.inner.execute(op)
    }

    fn reset(&mut self) {
        self.inner.reset()
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.inner.query(query)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        self.inner.export(handle, format, writer)
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.inner.tessellate(handle, tolerance)
    }

    reify_ir::forward_kernel_capabilities!(inner);
}

/// Defaults-only reference kernel. The four required methods have no trait
/// default, so they pin the holder's chosen no-kernel errors (`NO_KERNEL`)
/// rather than derive them; every other method is the trait default, which is
/// exactly what an empty holder must return.
struct Unregistered;

const NO_KERNEL: &str = "no geometry kernel registered";

reify_test_support::impl_all_error_kernel!(Unregistered, NO_KERNEL);

/// One call per `GeometryKernel` method, in trait order, labelled with the
/// method's name and Debug-rendered (the outputs share no `PartialEq`).
fn call_every_method(k: &mut dyn GeometryKernel) -> Vec<(&'static str, String)> {
    let handle = GeometryHandleId(7);
    let op = GeometryOp::Box {
        size_x: Value::length(0.01),
        size_y: Value::length(0.02),
        size_z: Value::length(0.03),
    };
    let query = GeometryQuery::Volume(handle);
    let mesh = Mesh {
        vertices: vec![0.0, 1.0, 2.0],
        indices: vec![],
        normals: None,
    };
    let face_anchors = [(handle, [0.5, 0.5, 0.5])];
    let volume = VolumeMesh {
        vertices: vec![0.0; 6],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    let grid = DenseSdfGrid::from_fn([2, 3, 4], [0.0; 3], 1e-3, |p| p[0])
        .expect("a 2x3x4 grid of finite samples is valid");
    let implicit_options = ImplicitOptions::new(1e-3, 2).expect("h = 1 mm, band 2 is valid");
    // Cancelled, so a forward that substitutes a fresh control answers differently.
    let control = OpControl::new();
    control.cancel.cancel();

    let mut calls: Vec<(&'static str, String)> = Vec::new();
    calls.push(("execute", format!("{:?}", k.execute(&op))));
    calls.push((
        "execute_with_history",
        format!("{:?}", k.execute_with_history(&op)),
    ));
    calls.push((
        "execute_with_history_controlled",
        format!("{:?}", k.execute_with_history_controlled(&op, &control)),
    ));
    k.reset();
    calls.push(("reset", "()".to_string()));
    calls.push(("release", format!("{:?}", k.release(handle))));
    calls.push(("query", format!("{:?}", k.query(&query))));
    calls.push((
        "query_many",
        format!("{:?}", k.query_many(std::slice::from_ref(&query))),
    ));
    let mut written = Vec::new();
    let exported = k.export(handle, ExportFormat::Step, &mut written);
    calls.push(("export", format!("{exported:?} wrote {written:?}")));
    let mut written = Vec::new();
    let exported = k.export_with_options(
        handle,
        ExportFormat::Step,
        &ExportOptions::default(),
        &mut written,
    );
    calls.push((
        "export_with_options",
        format!("{exported:?} wrote {written:?}"),
    ));
    calls.push(("tessellate", format!("{:?}", k.tessellate(handle, 0.1))));
    calls.push((
        "tessellate_with_topology",
        format!("{:?}", k.tessellate_with_topology(handle, 0.1)),
    ));
    calls.push(("extract_edges", format!("{:?}", k.extract_edges(handle))));
    calls.push(("extract_faces", format!("{:?}", k.extract_faces(handle))));
    calls.push((
        "extract_vertices",
        format!("{:?}", k.extract_vertices(handle)),
    ));
    calls.push((
        "densify_grid_to_sampled",
        format!("{:?}", k.densify_grid_to_sampled(handle)),
    ));
    calls.push(("execute_split", format!("{:?}", k.execute_split(&op))));
    calls.push((
        "make_compound",
        format!("{:?}", k.make_compound(&[handle, GeometryHandleId(8)])),
    ));
    calls.push(("ingest_mesh", format!("{:?}", k.ingest_mesh(&mesh))));
    calls.push((
        "ingest_mesh_at_resolution",
        format!(
            "{:?}",
            k.ingest_mesh_at_resolution(&mesh, VoxelResolution::MinFeature(1.0))
        ),
    ));
    calls.push((
        "register_mesh_handle",
        format!("{:?}", k.register_mesh_handle(&mesh)),
    ));
    calls.push((
        "ingest_dense_sdf",
        format!("{:?}", k.ingest_dense_sdf(&grid, &implicit_options)),
    ));
    calls.push((
        "attribute_hook",
        format!("{:?}", k.attribute_hook().is_some()),
    ));
    calls.push((
        "measure_mesh_deviation",
        format!("{:?}", k.measure_mesh_deviation(handle, &mesh)),
    ));
    calls.push(("volume_mesh", format!("{:?}", k.volume_mesh(handle))));
    calls.push((
        "mesh_surface_to_volume",
        format!("{:?}", k.mesh_surface_to_volume(&mesh, ElementOrderTag::P2)),
    ));
    calls.push((
        "mesh_surface_to_volume_attributed",
        format!(
            "{:?}",
            k.mesh_surface_to_volume_attributed(&mesh, ElementOrderTag::P2, &face_anchors, 1e-3)
        ),
    ));
    calls.push((
        "store_volume_mesh",
        format!("{:?}", k.store_volume_mesh(volume)),
    ));
    calls.push((
        "closest_point_on_shape",
        format!("{:?}", k.closest_point_on_shape(handle, [1.0, 2.0, 3.0])),
    ));
    calls.push(("vertex_point", format!("{:?}", k.vertex_point(handle))));
    calls.push((
        "realize_mesh_from_voxel",
        format!("{:?}", k.realize_mesh_from_voxel(handle, 0.25, true)),
    ));
    calls.push((
        "surface_options_content_hash",
        format!("{:?}", k.surface_options_content_hash(0.25, true)),
    ));
    calls.push((
        "topology_extraction",
        format!("{:?}", k.topology_extraction().is_some()),
    ));
    calls.push((
        "multi_body",
        format!("{:?}", k.multi_body().is_some()),
    ));
    calls.push((
        "op_history",
        format!("{:?}", k.op_history().is_some()),
    ));
    calls.push((
        "mesh_ingest",
        format!("{:?}", k.mesh_ingest().is_some()),
    ));
    calls.push((
        "voxelization",
        format!("{:?}", k.voxelization().is_some()),
    ));
    calls.push((
        "shape_release",
        format!("{:?}", k.shape_release().is_some()),
    ));
    calls.push((
        "voxel_surfacing",
        format!("{:?}", k.voxel_surfacing().is_some()),
    ));
    calls.push((
        "volume_meshing",
        format!("{:?}", k.volume_meshing().is_some()),
    ));
    calls.push((
        "brep_probe",
        format!("{:?}", k.brep_probe().is_some()),
    ));
    calls.push((
        "batch_query",
        format!("{:?}", k.batch_query().is_some()),
    ));
    calls.push((
        "optioned_export",
        format!("{:?}", k.optioned_export().is_some()),
    ));
    calls.push((
        "topology_tessellation",
        format!("{:?}", k.topology_tessellation().is_some()),
    ));
    calls
}

fn labels(calls: &[(&'static str, String)]) -> Vec<&'static str> {
    calls.iter().map(|(name, _)| *name).collect()
}

/// Names of the methods whose renderings differ between two harness runs.
fn differing(left: &[(&'static str, String)], right: &[(&'static str, String)]) -> Vec<String> {
    left.iter()
        .zip(right)
        .filter(|(l, r)| l != r)
        .map(|((name, l), (_, r))| format!("{name}:\n    left:  {l}\n    right: {r}"))
        .collect()
}

#[test]
fn harness_calls_every_trait_method_exactly_once() {
    let (mut kernel, _log) = RecordingKernel::new();
    let called = labels(&call_every_method(&mut kernel));

    let called_set: BTreeSet<String> = called.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        called_set.len(),
        called.len(),
        "duplicate harness labels: {called:?}"
    );

    let trait_methods = geometry_kernel_method_names();
    let missing: Vec<&String> = trait_methods.difference(&called_set).collect();
    let extra: Vec<&String> = called_set.difference(&trait_methods).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "call_every_method must call every GeometryKernel method once; \
         missing from the harness: {missing:?}; labels that are not trait methods: {extra:?}"
    );
}

#[test]
fn recording_kernel_answers_differ_from_trait_defaults() {
    let (mut kernel, _log) = RecordingKernel::new();
    let recorded = call_every_method(&mut kernel);
    let defaults = call_every_method(&mut Unregistered);

    let indistinguishable: Vec<&str> = recorded
        .iter()
        .zip(&defaults)
        .filter(|((_, r), (_, d))| r == d && r != "()")
        .map(|((name, _), _)| *name)
        .collect();
    assert!(
        indistinguishable.is_empty(),
        "RecordingKernel must answer differently from the trait default, or a holder that \
         falls back to the default cannot be told apart from one that forwards: \
         {indistinguishable:?}"
    );
}

#[test]
fn holder_forwards_every_method_to_inner_kernel() {
    let (inner, holder_log) = RecordingKernel::new();
    let mut holder = SingleKernelHolder::new();
    holder.register_kernel(Box::new(inner));
    let through_holder = call_every_method(&mut holder);

    let (mut bare, bare_log) = RecordingKernel::new();
    let direct = call_every_method(&mut bare);

    let expected = labels(&direct);
    assert_eq!(
        *bare_log.lock().unwrap(),
        expected,
        "harness labels must name the methods RecordingKernel actually received"
    );
    assert_eq!(
        *holder_log.lock().unwrap(),
        expected,
        "SingleKernelHolder must forward each method to the same method of its inner kernel"
    );

    let mismatched = differing(&through_holder, &direct);
    assert!(
        mismatched.is_empty(),
        "SingleKernelHolder must return its inner kernel's answer unchanged \
         (left: through holder, right: bare kernel):\n{}",
        mismatched.join("\n")
    );
}

#[test]
fn observing_kernel_forwards_every_method_to_inner_kernel() {
    let (inner, observed_log) = RecordingKernel::new();
    let mut observing = ObservingKernel::new(Box::new(inner));
    let through_observing = call_every_method(&mut observing);

    let (mut bare, _bare_log) = RecordingKernel::new();
    let direct = call_every_method(&mut bare);

    assert_eq!(
        *observed_log.lock().unwrap(),
        labels(&direct),
        "ObservingKernel must forward each method to the same method of its inner kernel; \
         forward the missing one in crates/reify-test-support/src/kernel_doubles.rs"
    );

    let mismatched = differing(&through_observing, &direct);
    assert!(
        mismatched.is_empty(),
        "ObservingKernel must return its inner kernel's answer unchanged; forward the \
         method in crates/reify-test-support/src/kernel_doubles.rs \
         (left: through ObservingKernel, right: bare kernel):\n{}",
        mismatched.join("\n")
    );
}

#[test]
fn observing_kernel_with_every_hook_set_forwards_every_method() {
    let hooks_fired: Arc<Mutex<Vec<(&'static str, String)>>> = Arc::default();
    let (on_execute, on_export, on_tessellate, on_ingest_mesh) = (
        hooks_fired.clone(),
        hooks_fired.clone(),
        hooks_fired.clone(),
        hooks_fired.clone(),
    );
    let (inner, observed_log) = RecordingKernel::new();
    let mut observing = ObservingKernel::new(Box::new(inner))
        .on_execute(move |_, _, result| {
            on_execute
                .lock()
                .unwrap()
                .push(("on_execute", format!("{result:?}")));
        })
        .on_export(move |_, _, _, result| {
            on_export
                .lock()
                .unwrap()
                .push(("on_export", format!("{result:?}")));
        })
        .on_tessellate(move |_, _, _, result| {
            on_tessellate
                .lock()
                .unwrap()
                .push(("on_tessellate", format!("{result:?}")));
        })
        .on_ingest_mesh(move |_, _, result| {
            on_ingest_mesh
                .lock()
                .unwrap()
                .push(("on_ingest_mesh", format!("{result:?}")));
        });
    let through_observing = call_every_method(&mut observing);

    let (mut bare, _bare_log) = RecordingKernel::new();
    let direct = call_every_method(&mut bare);

    assert_eq!(
        *observed_log.lock().unwrap(),
        labels(&direct),
        "hooks must not change which inner-kernel methods ObservingKernel calls"
    );
    let mismatched = differing(&through_observing, &direct);
    assert!(
        mismatched.is_empty(),
        "hooks must not change ObservingKernel's answers \
         (left: through ObservingKernel, right: bare kernel):\n{}",
        mismatched.join("\n")
    );

    let direct_answer = |method: &str| -> String {
        direct
            .iter()
            .find(|(name, _)| *name == method)
            .map(|(_, rendering)| rendering.clone())
            .unwrap_or_else(|| panic!("call_every_method calls {method}"))
    };
    assert_eq!(
        *hooks_fired.lock().unwrap(),
        vec![
            ("on_execute", direct_answer("execute")),
            ("on_execute", direct_answer("execute_with_history")),
            (
                "on_execute",
                direct_answer("execute_with_history_controlled")
            ),
            ("on_export", "Ok(())".to_string()),
            ("on_export", "Ok(())".to_string()),
            ("on_tessellate", direct_answer("tessellate")),
            ("on_ingest_mesh", direct_answer("ingest_mesh")),
            ("on_ingest_mesh", direct_answer("ingest_mesh_at_resolution")),
        ],
        "each hook fires once per call of its family's flat methods, on the inner kernel's \
         result, and no other method fires a hook"
    );
}

#[test]
fn forward_kernel_capabilities_serves_every_capability_of_its_field() {
    let (inner, log) = RecordingKernel::new();
    let mut forwarder = MacroForwarder { inner };

    let unserved: Vec<KernelCapability> = KernelCapability::iter()
        .filter(|&capability| !has_capability(&mut forwarder, capability))
        .collect();
    assert!(
        unserved.is_empty(),
        "forward_kernel_capabilities! must serve every capability its field serves; \
         unserved: {unserved:?}"
    );

    let mut reached = log.lock().unwrap().clone();
    reached.sort_unstable();
    let mut accessors = vec![
        "topology_extraction",
        "multi_body",
        "op_history",
        "mesh_ingest",
        "voxelization",
        "shape_release",
        "voxel_surfacing",
        "volume_meshing",
        "brep_probe",
        "batch_query",
        "optioned_export",
        "topology_tessellation",
        "attribute_hook",
    ];
    accessors.sort_unstable();
    assert_eq!(
        reached, accessors,
        "each accessor must reach the same accessor of the inner kernel, once"
    );
}

#[test]
fn empty_holder_serves_no_capability() {
    assert_eq!(
        served_capabilities(&mut SingleKernelHolder::new()),
        BTreeSet::new(),
        "a holder with no kernel registered serves no capability"
    );
}

#[test]
fn empty_holder_reproduces_every_trait_default() {
    let through_holder = call_every_method(&mut SingleKernelHolder::new());
    let defaults: Vec<(&'static str, String)> = call_every_method(&mut Unregistered)
        .into_iter()
        .map(|(name, rendering)| {
            let normalized = rendering.replace(
                std::any::type_name::<Unregistered>(),
                std::any::type_name::<SingleKernelHolder>(),
            );
            (name, normalized)
        })
        .collect();

    let mismatched = differing(&through_holder, &defaults);
    assert!(
        mismatched.is_empty(),
        "an empty SingleKernelHolder must return exactly the trait default's output \
         (left: empty holder, right: trait default):\n{}",
        mismatched.join("\n")
    );
}
