//! A [`GeometryKernel`] double for the `"gmsh"` slot of a hermetic
//! `Engine::build`: it meshes any surface into one canned [`VolumeMesh`],
//! stores what it is given, and reads back only the handles it minted —
//! the store-backed contract of the real gmsh kernel, without gmsh.

use std::sync::Mutex;

use reify_ir::{
    ElementOrderTag, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId,
    GeometryKernel, GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value, VolumeMesh,
};

/// Minted handle ids start here, far from the small counters other kernels
/// mint from, so a handle another kernel minted never reads back content.
const FIRST_HANDLE_ID: u64 = 1 << 32;

const ROLE: &str = "VolumeMeshProducerKernel only produces and stores volume meshes";

pub struct VolumeMeshProducerKernel {
    output: VolumeMesh,
    stored: Mutex<Vec<VolumeMesh>>,
}

impl VolumeMeshProducerKernel {
    /// A producer whose every `mesh_surface_to_volume` returns `output`.
    pub fn new(output: VolumeMesh) -> Self {
        Self {
            output,
            stored: Mutex::new(Vec::new()),
        }
    }

    fn stored(&self) -> std::sync::MutexGuard<'_, Vec<VolumeMesh>> {
        self.stored.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl GeometryKernel for VolumeMeshProducerKernel {
    fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        Err(GeometryError::OperationFailed(ROLE.into()))
    }

    fn query(&self, _query: &GeometryQuery) -> Result<Value, QueryError> {
        Err(QueryError::QueryFailed(ROLE.into()))
    }

    fn export(
        &self,
        _handle: GeometryHandleId,
        _format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        Err(ExportError::FormatError(ROLE.into()))
    }

    fn tessellate(&self, _handle: GeometryHandleId, _tolerance: f64) -> Result<Mesh, TessError> {
        Err(TessError::TessellationFailed(ROLE.into()))
    }

    fn mesh_surface_to_volume(
        &self,
        _surface: &Mesh,
        _element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        Ok(self.output.clone())
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        let mut stored = self.stored();
        let handle = GeometryHandleId(FIRST_HANDLE_ID + stored.len() as u64);
        stored.push(vm);
        Ok(handle)
    }

    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        handle
            .0
            .checked_sub(FIRST_HANDLE_ID)
            .and_then(|index| self.stored().get(index as usize).cloned())
            .ok_or(QueryError::InvalidHandle(handle))
    }
}
