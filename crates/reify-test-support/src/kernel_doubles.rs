//! Shared `GeometryKernel` test doubles: the building blocks a hand-written,
//! per-test kernel double migrates onto.

use reify_core::hash::ContentHash;
use reify_ir::{
    AttributeHistory, BRepProbe, BatchQuery, DenseSdfGrid, ElementOrderTag, ExportError,
    ExportFormat, ExportOptions, ExportWarning, GeometryError, GeometryHandle, GeometryHandleId,
    GeometryKernel, GeometryOp, GeometryQuery, ImplicitOptions, KernelAttributeHook, Mesh,
    MeshIngest, MultiBody, OpHistory, OptionedExport, QueryError, SampledField, ShapeRelease,
    TessError, TessellatedBody, TopologyExtraction, TopologyTessellation, Value, VolumeMesh,
    VolumeMeshing, VoxelResolution, VoxelSurfacing, Voxelization,
};

/// Generates a `GeometryKernel` impl for `$ty` whose four required methods
/// all refuse with their generic error variant carrying `$msg`: `execute`
/// `OperationFailed`, `query` `QueryFailed`, `export` `FormatError` and
/// `tessellate` `TessellationFailed`. Every other method keeps its trait
/// default.
///
/// An optional `extra { .. }` block is spliced into the same `impl`, so a
/// double that adds or overrides other trait methods does not repeat the
/// four refusals. The generated bodies spell every path fully qualified, so
/// an invocation needs no imports; an `extra` block is ordinary code in the
/// caller's scope.
///
/// ```ignore
/// struct NoEdges;
///
/// reify_test_support::impl_all_error_kernel!(NoEdges, "NoEdges refuses", extra {
///     fn extract_edges(
///         &mut self,
///         _handle: reify_ir::GeometryHandleId,
///     ) -> Result<Vec<reify_ir::GeometryHandleId>, reify_ir::QueryError> {
///         Ok(Vec::new())
///     }
/// });
/// ```
#[macro_export]
macro_rules! impl_all_error_kernel {
    ($ty:ty, $msg:expr $(, extra { $($extra:tt)* })?) => {
        impl ::reify_ir::GeometryKernel for $ty {
            fn execute(
                &mut self,
                _op: &::reify_ir::GeometryOp,
            ) -> ::std::result::Result<::reify_ir::GeometryHandle, ::reify_ir::GeometryError> {
                ::std::result::Result::Err(::reify_ir::GeometryError::OperationFailed(
                    ($msg).into(),
                ))
            }

            fn query(
                &self,
                _query: &::reify_ir::GeometryQuery,
            ) -> ::std::result::Result<::reify_ir::Value, ::reify_ir::QueryError> {
                ::std::result::Result::Err(::reify_ir::QueryError::QueryFailed(($msg).into()))
            }

            fn export(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _format: ::reify_ir::ExportFormat,
                _writer: &mut dyn ::std::io::Write,
            ) -> ::std::result::Result<(), ::reify_ir::ExportError> {
                ::std::result::Result::Err(::reify_ir::ExportError::FormatError(($msg).into()))
            }

            fn tessellate(
                &self,
                _handle: ::reify_ir::GeometryHandleId,
                _tolerance: f64,
            ) -> ::std::result::Result<::reify_ir::Mesh, ::reify_ir::TessError> {
                ::std::result::Result::Err(::reify_ir::TessError::TessellationFailed(
                    ($msg).into(),
                ))
            }

            $($($extra)*)?
        }
    };
}

/// The message every [`AllErrorKernel`] refusal carries.
pub const ALL_ERROR_KERNEL_MESSAGE: &str = "AllErrorKernel refuses every operation (test double)";

/// A kernel that refuses every operation, each refusal naming
/// `AllErrorKernel` ([`ALL_ERROR_KERNEL_MESSAGE`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct AllErrorKernel;

crate::impl_all_error_kernel!(AllErrorKernel, ALL_ERROR_KERNEL_MESSAGE);

/// A kernel decorator that forwards every `GeometryKernel` method to the
/// kernel it owns.
///
/// It boxes the inner kernel, so it wraps a factory-built
/// `Box<dyn GeometryKernel>` as `ObservingKernel<dyn GeometryKernel>`, while
/// a concrete `K` keeps the inner kernel's type visible. The capability
/// accessors hand out the inner kernel's own view.
pub struct ObservingKernel<K: ?Sized> {
    inner: Box<K>,
}

impl<K: GeometryKernel + ?Sized> ObservingKernel<K> {
    /// Wrap `inner`.
    pub fn new(inner: Box<K>) -> Self {
        Self { inner }
    }
}

impl<K: GeometryKernel + ?Sized> GeometryKernel for ObservingKernel<K> {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        self.inner.execute(op)
    }

    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        self.inner.execute_with_history(op)
    }

    fn reset(&mut self) {
        self.inner.reset()
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        self.inner.release(handle)
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        self.inner.query(query)
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        self.inner.query_many(queries)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        self.inner.export(handle, format, writer)
    }

    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        self.inner
            .export_with_options(handle, format, options, writer)
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.inner.tessellate(handle, tolerance)
    }

    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        self.inner.tessellate_with_topology(handle, tolerance)
    }

    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.inner.extract_edges(handle)
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.inner.extract_faces(handle)
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.inner.extract_vertices(handle)
    }

    fn densify_grid_to_sampled(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<SampledField, QueryError> {
        self.inner.densify_grid_to_sampled(handle)
    }

    fn execute_split(&mut self, op: &GeometryOp) -> Result<Vec<GeometryHandleId>, GeometryError> {
        self.inner.execute_split(op)
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        self.inner.make_compound(handles)
    }

    fn ingest_mesh(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.inner.ingest_mesh(mesh)
    }

    fn ingest_mesh_at_resolution(
        &mut self,
        mesh: &Mesh,
        resolution: VoxelResolution,
    ) -> Result<GeometryHandle, GeometryError> {
        self.inner.ingest_mesh_at_resolution(mesh, resolution)
    }

    fn register_mesh_handle(&mut self, mesh: &Mesh) -> Result<GeometryHandle, GeometryError> {
        self.inner.register_mesh_handle(mesh)
    }

    fn ingest_dense_sdf(
        &mut self,
        grid: &DenseSdfGrid,
        opts: &ImplicitOptions,
    ) -> Result<GeometryHandle, GeometryError> {
        self.inner.ingest_dense_sdf(grid, opts)
    }

    fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> {
        self.inner.attribute_hook()
    }

    fn measure_mesh_deviation(&self, handle: GeometryHandleId, mesh: &Mesh) -> Option<f64> {
        self.inner.measure_mesh_deviation(handle, mesh)
    }

    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        self.inner.volume_mesh(handle)
    }

    fn mesh_surface_to_volume(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        self.inner.mesh_surface_to_volume(surface, element_order)
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        surface: &Mesh,
        element_order: ElementOrderTag,
        face_anchors: &[(GeometryHandleId, [f64; 3])],
        match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        self.inner.mesh_surface_to_volume_attributed(
            surface,
            element_order,
            face_anchors,
            match_tolerance,
        )
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        self.inner.store_volume_mesh(vm)
    }

    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        self.inner.closest_point_on_shape(handle, point)
    }

    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        self.inner.vertex_point(handle)
    }

    fn realize_mesh_from_voxel(
        &self,
        handle: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    ) -> Result<Mesh, GeometryError> {
        self.inner
            .realize_mesh_from_voxel(handle, iso_level, adaptive)
    }

    fn surface_options_content_hash(&self, iso_level: f64, adaptive: bool) -> ContentHash {
        self.inner.surface_options_content_hash(iso_level, adaptive)
    }

    fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
        self.inner.topology_extraction()
    }

    fn multi_body(&mut self) -> Option<&mut dyn MultiBody> {
        self.inner.multi_body()
    }

    fn op_history(&mut self) -> Option<&mut dyn OpHistory> {
        self.inner.op_history()
    }

    fn mesh_ingest(&mut self) -> Option<&mut dyn MeshIngest> {
        self.inner.mesh_ingest()
    }

    fn voxelization(&mut self) -> Option<&mut dyn Voxelization> {
        self.inner.voxelization()
    }

    fn shape_release(&mut self) -> Option<&mut dyn ShapeRelease> {
        self.inner.shape_release()
    }

    fn voxel_surfacing(&self) -> Option<&dyn VoxelSurfacing> {
        self.inner.voxel_surfacing()
    }

    fn volume_meshing(&self) -> Option<&dyn VolumeMeshing> {
        self.inner.volume_meshing()
    }

    fn brep_probe(&self) -> Option<&dyn BRepProbe> {
        self.inner.brep_probe()
    }

    fn batch_query(&self) -> Option<&dyn BatchQuery> {
        self.inner.batch_query()
    }

    fn optioned_export(&self) -> Option<&dyn OptionedExport> {
        self.inner.optioned_export()
    }

    fn topology_tessellation(&self) -> Option<&dyn TopologyTessellation> {
        self.inner.topology_tessellation()
    }
}
