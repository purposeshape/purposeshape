//! A [`GeometryKernel`] double for the `"gmsh"` slot of a hermetic
//! `Engine::build`: it meshes any surface into one canned [`VolumeMesh`],
//! stores what it is given, and reads back only the handles it minted —
//! the store-backed contract of the real gmsh kernel, without gmsh. Its
//! [`VolumeMeshProducerKernel::write_only`] variant stores but never reads
//! back, so a stored VolumeMesh degrades at projection.

use std::sync::Mutex;

use reify_ir::geometry::ValidatedMesh;
use reify_ir::{
    ElementOrderTag, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId,
    GeometryKernel, GeometryOp, GeometryQuery, Mesh, QueryError, TessError, Value, VolumeMesh,
};

/// Minted handle ids start here, far from the small counters other kernels
/// mint from, so a handle another kernel minted never reads back content.
const FIRST_HANDLE_ID: u64 = 1 << 32;

const ROLE: &str = "VolumeMeshProducerKernel only produces and stores volume meshes";

const WRITE_ONLY: &str = "write-only VolumeMeshProducerKernel reads no volume mesh back";

pub struct VolumeMeshProducerKernel {
    output: VolumeMesh,
    stored: Mutex<Vec<VolumeMesh>>,
    reads_back: bool,
}

impl VolumeMeshProducerKernel {
    /// A producer whose every `mesh_surface_to_volume` returns `output`.
    pub fn new(output: VolumeMesh) -> Self {
        Self {
            output,
            stored: Mutex::new(Vec::new()),
            reads_back: true,
        }
    }

    /// Like [`Self::new`], but `volume_mesh` fails for every handle, minted or
    /// not: meshing and storing succeed, reading back never does.
    pub fn write_only(output: VolumeMesh) -> Self {
        Self {
            reads_back: false,
            ..Self::new(output)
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

    fn reset(&mut self) {}

    fn volume_meshing(&self) -> Option<&dyn reify_ir::VolumeMeshing> {
        Some(self)
    }

    reify_ir::no_kernel_capabilities!(
        topology_extraction,
        multi_body,
        op_history,
        mesh_ingest,
        voxelization,
        shape_release,
        voxel_surfacing,
        brep_probe,
        batch_query,
        optioned_export,
        topology_tessellation,
        attribute_hook,
    );
}

impl reify_ir::VolumeMeshing for VolumeMeshProducerKernel {
    fn volume_mesh(&self, handle: GeometryHandleId) -> Result<VolumeMesh, QueryError> {
        if !self.reads_back {
            return Err(QueryError::QueryFailed(WRITE_ONLY.into()));
        }
        handle
            .0
            .checked_sub(FIRST_HANDLE_ID)
            .and_then(|index| self.stored().get(index as usize).cloned())
            .ok_or(QueryError::InvalidHandle(handle))
    }

    fn mesh_surface_to_volume(
        &self,
        _surface: &ValidatedMesh,
        _element_order: ElementOrderTag,
    ) -> Result<VolumeMesh, GeometryError> {
        Ok(self.output.clone())
    }

    fn mesh_surface_to_volume_attributed(
        &self,
        _surface: &ValidatedMesh,
        _element_order: ElementOrderTag,
        _face_anchors: &[(GeometryHandleId, [f64; 3])],
        _match_tolerance: f64,
    ) -> Result<VolumeMesh, GeometryError> {
        Err(reify_ir::unsupported_attributed_volume_meshing::<Self>())
    }

    fn store_volume_mesh(&self, vm: VolumeMesh) -> Result<GeometryHandleId, GeometryError> {
        let mut stored = self.stored();
        let handle = GeometryHandleId(FIRST_HANDLE_ID + stored.len() as u64);
        stored.push(vm);
        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_capabilities::served_capabilities;
    use reify_ir::{KernelCapability, VolumeConnectivity, kernel_calls};
    use std::collections::BTreeSet;

    fn tet(apex_z: f32) -> VolumeMesh {
        VolumeMesh {
            vertices: vec![
                0.0, 0.0, 0.0, //
                1.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, //
                0.0, 0.0, apex_z,
            ],
            connectivity: VolumeConnectivity::Tet {
                indices: vec![0, 1, 2, 3],
                order: ElementOrderTag::P1,
            },
            normals: None,
            boundary: None,
        }
    }

    /// A valid closed surface, minted as the witness the producer takes.
    fn surface() -> ValidatedMesh {
        crate::validated(crate::minimal_valid_mesh(false))
    }

    fn assert_invalid_handle(result: Result<VolumeMesh, QueryError>, expected: GeometryHandleId) {
        match result {
            Err(QueryError::InvalidHandle(handle)) => assert_eq!(handle, expected),
            other => panic!("expected InvalidHandle({expected:?}), got {other:?}"),
        }
    }

    /// The message of the `OperationFailed` that `result` must be.
    fn operation_failed_message<T: std::fmt::Debug>(result: Result<T, GeometryError>) -> String {
        match result {
            Err(GeometryError::OperationFailed(msg)) => msg,
            other => panic!("expected GeometryError::OperationFailed(_), got {other:?}"),
        }
    }

    #[test]
    fn serves_exactly_volume_meshing_read_back_or_write_only() {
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
    fn meshing_any_surface_yields_the_canned_output() {
        let kernel = VolumeMeshProducerKernel::new(tet(2.0));

        let meshed =
            kernel_calls::mesh_surface_to_volume(&kernel, &surface(), ElementOrderTag::P1)
                .expect("the producer meshes any surface");

        assert_eq!(meshed.vertices, tet(2.0).vertices);
        assert_eq!(meshed.tet_indices(), Some(&[0, 1, 2, 3][..]));
    }

    #[test]
    fn each_store_mints_a_distinct_handle_that_reads_back_its_own_mesh() {
        let kernel = VolumeMeshProducerKernel::new(tet(1.0));

        let first = kernel_calls::store_volume_mesh(&kernel, tet(2.0)).unwrap();
        let second = kernel_calls::store_volume_mesh(&kernel, tet(3.0)).unwrap();

        assert_ne!(first, second);
        assert_eq!(
            kernel_calls::volume_mesh(&kernel, first).unwrap().vertices,
            tet(2.0).vertices
        );
        assert_eq!(
            kernel_calls::volume_mesh(&kernel, second).unwrap().vertices,
            tet(3.0).vertices
        );
    }

    #[test]
    fn a_handle_it_did_not_mint_reads_back_nothing() {
        let kernel = VolumeMeshProducerKernel::new(tet(1.0));
        kernel_calls::store_volume_mesh(&kernel, tet(2.0)).unwrap();

        let foreign = GeometryHandleId(1);
        let past_the_store = GeometryHandleId(FIRST_HANDLE_ID + 1);

        assert_invalid_handle(kernel_calls::volume_mesh(&kernel, foreign), foreign);
        assert_invalid_handle(
            kernel_calls::volume_mesh(&kernel, past_the_store),
            past_the_store,
        );
    }

    #[test]
    fn write_only_stores_but_reads_back_nothing() {
        let kernel = VolumeMeshProducerKernel::write_only(tet(1.0));

        let minted = kernel_calls::store_volume_mesh(&kernel, tet(2.0))
            .expect("a write-only producer still stores");

        let read_back = kernel_calls::volume_mesh(&kernel, minted);
        assert!(
            matches!(read_back, Err(QueryError::QueryFailed(_))),
            "a write-only producer reads nothing back; got {read_back:?}"
        );
    }

    #[test]
    fn attributed_meshing_answers_the_shared_unsupported_error() {
        let kernel = VolumeMeshProducerKernel::new(tet(1.0));
        let unsupported =
            reify_ir::unsupported_attributed_volume_meshing::<VolumeMeshProducerKernel>();

        assert_eq!(
            operation_failed_message(kernel_calls::mesh_surface_to_volume_attributed(
                &kernel,
                &surface(),
                ElementOrderTag::P1,
                &[(GeometryHandleId(1), [0.0, 0.0, 0.0])],
                1e-6,
            )),
            operation_failed_message::<()>(Err(unsupported))
        );
    }
}
