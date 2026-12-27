//! `OcctKernel::execute_with_history` is the one op-to-history lowering: each
//! history op reaches its record kind.

use reify_ir::{AttributeHistory, GeometryHandleId, GeometryOp};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::metres;

const MM: f64 = 1e-3;

fn make(kernel: &mut OcctKernel, op: GeometryOp) -> GeometryHandleId {
    match kernel.execute(&op) {
        Ok(handle) => handle.id,
        Err(e) => panic!("fixture {op:?} failed: {e:?}"),
    }
}

fn cube_10mm(kernel: &mut OcctKernel) -> GeometryHandleId {
    make(
        kernel,
        GeometryOp::Box {
            size_x: metres(10.0 * MM),
            size_y: metres(10.0 * MM),
            size_z: metres(10.0 * MM),
        },
    )
}

fn square_10mm(kernel: &mut OcctKernel) -> GeometryHandleId {
    make(
        kernel,
        GeometryOp::RectangleProfile {
            width: metres(10.0 * MM),
            height: metres(10.0 * MM),
        },
    )
}

type IsRecordKind = fn(&AttributeHistory) -> bool;

#[test]
fn history_lowering_routes_each_op_to_its_record_kind() {
    let mut kernel = OcctKernel::new();
    let a = cube_10mm(&mut kernel);
    let unmoved_b = cube_10mm(&mut kernel);
    let b = make(
        &mut kernel,
        GeometryOp::Translate {
            target: unmoved_b,
            dx: 5.0 * MM,
            dy: 0.0,
            dz: 0.0,
        },
    );
    let profile = square_10mm(&mut kernel);
    let path = make(
        &mut kernel,
        GeometryOp::LineSegment {
            x1: 0.0,
            y1: 0.0,
            z1: 0.0,
            x2: 0.0,
            y2: 0.0,
            z2: 20.0 * MM,
        },
    );
    let unraised = square_10mm(&mut kernel);
    let raised = make(
        &mut kernel,
        GeometryOp::Translate {
            target: unraised,
            dx: 0.0,
            dy: 0.0,
            dz: 10.0 * MM,
        },
    );
    let edge = kernel.extract_edges(a).expect("box edges")[0];

    let cases: Vec<(GeometryOp, IsRecordKind)> = vec![
        (
            GeometryOp::Extrude {
                profile,
                distance: metres(5.0 * MM),
            },
            |h| matches!(h, AttributeHistory::Extrude(_)),
        ),
        (
            GeometryOp::Revolve {
                profile,
                axis_origin: [20.0 * MM, 0.0, 0.0],
                axis_dir: [0.0, 1.0, 0.0],
                angle_rad: std::f64::consts::FRAC_PI_2,
            },
            |h| matches!(h, AttributeHistory::Revolve(_)),
        ),
        (GeometryOp::Sweep { profile, path }, |h| {
            matches!(h, AttributeHistory::Sweep(_))
        }),
        (
            GeometryOp::Loft {
                profiles: vec![profile, raised],
            },
            |h| matches!(h, AttributeHistory::Loft(_)),
        ),
        (GeometryOp::Union { left: a, right: b }, |h| {
            matches!(h, AttributeHistory::Boolean(_))
        }),
        (GeometryOp::Difference { left: a, right: b }, |h| {
            matches!(h, AttributeHistory::Boolean(_))
        }),
        (GeometryOp::Intersection { left: a, right: b }, |h| {
            matches!(h, AttributeHistory::Boolean(_))
        }),
        (
            GeometryOp::Fillet {
                target: a,
                edges: vec![],
                radius: metres(MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::Fillet {
                target: a,
                edges: vec![edge],
                radius: metres(MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::Chamfer {
                target: a,
                edges: vec![],
                distance: metres(MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::Chamfer {
                target: a,
                edges: vec![edge],
                distance: metres(MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::ChamferAsymmetric {
                target: a,
                edges: vec![],
                d1: metres(MM),
                d2: metres(2.0 * MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::ChamferAsymmetric {
                target: a,
                edges: vec![edge],
                d1: metres(MM),
                d2: metres(2.0 * MM),
            },
            |h| matches!(h, AttributeHistory::LocalFeature(_)),
        ),
        (
            GeometryOp::Box {
                size_x: metres(10.0 * MM),
                size_y: metres(10.0 * MM),
                size_z: metres(10.0 * MM),
            },
            |h| matches!(h, AttributeHistory::None),
        ),
    ];
    for (op, is_expected_kind) in cases {
        match kernel.execute_with_history(&op) {
            Ok((_, history)) => assert!(is_expected_kind(&history), "{op:?} gave {history:?}"),
            Err(e) => panic!("{op:?} failed: {e:?}"),
        }
    }
}
