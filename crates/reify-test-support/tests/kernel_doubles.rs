//! The shared `GeometryKernel` test doubles of
//! `reify_test_support::kernel_doubles`, driven through their public API.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use reify_ir::{
    ExportFormat, ExportOptions, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    KernelCapability, QueryError, TopologyExtraction, Value, VoxelResolution, kernel_calls,
};
use reify_test_support::kernel_capabilities::served_capabilities;
use reify_test_support::kernel_doubles::{AllErrorKernel, ObservingKernel};
use reify_test_support::mocks::{MockGeometryKernel, minimal_valid_mesh};

/// What a hook recorded, readable after the kernel has used the hook.
type Log<T> = Arc<Mutex<Vec<T>>>;

fn new_log<T>() -> Log<T> {
    Arc::new(Mutex::new(Vec::new()))
}

fn entries<T: Clone>(log: &Log<T>) -> Vec<T> {
    log.lock().unwrap().clone()
}

fn cube(side: f64) -> GeometryOp {
    GeometryOp::Box {
        size_x: Value::Real(side),
        size_y: Value::Real(side),
        size_z: Value::Real(side),
    }
}

mod all_error_core {
    reify_test_support::assert_kernel_contract!(
        core;
        || reify_test_support::kernel_doubles::AllErrorKernel,
        fixture = none,
        probe = ::reify_ir::GeometryQuery::Volume,
    );
}

mod all_error_unsupported {
    reify_test_support::assert_kernel_contract!(
        unsupported("AllErrorKernel");
        || reify_test_support::kernel_doubles::AllErrorKernel
    );
}

struct CustomStub;

reify_test_support::impl_all_error_kernel!(CustomStub, "CustomStub refuses");

#[test]
fn impl_all_error_kernel_carries_its_message_into_every_refusal() {
    reify_test_support::kernel_assertions::modes::assert_all_error_taxonomy(
        &mut CustomStub,
        "CustomStub",
    );
}

struct SplicedStub;

reify_test_support::impl_all_error_kernel!(SplicedStub, "SplicedStub refuses", extra {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle])
    }
});

#[test]
fn impl_all_error_kernel_splices_extra_methods_into_the_same_impl() {
    let mut kernel = SplicedStub;

    let edges = kernel
        .extract_edges(GeometryHandleId(5))
        .expect("the spliced extract_edges answers Ok");
    assert_eq!(edges, vec![GeometryHandleId(5)]);

    let executed = kernel.execute(&cube(1.0));
    match executed {
        Err(GeometryError::OperationFailed(msg)) => assert!(
            msg.contains("SplicedStub"),
            "execute must refuse with the spliced stub's message, got {msg:?}"
        ),
        other => panic!("expected Err(GeometryError::OperationFailed(_)), got {other:?}"),
    }
}

const EXTRACTING_STUB_MESSAGE: &str = "ExtractingStub refuses";

struct ExtractingStub;

impl TopologyExtraction for ExtractingStub {
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Ok(vec![handle])
    }

    fn extract_faces(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Err(QueryError::QueryFailed(EXTRACTING_STUB_MESSAGE.into()))
    }

    fn extract_vertices(
        &mut self,
        _handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        Err(QueryError::QueryFailed(EXTRACTING_STUB_MESSAGE.into()))
    }
}

reify_test_support::impl_all_error_kernel!(ExtractingStub, EXTRACTING_STUB_MESSAGE, capabilities {
    fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
        Some(self)
    }

    reify_ir::no_kernel_capabilities!(
        multi_body,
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
});

#[test]
fn impl_all_error_kernel_capabilities_arm_serves_the_written_accessors() {
    let mut kernel = ExtractingStub;

    assert_eq!(
        served_capabilities(&mut kernel),
        BTreeSet::from([KernelCapability::TopologyExtraction])
    );
    assert_eq!(
        kernel_calls::extract_edges(&mut kernel, GeometryHandleId(5)).unwrap(),
        vec![GeometryHandleId(5)]
    );

    match kernel.execute(&cube(1.0)) {
        Err(GeometryError::OperationFailed(msg)) => assert_eq!(msg, EXTRACTING_STUB_MESSAGE),
        other => panic!("expected Err(GeometryError::OperationFailed(_)), got {other:?}"),
    }
}

#[test]
fn on_execute_fires_after_execute_and_execute_with_history() {
    let seen: Log<(String, String, usize)> = new_log();
    let hook_log = Arc::clone(&seen);
    let mut observing = ObservingKernel::new(Box::new(MockGeometryKernel::new())).on_execute(
        move |kernel, op, result| {
            hook_log.lock().unwrap().push((
                format!("{op:?}"),
                format!("{result:?}"),
                kernel.op_count(),
            ));
        },
    );
    let mut bare = MockGeometryKernel::new();

    let (first, second) = (cube(1.0), cube(2.0));
    let executed = observing.execute(&first);
    let with_history = observing.execute_with_history(&second);
    let bare_executed = bare.execute(&first);
    let bare_with_history = bare.execute_with_history(&second);

    assert_eq!(format!("{executed:?}"), format!("{bare_executed:?}"));
    assert_eq!(
        format!("{with_history:?}"),
        format!("{bare_with_history:?}")
    );
    assert_eq!(
        entries(&seen),
        vec![
            (
                format!("{first:?}"),
                format!("{:?}", bare_executed.as_ref()),
                1
            ),
            (
                format!("{second:?}"),
                format!("{:?}", bare_with_history.as_ref().map(|(handle, _)| handle)),
                2
            ),
        ],
        "on_execute must fire once per call, after the inner kernel ran the op, \
         with the inner kernel's result"
    );
}

#[test]
fn on_execute_fires_on_an_err_and_the_err_is_returned_unchanged() {
    let seen: Log<String> = new_log();
    let hook_log = Arc::clone(&seen);
    let inner: Box<dyn GeometryKernel> = Box::new(AllErrorKernel);
    let mut observing = ObservingKernel::new(inner).on_execute(move |_, _, result| {
        hook_log.lock().unwrap().push(format!("{result:?}"));
    });

    let executed = observing.execute(&cube(1.0));
    let refused = AllErrorKernel.execute(&cube(1.0));

    assert_eq!(format!("{executed:?}"), format!("{refused:?}"));
    assert_eq!(entries(&seen), vec![format!("{:?}", refused.as_ref())]);
}

#[test]
fn on_export_fires_after_export_and_export_with_options() {
    let seen: Log<(GeometryHandleId, ExportFormat, String)> = new_log();
    let hook_log = Arc::clone(&seen);
    let observing = ObservingKernel::new(Box::new(MockGeometryKernel::new())).on_export(
        move |_, handle, format, result| {
            hook_log
                .lock()
                .unwrap()
                .push((handle, format, format!("{result:?}")));
        },
    );
    let bare = MockGeometryKernel::new();
    let handle = GeometryHandleId(3);
    let options = ExportOptions::default();

    let (mut written, mut bare_written) = (Vec::new(), Vec::new());
    let exported = observing.export(handle, ExportFormat::Step, &mut written);
    let bare_exported = bare.export(handle, ExportFormat::Step, &mut bare_written);
    let (mut written_with_options, mut bare_written_with_options) = (Vec::new(), Vec::new());
    let warnings = observing.export_with_options(
        handle,
        ExportFormat::Stl,
        &options,
        &mut written_with_options,
    );
    let bare_warnings = bare.export_with_options(
        handle,
        ExportFormat::Stl,
        &options,
        &mut bare_written_with_options,
    );

    assert_eq!(format!("{exported:?}"), format!("{bare_exported:?}"));
    assert_eq!(written, bare_written);
    assert_eq!(format!("{warnings:?}"), format!("{bare_warnings:?}"));
    assert_eq!(written_with_options, bare_written_with_options);
    assert_eq!(
        entries(&seen),
        vec![
            (handle, ExportFormat::Step, "Ok(())".to_string()),
            (handle, ExportFormat::Stl, "Ok(())".to_string()),
        ]
    );
}

#[test]
fn on_tessellate_fires_with_the_inner_kernels_mesh() {
    let seen: Log<(GeometryHandleId, f64, String, Vec<f64>)> = new_log();
    let hook_log = Arc::clone(&seen);
    let observing = ObservingKernel::new(Box::new(MockGeometryKernel::new())).on_tessellate(
        move |kernel, handle, tolerance, result| {
            hook_log.lock().unwrap().push((
                handle,
                tolerance,
                format!("{result:?}"),
                kernel.tessellate_tolerances(),
            ));
        },
    );
    let bare = MockGeometryKernel::new();
    let handle = GeometryHandleId(4);

    let tessellated = observing.tessellate(handle, 0.25);
    let bare_tessellated = bare.tessellate(handle, 0.25);

    assert_eq!(format!("{tessellated:?}"), format!("{bare_tessellated:?}"));
    assert_eq!(
        entries(&seen),
        vec![(
            handle,
            0.25,
            format!("{:?}", bare_tessellated.as_ref()),
            vec![0.25]
        )]
    );
}

#[test]
fn on_ingest_mesh_fires_after_ingest_mesh_and_ingest_mesh_at_resolution_only() {
    let seen: Log<(usize, String)> = new_log();
    let hook_log = Arc::clone(&seen);
    let mut observing = ObservingKernel::new(Box::new(MockGeometryKernel::new())).on_ingest_mesh(
        move |_, mesh, result| {
            hook_log
                .lock()
                .unwrap()
                .push((mesh.vertices.len(), format!("{result:?}")));
        },
    );
    let mut bare = MockGeometryKernel::new();
    let mesh = minimal_valid_mesh(false);
    let resolution = VoxelResolution::MinFeature(1.0);

    let ingested = observing.ingest_mesh(&mesh);
    let at_resolution = observing.ingest_mesh_at_resolution(&mesh, resolution);
    let registered = observing.register_mesh_handle(&mesh);
    let bare_ingested = bare.ingest_mesh(&mesh);
    let bare_at_resolution = bare.ingest_mesh_at_resolution(&mesh, resolution);
    let bare_registered = bare.register_mesh_handle(&mesh);

    assert_eq!(format!("{ingested:?}"), format!("{bare_ingested:?}"));
    assert_eq!(
        format!("{at_resolution:?}"),
        format!("{bare_at_resolution:?}")
    );
    assert_eq!(format!("{registered:?}"), format!("{bare_registered:?}"));
    assert_eq!(
        entries(&seen),
        vec![
            (mesh.vertices.len(), format!("{:?}", bare_ingested.as_ref())),
            (
                mesh.vertices.len(),
                format!("{:?}", bare_at_resolution.as_ref())
            ),
        ],
        "on_ingest_mesh must fire for ingest_mesh and ingest_mesh_at_resolution, \
         and not for register_mesh_handle"
    );
}

#[test]
#[should_panic(expected = "on_execute")]
fn setting_on_execute_twice_panics() {
    let _ = ObservingKernel::new(Box::new(AllErrorKernel))
        .on_execute(|_, _, _| {})
        .on_execute(|_, _, _| {});
}

#[test]
#[should_panic(expected = "on_export")]
fn setting_on_export_twice_panics() {
    let _ = ObservingKernel::new(Box::new(AllErrorKernel))
        .on_export(|_, _, _, _| {})
        .on_export(|_, _, _, _| {});
}

#[test]
#[should_panic(expected = "on_tessellate")]
fn setting_on_tessellate_twice_panics() {
    let _ = ObservingKernel::new(Box::new(AllErrorKernel))
        .on_tessellate(|_, _, _, _| {})
        .on_tessellate(|_, _, _, _| {});
}

#[test]
#[should_panic(expected = "on_ingest_mesh")]
fn setting_on_ingest_mesh_twice_panics() {
    let _ = ObservingKernel::new(Box::new(AllErrorKernel))
        .on_ingest_mesh(|_, _, _| {})
        .on_ingest_mesh(|_, _, _| {});
}
