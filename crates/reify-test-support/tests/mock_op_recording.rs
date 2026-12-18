//! `MockGeometryKernel` records each op `execute` receives and stamps the result's repr.

use reify_ir::{BRepKind, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, Value};
use reify_test_support::assert_value_approx;
use reify_test_support::mocks::MockGeometryKernel;
use reify_test_support::values::{meters, mm3, point3};

#[test]
fn mock_geometry_kernel_tracks_ops() {
    let mut kernel = MockGeometryKernel::new();
    let op = GeometryOp::Box {
        size_x: Value::length(0.08),
        size_y: Value::length(0.1),
        size_z: Value::length(0.005),
    };

    let handle = kernel.execute(&op).unwrap();
    assert_eq!(handle.id, GeometryHandleId(1));
    assert_eq!(kernel.operations().len(), 1);
}

#[test]
fn mock_geometry_kernel_incrementing_handles() {
    let mut kernel = MockGeometryKernel::new();
    let op = GeometryOp::Sphere {
        radius: Value::length(0.01),
    };

    let h1 = kernel.execute(&op).unwrap();
    let h2 = kernel.execute(&op).unwrap();
    assert_eq!(h1.id, GeometryHandleId(1));
    assert_eq!(h2.id, GeometryHandleId(2));
}

// step-7: failing tests for operation inspection helpers
#[test]
fn mock_last_op_empty_returns_none() {
    let kernel = MockGeometryKernel::new();
    assert!(kernel.last_op().is_none());
}

#[test]
fn mock_last_op_returns_most_recent() {
    let mut kernel = MockGeometryKernel::new();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();
    kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let last = kernel.last_op().unwrap();
    assert!(matches!(last.op, GeometryOp::Box { .. }));
    assert_eq!(last.result_handle, GeometryHandleId(2));
}

#[test]
fn mock_op_count_tracks_operations() {
    let mut kernel = MockGeometryKernel::new();
    assert_eq!(kernel.op_count(), 0);

    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();
    assert_eq!(kernel.op_count(), 1);

    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.02),
        })
        .unwrap();
    assert_eq!(kernel.op_count(), 2);
}

#[test]
fn mock_find_ops_filters_by_predicate() {
    let mut kernel = MockGeometryKernel::new();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();
    kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.05),
        })
        .unwrap();

    let spheres = kernel.find_ops(|op| matches!(op, GeometryOp::Sphere { .. }));
    assert_eq!(spheres.len(), 2);
    assert_eq!(spheres[0].result_handle, GeometryHandleId(1));
    assert_eq!(spheres[1].result_handle, GeometryHandleId(3));
}

#[test]
fn mock_has_op_returns_true_when_match_exists() {
    let mut kernel = MockGeometryKernel::new();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();

    assert!(kernel.has_op(|op| matches!(op, GeometryOp::Sphere { .. })));
    assert!(!kernel.has_op(|op| matches!(op, GeometryOp::Box { .. })));
}

// step-9: tests exercising all transform ops
#[test]
fn mock_execute_translate_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let base = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Translate {
            target: base.id,
            dx: 1.0,
            dy: 2.0,
            dz: 3.0,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    let ops = kernel.operations();
    assert_eq!(ops.len(), 2);
    match &ops[1].op {
        GeometryOp::Translate { target, dx, dy, dz } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert!((dx - 1.0).abs() < 1e-12);
            assert!((dy - 2.0).abs() < 1e-12);
            assert!((dz - 3.0).abs() < 1e-12);
        }
        other => panic!("expected Translate, got {:?}", other),
    }
}

#[test]
fn mock_execute_rotate_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let base = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.05),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Rotate {
            target: base.id,
            axis: [0.0, 0.0, 1.0],
            angle_rad: std::f64::consts::FRAC_PI_2,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Rotate {
            target,
            axis,
            angle_rad,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*axis, [0.0, 0.0, 1.0]);
            assert!((angle_rad - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        }
        other => panic!("expected Rotate, got {:?}", other),
    }
}

#[test]
fn mock_execute_scale_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let base = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Scale {
            target: base.id,
            factor: 2.5,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Scale { target, factor } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert!((factor - 2.5).abs() < 1e-12);
        }
        other => panic!("expected Scale, got {:?}", other),
    }
}

#[test]
fn mock_execute_rotate_around_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let base = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::length(0.02),
            height: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::RotateAround {
            target: base.id,
            point: [1.0, 0.0, 0.0],
            axis: [0.0, 1.0, 0.0],
            angle_rad: std::f64::consts::PI,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::RotateAround {
            target,
            point,
            axis,
            angle_rad,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*point, [1.0, 0.0, 0.0]);
            assert_eq!(*axis, [0.0, 1.0, 0.0]);
            assert!((angle_rad - std::f64::consts::PI).abs() < 1e-12);
        }
        other => panic!("expected RotateAround, got {:?}", other),
    }
}

// step-9 continued: tests exercising boolean ops
#[test]
fn mock_execute_union_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let left = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();
    let right = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.05),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Union {
            left: left.id,
            right: right.id,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(3));
    match &kernel.operations()[2].op {
        GeometryOp::Union { left, right } => {
            assert_eq!(*left, GeometryHandleId(1));
            assert_eq!(*right, GeometryHandleId(2));
        }
        other => panic!("expected Union, got {:?}", other),
    }
}

#[test]
fn mock_execute_difference_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let left = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();
    let right = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::length(0.02),
            height: Value::length(0.2),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Difference {
            left: left.id,
            right: right.id,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(3));
    match &kernel.operations()[2].op {
        GeometryOp::Difference { left, right } => {
            assert_eq!(*left, GeometryHandleId(1));
            assert_eq!(*right, GeometryHandleId(2));
        }
        other => panic!("expected Difference, got {:?}", other),
    }
}

#[test]
fn mock_execute_intersection_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let left = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();
    let right = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.08),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Intersection {
            left: left.id,
            right: right.id,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(3));
    match &kernel.operations()[2].op {
        GeometryOp::Intersection { left, right } => {
            assert_eq!(*left, GeometryHandleId(1));
            assert_eq!(*right, GeometryHandleId(2));
        }
        other => panic!("expected Intersection, got {:?}", other),
    }
}

fn bbox_json(min: [f64; 3], max: [f64; 3]) -> Value {
    Value::String(format!(
        "{{\"xmin\":{},\"ymin\":{},\"zmin\":{},\"xmax\":{},\"ymax\":{},\"zmax\":{}}}",
        min[0], min[1], min[2], max[0], max[1], max[2]
    ))
}

/// Run `op(left, right)` on a mock whose handles 1 and 2 have the given
/// raw `BoundingBox` query payloads staged (`None` = unstaged) and return
/// the result's repr.
fn boolean_repr_staged(
    left_payload: Option<Value>,
    right_payload: Option<Value>,
    op: impl Fn(GeometryHandleId, GeometryHandleId) -> GeometryOp,
) -> Option<BRepKind> {
    let mut kernel = MockGeometryKernel::new();
    if let Some(payload) = left_payload {
        kernel = kernel.with_bbox_result(GeometryHandleId(1), payload);
    }
    if let Some(payload) = right_payload {
        kernel = kernel.with_bbox_result(GeometryHandleId(2), payload);
    }
    let unit_box = GeometryOp::Box {
        size_x: Value::length(1.0),
        size_y: Value::length(1.0),
        size_z: Value::length(1.0),
    };
    let left = kernel.execute(&unit_box).unwrap();
    let right = kernel.execute(&unit_box).unwrap();
    kernel.execute(&op(left.id, right.id)).unwrap().repr
}

/// [`boolean_repr_staged`] with well-formed `(min, max)` bboxes.
fn boolean_repr(
    left_bbox: Option<([f64; 3], [f64; 3])>,
    right_bbox: Option<([f64; 3], [f64; 3])>,
    op: impl Fn(GeometryHandleId, GeometryHandleId) -> GeometryOp,
) -> Option<BRepKind> {
    let payload =
        |bbox: Option<([f64; 3], [f64; 3])>| bbox.map(|(min, max)| bbox_json(min, max));
    boolean_repr_staged(payload(left_bbox), payload(right_bbox), op)
}

const UNIT: ([f64; 3], [f64; 3]) = ([0.0; 3], [1.0; 3]);
const OVERLAPPING: ([f64; 3], [f64; 3]) = ([0.5; 3], [1.5; 3]);
const FAR_AWAY: ([f64; 3], [f64; 3]) = ([5.0; 3], [6.0; 3]);
const ENGULFING: ([f64; 3], [f64; 3]) = ([-1.0; 3], [2.0; 3]);

fn union(left: GeometryHandleId, right: GeometryHandleId) -> GeometryOp {
    GeometryOp::Union { left, right }
}
fn difference(left: GeometryHandleId, right: GeometryHandleId) -> GeometryOp {
    GeometryOp::Difference { left, right }
}
fn intersection(left: GeometryHandleId, right: GeometryHandleId) -> GeometryOp {
    GeometryOp::Intersection { left, right }
}

#[test]
fn mock_union_of_disjoint_bboxes_is_compound() {
    assert_eq!(
        boolean_repr(Some(UNIT), Some(FAR_AWAY), union),
        Some(BRepKind::Compound)
    );
}

#[test]
fn mock_union_of_overlapping_or_unstaged_operands_is_solid() {
    assert_eq!(
        boolean_repr(Some(UNIT), Some(OVERLAPPING), union),
        Some(BRepKind::Solid)
    );
    assert_eq!(boolean_repr(Some(UNIT), None, union), Some(BRepKind::Solid));
    assert_eq!(boolean_repr(None, None, union), Some(BRepKind::Solid));
}

#[test]
fn mock_union_of_touching_bboxes_is_solid() {
    let touching = ([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]);
    assert_eq!(
        boolean_repr(Some(UNIT), Some(touching), union),
        Some(BRepKind::Solid)
    );
}

#[test]
fn mock_union_with_an_unusable_staged_bbox_is_solid() {
    // Not a string, not JSON, JSON missing coordinates. The usable
    // partner is FAR_AWAY: a decoder that fell back to a default box at
    // the origin would call the pair disjoint.
    let unusable = [
        Value::Bool(true),
        Value::String("not json".to_string()),
        Value::String("{\"xmin\":0.0}".to_string()),
    ];
    let far_away = || Some(bbox_json(FAR_AWAY.0, FAR_AWAY.1));
    for payload in unusable {
        assert_eq!(
            boolean_repr_staged(far_away(), Some(payload.clone()), union),
            Some(BRepKind::Solid),
            "unusable right bbox {payload:?}"
        );
        assert_eq!(
            boolean_repr_staged(Some(payload.clone()), far_away(), union),
            Some(BRepKind::Solid),
            "unusable left bbox {payload:?}"
        );
    }
}

#[test]
fn mock_intersection_of_disjoint_bboxes_is_empty_compound() {
    assert_eq!(
        boolean_repr(Some(UNIT), Some(FAR_AWAY), intersection),
        Some(BRepKind::Compound)
    );
    assert_eq!(
        boolean_repr(Some(UNIT), Some(OVERLAPPING), intersection),
        Some(BRepKind::Solid)
    );
}

#[test]
fn mock_difference_by_strictly_engulfing_tool_is_empty_compound() {
    assert_eq!(
        boolean_repr(Some(UNIT), Some(ENGULFING), difference),
        Some(BRepKind::Compound)
    );
    // Reversed roles: a small tool cutting a big argument leaves a solid.
    assert_eq!(
        boolean_repr(Some(ENGULFING), Some(UNIT), difference),
        Some(BRepKind::Solid)
    );
    // Disjoint tool removes nothing.
    assert_eq!(
        boolean_repr(Some(UNIT), Some(FAR_AWAY), difference),
        Some(BRepKind::Solid)
    );
}

#[test]
fn mock_difference_by_equal_or_face_sharing_tool_bbox_is_solid() {
    // Equal bboxes: the boxes cannot tell an identical-shape cut (empty in
    // OCCT) from a cut by a smaller solid, so containment must be strict.
    assert_eq!(
        boolean_repr(Some(UNIT), Some(UNIT), difference),
        Some(BRepKind::Solid)
    );
    // Tool boxes covering the argument's but sharing its x = 0 / x = 1 face plane.
    let sharing_min_face = ([0.0, -1.0, -1.0], [2.0, 2.0, 2.0]);
    let sharing_max_face = ([-1.0, -1.0, -1.0], [1.0, 2.0, 2.0]);
    for tool in [sharing_min_face, sharing_max_face] {
        assert_eq!(
            boolean_repr(Some(UNIT), Some(tool), difference),
            Some(BRepKind::Solid),
            "tool bbox {tool:?}"
        );
    }
}

// step-11: tests exercising shape and manufacturing ops
#[test]
fn mock_execute_extrude_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let profile = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.001),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Extrude {
            profile: profile.id,
            distance: Value::length(0.05),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Extrude { profile, distance } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*distance, Value::length(0.05));
        }
        other => panic!("expected Extrude, got {:?}", other),
    }
}

#[test]
fn mock_execute_revolve_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let profile = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.05),
            size_z: Value::length(0.001),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Revolve {
            profile: profile.id,
            axis_origin: [0.0, 0.0, 0.0],
            axis_dir: [0.0, 0.0, 1.0],
            angle_rad: std::f64::consts::TAU,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Revolve {
            profile,
            axis_origin,
            axis_dir,
            angle_rad,
        } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*axis_origin, [0.0, 0.0, 0.0]);
            assert_eq!(*axis_dir, [0.0, 0.0, 1.0]);
            assert!((angle_rad - std::f64::consts::TAU).abs() < 1e-12);
        }
        other => panic!("expected Revolve, got {:?}", other),
    }
}

#[test]
fn mock_execute_sweep_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let profile = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();
    let path = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::length(0.005),
            height: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Sweep {
            profile: profile.id,
            path: path.id,
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(3));
    match &kernel.operations()[2].op {
        GeometryOp::Sweep { profile, path } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*path, GeometryHandleId(2));
        }
        other => panic!("expected Sweep, got {:?}", other),
    }
}

#[test]
fn mock_execute_loft_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let p1 = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.05),
        })
        .unwrap();
    let p2 = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.03),
        })
        .unwrap();
    let p3 = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Loft {
            profiles: vec![p1.id, p2.id, p3.id],
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(4));
    match &kernel.operations()[3].op {
        GeometryOp::Loft { profiles } => {
            assert_eq!(
                *profiles,
                vec![
                    GeometryHandleId(1),
                    GeometryHandleId(2),
                    GeometryHandleId(3)
                ]
            );
        }
        other => panic!("expected Loft, got {:?}", other),
    }
}

#[test]
fn mock_execute_draft_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.05),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Draft {
            target: target.id,
            faces: vec![],
            angle: Value::angle(0.05),
            plane_origin: [0.0, 0.0, -0.025],
            plane_normal: [0.0, 0.0, 1.0],
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Draft {
            target,
            faces,
            angle,
            plane_origin,
            plane_normal,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert!(faces.is_empty(), "expected empty faces for back-compat draft");
            assert_eq!(
                *angle,
                Value::angle(0.05),
                "Draft fixtures are retyped to ANGLE ahead of δ's (5780) draft \
                 gate — task 5777. Production's draft path is still an ungated \
                 raw-Value passthrough (`let angle = eval_arg(\"angle\")?` in \
                 reify-eval's modify_draft), so for a bare .ri literal it still \
                 emits Value::Real today"
            );
            assert_eq!(*plane_origin, [0.0, 0.0, -0.025]);
            assert_eq!(*plane_normal, [0.0, 0.0, 1.0]);
        }
        other => panic!("expected Draft, got {:?}", other),
    }
}

#[test]
fn mock_execute_thicken_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.05),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Thicken {
            target: target.id,
            offset: Value::length(0.002),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Thicken { target, offset } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*offset, Value::length(0.002));
        }
        other => panic!("expected Thicken, got {:?}", other),
    }
}

#[test]
fn mock_execute_shell_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Shell {
            target: target.id,
            thickness: Value::length(0.003),
            faces_to_remove: vec![0, 3],
            open_face_handles: vec![],
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Shell {
            target,
            thickness,
            faces_to_remove,
            open_face_handles: _,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*thickness, Value::length(0.003));
            assert_eq!(*faces_to_remove, vec![0, 3]);
        }
        other => panic!("expected Shell, got {:?}", other),
    }
}

// step-13: tests exercising pattern and edge ops
#[test]
fn mock_execute_linear_pattern_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.01),
            size_y: Value::length(0.01),
            size_z: Value::length(0.01),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::LinearPattern {
            target: target.id,
            direction: [1.0, 0.0, 0.0],
            count: 5,
            spacing: Value::length(0.02),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::LinearPattern {
            target,
            direction,
            count,
            spacing,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*direction, [1.0, 0.0, 0.0]);
            assert_eq!(*count, 5);
            assert_eq!(*spacing, Value::length(0.02));
        }
        other => panic!("expected LinearPattern, got {:?}", other),
    }
}

#[test]
fn mock_execute_circular_pattern_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::length(0.005),
            height: Value::length(0.02),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::CircularPattern {
            target: target.id,
            axis_origin: [0.0, 0.0, 0.0],
            axis_dir: [0.0, 0.0, 1.0],
            count: 6,
            angle: Value::Real(std::f64::consts::TAU),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::CircularPattern {
            target,
            axis_origin,
            axis_dir,
            count,
            angle,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*axis_origin, [0.0, 0.0, 0.0]);
            assert_eq!(*axis_dir, [0.0, 0.0, 1.0]);
            assert_eq!(*count, 6);
            assert_eq!(*angle, Value::Real(std::f64::consts::TAU));
        }
        other => panic!("expected CircularPattern, got {:?}", other),
    }
}

#[test]
fn mock_execute_mirror_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.05),
            size_y: Value::length(0.05),
            size_z: Value::length(0.05),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Mirror {
            target: target.id,
            plane_origin: [0.0, 0.0, 0.0],
            plane_normal: [1.0, 0.0, 0.0],
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Mirror {
            target,
            plane_origin,
            plane_normal,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*plane_origin, [0.0, 0.0, 0.0]);
            assert_eq!(*plane_normal, [1.0, 0.0, 0.0]);
        }
        other => panic!("expected Mirror, got {:?}", other),
    }
}

#[test]
fn mock_execute_linear_pattern_2d_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.01),
            size_y: Value::length(0.01),
            size_z: Value::length(0.01),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::LinearPattern2D {
            target: target.id,
            direction1: [1.0, 0.0, 0.0],
            count1: 3,
            spacing1: Value::length(0.02),
            direction2: [0.0, 1.0, 0.0],
            count2: 4,
            spacing2: Value::length(0.03),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::LinearPattern2D {
            target,
            direction1,
            count1,
            spacing1,
            direction2,
            count2,
            spacing2,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*direction1, [1.0, 0.0, 0.0]);
            assert_eq!(*count1, 3);
            assert_eq!(*spacing1, Value::length(0.02));
            assert_eq!(*direction2, [0.0, 1.0, 0.0]);
            assert_eq!(*count2, 4);
            assert_eq!(*spacing2, Value::length(0.03));
        }
        other => panic!("expected LinearPattern2D, got {:?}", other),
    }
}

#[test]
fn mock_execute_arbitrary_pattern_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.01),
            size_y: Value::length(0.01),
            size_z: Value::length(0.01),
        })
        .unwrap();

    let identity = [1.0, 0.0, 0.0, 0.0];
    let transforms = vec![
        (identity, [0.02, 0.0, 0.0]),
        (identity, [0.0, 0.02, 0.0]),
        (identity, [0.02, 0.02, 0.0]),
    ];
    let handle = kernel
        .execute(&GeometryOp::ArbitraryPattern {
            target: target.id,
            transforms: transforms.clone(),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::ArbitraryPattern {
            target,
            transforms: recorded_transforms,
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(recorded_transforms.len(), 3);
            assert_eq!(recorded_transforms[0], (identity, [0.02, 0.0, 0.0]));
            assert_eq!(recorded_transforms[1], (identity, [0.0, 0.02, 0.0]));
            assert_eq!(recorded_transforms[2], (identity, [0.02, 0.02, 0.0]));
        }
        other => panic!("expected ArbitraryPattern, got {:?}", other),
    }
}

#[test]
fn mock_execute_fillet_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Fillet {
            target: target.id,
            edges: vec![],
            radius: Value::length(0.005),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Fillet { target, radius, .. } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*radius, Value::length(0.005));
        }
        other => panic!("expected Fillet, got {:?}", other),
    }
}

#[test]
fn mock_execute_chamfer_records_op() {
    let mut kernel = MockGeometryKernel::new();
    let target = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.1),
            size_z: Value::length(0.1),
        })
        .unwrap();

    let handle = kernel
        .execute(&GeometryOp::Chamfer {
            target: target.id,
            edges: vec![],
            distance: Value::length(0.003),
        })
        .unwrap();

    assert_eq!(handle.id, GeometryHandleId(2));
    match &kernel.operations()[1].op {
        GeometryOp::Chamfer {
            target, distance, ..
        } => {
            assert_eq!(*target, GeometryHandleId(1));
            assert_eq!(*distance, Value::length(0.003));
        }
        other => panic!("expected Chamfer, got {:?}", other),
    }
}

// step-15: integration test — multi-op workflow with queries + inspection
#[test]
fn mock_multi_op_workflow_with_queries_and_inspection() {
    let mut kernel = MockGeometryKernel::new();

    // Create a box
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.1),
            size_y: Value::length(0.2),
            size_z: Value::length(0.05),
        })
        .unwrap();
    assert_eq!(box_h.id, GeometryHandleId(1));

    // Scale the box
    let scaled_h = kernel
        .execute(&GeometryOp::Scale {
            target: box_h.id,
            factor: 2.0,
        })
        .unwrap();
    assert_eq!(scaled_h.id, GeometryHandleId(2));

    // Translate the scaled box
    let translated_h = kernel
        .execute(&GeometryOp::Translate {
            target: scaled_h.id,
            dx: 0.5,
            dy: 0.0,
            dz: 0.0,
        })
        .unwrap();
    assert_eq!(translated_h.id, GeometryHandleId(3));

    // Create a linear pattern
    let pattern_h = kernel
        .execute(&GeometryOp::LinearPattern {
            target: translated_h.id,
            direction: [1.0, 0.0, 0.0],
            count: 3,
            spacing: Value::length(0.3),
        })
        .unwrap();
    assert_eq!(pattern_h.id, GeometryHandleId(4));

    // Verify operation count
    assert_eq!(kernel.op_count(), 4);

    // Verify inspection helpers
    assert!(kernel.has_op(|op| matches!(op, GeometryOp::Scale { .. })));
    assert!(kernel.has_op(|op| matches!(op, GeometryOp::LinearPattern { .. })));
    assert!(!kernel.has_op(|op| matches!(op, GeometryOp::Fillet { .. })));

    let last = kernel.last_op().unwrap();
    assert!(matches!(last.op, GeometryOp::LinearPattern { .. }));
    assert_eq!(last.result_handle, GeometryHandleId(4));

    let boxes = kernel.find_ops(|op| matches!(op, GeometryOp::Box { .. }));
    assert_eq!(boxes.len(), 1);

    // Configure per-query-type results and verify queries
    // Note: kernel needs to be rebuilt since it was consumed by execute (mut)
    // But with_*_result consumes self, so we build a new kernel for query tests.
    let query_kernel = MockGeometryKernel::new()
        .with_volume_result(pattern_h.id, mm3(8000.0))
        .with_bbox_result(
            pattern_h.id,
            Value::List(vec![point3(0.0, 0.0, 0.0), point3(1.0, 0.4, 0.1)]),
        );

    let volume = query_kernel
        .query(&GeometryQuery::Volume(pattern_h.id))
        .unwrap();
    assert_eq!(volume, mm3(8000.0));

    let bbox = query_kernel
        .query(&GeometryQuery::BoundingBox(pattern_h.id))
        .unwrap();
    match bbox {
        Value::List(items) => {
            assert_eq!(items.len(), 2);
            assert_value_approx!(items[0], point3(0.0, 0.0, 0.0));
            assert_value_approx!(items[1], point3(1.0, 0.4, 0.1));
        }
        other => panic!("expected List, got {:?}", other),
    }

    // Verify that querying an unconfigured query type falls back correctly
    let fallback_kernel = MockGeometryKernel::new()
        .with_query_result(GeometryHandleId(1), meters(42.0))
        .with_volume_result(GeometryHandleId(1), mm3(100.0));

    // Volume uses typed result
    let vol = fallback_kernel
        .query(&GeometryQuery::Volume(GeometryHandleId(1)))
        .unwrap();
    assert_eq!(vol, mm3(100.0));

    // SurfaceArea falls back to generic
    let area = fallback_kernel
        .query(&GeometryQuery::SurfaceArea(GeometryHandleId(1)))
        .unwrap();
    assert_eq!(area, meters(42.0));
}

#[test]
fn mock_find_ops_does_not_poison_mutex_on_closure_panic() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let mut kernel = MockGeometryKernel::new();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();

    // Call find_ops with a closure that panics — catch the panic
    let result = catch_unwind(AssertUnwindSafe(|| {
        kernel.find_ops(|_op| panic!("deliberate panic inside find_ops closure"));
    }));
    assert!(result.is_err(), "closure should have panicked");

    // After the caught panic, the mutex must NOT be poisoned:
    // op_count() and last_op() should still work.
    assert_eq!(kernel.op_count(), 1);
    assert!(kernel.last_op().is_some());
}

#[test]
fn mock_has_op_does_not_poison_mutex_on_closure_panic() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let mut kernel = MockGeometryKernel::new();
    kernel
        .execute(&GeometryOp::Sphere {
            radius: Value::length(0.01),
        })
        .unwrap();

    // Call has_op with a closure that panics — catch the panic
    let result = catch_unwind(AssertUnwindSafe(|| {
        kernel.has_op(|_op| panic!("deliberate panic inside has_op closure"));
    }));
    assert!(result.is_err(), "closure should have panicked");

    // After the caught panic, the mutex must NOT be poisoned:
    // op_count() and last_op() should still work.
    assert_eq!(kernel.op_count(), 1);
    assert!(kernel.last_op().is_some());
}
