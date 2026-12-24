//! Free functions that call a capability of a [`GeometryKernel`] through its
//! accessor and own the one error each call returns when the kernel does not
//! serve that capability (PRD `docs/prds/v0_6/kernel-interface-typed-seam.md`,
//! L2).

use crate::geometry::ValidatedMesh;
use crate::{
    ElementOrderTag, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp,
    Mesh, QueryError, SampledField, VolumeMesh, VoxelResolution,
};

/// The edges of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_edges<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_edges(handle)
}

/// The faces of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_faces<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_faces(handle)
}

/// The vertices of `handle`, through `kernel`'s [`crate::TopologyExtraction`].
pub fn extract_vertices<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<Vec<GeometryHandleId>, QueryError> {
    kernel
        .topology_extraction()
        .ok_or_else(topology_extraction_absent)?
        .extract_vertices(handle)
}

/// The pieces of a [`GeometryOp::Split`], through `kernel`'s
/// [`crate::MultiBody`].
pub fn execute_split<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    op: &GeometryOp,
) -> Result<Vec<GeometryHandleId>, GeometryError> {
    kernel
        .multi_body()
        .ok_or_else(|| operation_absent("execute_split"))?
        .execute_split(op)
}

/// One compound of `handles`, through `kernel`'s [`crate::MultiBody`].
pub fn make_compound<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handles: &[GeometryHandleId],
) -> Result<GeometryHandle, GeometryError> {
    kernel
        .multi_body()
        .ok_or_else(|| operation_absent("make_compound"))?
        .make_compound(handles)
}

/// Store `mesh` under a new handle, through `kernel`'s [`crate::MeshIngest`].
pub fn ingest_mesh<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    mesh: &ValidatedMesh,
) -> Result<GeometryHandle, GeometryError> {
    kernel
        .mesh_ingest()
        .ok_or_else(|| operation_absent("ingest_mesh"))?
        .ingest_mesh(mesh)
}

/// Register `mesh` verbatim as a mesh handle, through `kernel`'s
/// [`crate::MeshIngest`].
pub fn register_mesh_handle<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    mesh: &ValidatedMesh,
) -> Result<GeometryHandle, GeometryError> {
    kernel
        .mesh_ingest()
        .ok_or_else(|| operation_absent("register_mesh_handle"))?
        .register_mesh_handle(mesh)
}

/// Ingest `mesh` at `resolution`, through `kernel`'s [`crate::Voxelization`].
/// The resolution is advisory: a kernel without voxelization ingests `mesh`
/// through its [`crate::MeshIngest`] instead, ignoring `resolution`.
pub fn ingest_mesh_at_resolution<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    mesh: &ValidatedMesh,
    resolution: VoxelResolution,
) -> Result<GeometryHandle, GeometryError> {
    if let Some(voxelization) = kernel.voxelization() {
        return voxelization.ingest_mesh_at_resolution(mesh, resolution);
    }
    kernel
        .mesh_ingest()
        .ok_or_else(|| operation_absent("ingest_mesh_at_resolution"))?
        .ingest_mesh(mesh)
}

/// The voxel grid under `handle` as a sampled field, through `kernel`'s
/// [`crate::Voxelization`].
pub fn densify_grid_to_sampled<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> Result<SampledField, QueryError> {
    kernel
        .voxelization()
        .ok_or_else(|| query_absent("densify_grid_to_sampled"))?
        .densify_grid_to_sampled(handle)
}

/// The voxel grid under `handle` surfaced into a mesh, through `kernel`'s
/// [`crate::VoxelSurfacing`].
pub fn realize_mesh_from_voxel<K: GeometryKernel + ?Sized>(
    kernel: &K,
    handle: GeometryHandleId,
    iso_level: f64,
    adaptive: bool,
) -> Result<Mesh, GeometryError> {
    kernel
        .voxel_surfacing()
        .ok_or_else(|| operation_absent("realize_mesh_from_voxel"))?
        .realize_mesh_from_voxel(handle, iso_level, adaptive)
}

/// The volume mesh stored under `handle`, through `kernel`'s
/// [`crate::VolumeMeshing`].
pub fn volume_mesh<K: GeometryKernel + ?Sized>(
    kernel: &K,
    handle: GeometryHandleId,
) -> Result<VolumeMesh, QueryError> {
    kernel
        .volume_meshing()
        .ok_or_else(|| query_absent("volume_mesh"))?
        .volume_mesh(handle)
}

/// `surface` meshed into a volume mesh, through `kernel`'s
/// [`crate::VolumeMeshing`].
pub fn mesh_surface_to_volume<K: GeometryKernel + ?Sized>(
    kernel: &K,
    surface: &ValidatedMesh,
    element_order: ElementOrderTag,
) -> Result<VolumeMesh, GeometryError> {
    kernel
        .volume_meshing()
        .ok_or_else(|| operation_absent("mesh_surface_to_volume"))?
        .mesh_surface_to_volume(surface, element_order)
}

/// `surface` meshed into a volume mesh attributed to `face_anchors`, through
/// `kernel`'s [`crate::VolumeMeshing`].
pub fn mesh_surface_to_volume_attributed<K: GeometryKernel + ?Sized>(
    kernel: &K,
    surface: &ValidatedMesh,
    element_order: ElementOrderTag,
    face_anchors: &[(GeometryHandleId, [f64; 3])],
    match_tolerance: f64,
) -> Result<VolumeMesh, GeometryError> {
    kernel
        .volume_meshing()
        .ok_or_else(|| operation_absent("mesh_surface_to_volume_attributed"))?
        .mesh_surface_to_volume_attributed(surface, element_order, face_anchors, match_tolerance)
}

/// Store `vm` under a new handle, through `kernel`'s
/// [`crate::VolumeMeshing`].
pub fn store_volume_mesh<K: GeometryKernel + ?Sized>(
    kernel: &K,
    vm: VolumeMesh,
) -> Result<GeometryHandleId, GeometryError> {
    kernel
        .volume_meshing()
        .ok_or_else(|| operation_absent("store_volume_mesh"))?
        .store_volume_mesh(vm)
}

/// The error of an extract call on a kernel without topology extraction.
fn topology_extraction_absent() -> QueryError {
    QueryError::QueryFailed(absent_text("topology extraction"))
}

/// The error of the call `method` on a kernel that does not serve the
/// capability carrying it.
fn operation_absent(method: &str) -> GeometryError {
    GeometryError::OperationFailed(absent_text(method))
}

/// The error of the query `method` on a kernel that does not serve the
/// capability carrying it.
fn query_absent(method: &str) -> QueryError {
    QueryError::QueryFailed(absent_text(method))
}

/// The one wording of every capability-absent error this module returns:
/// `subject` (a method name, or a capability for the extract calls) followed
/// by `not supported by this kernel`.
fn absent_text(subject: &str) -> String {
    format!("{subject} not supported by this kernel")
}

#[cfg(test)]
mod tests;
