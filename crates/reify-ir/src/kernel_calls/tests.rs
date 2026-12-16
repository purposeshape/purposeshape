use crate::kernel_calls;
use crate::{
    BRepKind, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId,
    GeometryKernel, GeometryOp, GeometryQuery, Mesh, MultiBody, QueryError, TessError,
    TopologyExtraction, Value,
};

/// Serves [`TopologyExtraction`] and [`MultiBody`] through its accessors and
/// overrides no flat method, so an answer it gives came through the
/// accessor. Every answer is derived from the arguments.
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

    crate::no_kernel_capabilities!(
        op_history,
        mesh_ingest,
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
