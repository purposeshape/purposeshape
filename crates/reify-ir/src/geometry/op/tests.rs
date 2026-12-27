use super::*;

/// A test-fixture `Length` of `m` metres. reify-ir cannot dev-depend on
/// reify-test-support (`tests/dag_invariant.rs`), so this is the crate-local
/// stand-in for `reify_test_support::quantities::metres`.
fn metres(m: f64) -> Length {
    Length::from_metres(m).expect("a finite test length")
}

#[test]
fn geometry_op_revolve_variant_exists() {
    let op = GeometryOp::Revolve {
        profile: GeometryHandleId(1),
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: std::f64::consts::TAU,
    };
    match &op {
        GeometryOp::Revolve {
            profile,
            axis_origin,
            axis_dir,
            angle_rad,
        } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*axis_origin, [0.0, 0.0, 0.0]);
            assert_eq!(*axis_dir, [0.0, 0.0, 1.0]);
            assert!((*angle_rad - std::f64::consts::TAU).abs() < 1e-15);
        }
        _ => panic!("expected Revolve variant"),
    }
}

#[test]
fn geometry_op_sweep_variant_exists() {
    let op = GeometryOp::Sweep {
        profile: GeometryHandleId(1),
        path: GeometryHandleId(2),
    };
    match &op {
        GeometryOp::Sweep { profile, path } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*path, GeometryHandleId(2));
        }
        _ => panic!("expected Sweep variant"),
    }
}

#[test]
fn geometry_op_line_segment_variant_exists() {
    let op = GeometryOp::LineSegment {
        x1: 0.0,
        y1: 0.0,
        z1: 0.0,
        x2: 1.0,
        y2: 2.0,
        z2: 3.0,
    };
    match &op {
        GeometryOp::LineSegment {
            x1,
            y1,
            z1,
            x2,
            y2,
            z2,
        } => {
            assert_eq!((*x1, *y1, *z1), (0.0, 0.0, 0.0));
            assert_eq!((*x2, *y2, *z2), (1.0, 2.0, 3.0));
        }
        _ => panic!("expected LineSegment variant"),
    }
}

#[test]
fn geometry_op_arc_variant_exists() {
    let op = GeometryOp::Arc {
        center: [1.0, 2.0, 3.0],
        radius: 5.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::FRAC_PI_2,
        axis: [0.0, 0.0, 1.0],
    };
    match &op {
        GeometryOp::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            axis,
        } => {
            assert_eq!(*center, [1.0, 2.0, 3.0]);
            assert_eq!(*radius, 5.0);
            assert_eq!(*start_angle, 0.0);
            assert!((*end_angle - std::f64::consts::FRAC_PI_2).abs() < 1e-15);
            assert_eq!(*axis, [0.0, 0.0, 1.0]);
        }
        _ => panic!("expected Arc variant"),
    }
}

#[test]
fn geometry_op_helix_variant_exists() {
    let op = GeometryOp::Helix {
        radius: 10.0,
        pitch: 2.0,
        height: 20.0,
    };
    match &op {
        GeometryOp::Helix {
            radius,
            pitch,
            height,
        } => {
            assert_eq!(*radius, 10.0);
            assert_eq!(*pitch, 2.0);
            assert_eq!(*height, 20.0);
        }
        _ => panic!("expected Helix variant"),
    }
}

#[test]
fn geometry_op_interp_curve_variant_exists() {
    let op = GeometryOp::InterpCurve {
        points: vec![
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 1.0, 0.0],
        ],
    };
    match &op {
        GeometryOp::InterpCurve { points } => {
            assert_eq!(points.len(), 4);
            assert_eq!(points[0], [0.0, 0.0, 0.0]);
            assert_eq!(points[3], [3.0, 1.0, 0.0]);
        }
        _ => panic!("expected InterpCurve variant"),
    }
}

#[test]
fn geometry_op_bezier_curve_variant_exists() {
    let op = GeometryOp::BezierCurve {
        control_points: vec![
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [3.0, 2.0, 0.0],
            [4.0, 0.0, 0.0],
        ],
    };
    match &op {
        GeometryOp::BezierCurve { control_points } => {
            assert_eq!(control_points.len(), 4);
            assert_eq!(control_points[0], [0.0, 0.0, 0.0]);
        }
        _ => panic!("expected BezierCurve variant"),
    }
}

#[test]
fn geometry_op_extrude_symmetric_variant_exists() {
    let op = GeometryOp::ExtrudeSymmetric {
        profile: GeometryHandleId(1),
        distance: Value::Real(0.01),
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("ExtrudeSymmetric"));
    match &cloned {
        GeometryOp::ExtrudeSymmetric { profile, distance } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert!((distance.as_f64().unwrap() - 0.01).abs() < 1e-15);
        }
        _ => panic!("expected ExtrudeSymmetric variant"),
    }
}

#[test]
fn geometry_op_sweep_guided_variant_exists() {
    let op = GeometryOp::SweepGuided {
        profile: GeometryHandleId(1),
        path: GeometryHandleId(2),
        guide: GeometryHandleId(3),
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("SweepGuided"));
    match &cloned {
        GeometryOp::SweepGuided {
            profile,
            path,
            guide,
        } => {
            assert_eq!(*profile, GeometryHandleId(1));
            assert_eq!(*path, GeometryHandleId(2));
            assert_eq!(*guide, GeometryHandleId(3));
        }
        _ => panic!("expected SweepGuided variant"),
    }
}

#[test]
fn geometry_op_loft_guided_variant_exists() {
    let op = GeometryOp::LoftGuided {
        profiles: vec![GeometryHandleId(1), GeometryHandleId(2)],
        guides: vec![GeometryHandleId(3)],
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("LoftGuided"));
    match &cloned {
        GeometryOp::LoftGuided { profiles, guides } => {
            assert_eq!(profiles.len(), 2);
            assert_eq!(profiles[0], GeometryHandleId(1));
            assert_eq!(profiles[1], GeometryHandleId(2));
            assert_eq!(guides.len(), 1);
            assert_eq!(guides[0], GeometryHandleId(3));
        }
        _ => panic!("expected LoftGuided variant"),
    }
}

#[test]
fn geometry_op_tube_variant_exists() {
    let op = GeometryOp::Tube {
        outer_r: Value::Real(0.010),
        inner_r: Value::Real(0.005),
        height: Value::Real(0.020),
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("Tube"));
    match &cloned {
        GeometryOp::Tube {
            outer_r,
            inner_r,
            height,
        } => {
            assert!((outer_r.as_f64().unwrap() - 0.010).abs() < 1e-15);
            assert!((inner_r.as_f64().unwrap() - 0.005).abs() < 1e-15);
            assert!((height.as_f64().unwrap() - 0.020).abs() < 1e-15);
        }
        _ => panic!("expected Tube variant"),
    }
}

#[test]
fn geometry_op_pipe_variant_exists() {
    let op = GeometryOp::Pipe {
        path: GeometryHandleId(1),
        radius: Value::Real(0.002),
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("Pipe"));
    match &cloned {
        GeometryOp::Pipe { path, radius } => {
            assert_eq!(*path, GeometryHandleId(1));
            assert!((radius.as_f64().unwrap() - 0.002).abs() < 1e-15);
        }
        _ => panic!("expected Pipe variant"),
    }
}

#[test]
fn geometry_op_nurbs_curve_variant_exists() {
    let op = GeometryOp::NurbsCurve {
        control_points: vec![
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 1.0, 0.0],
        ],
        weights: vec![1.0, 1.0, 1.0, 1.0],
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        degree: 3,
    };
    match &op {
        GeometryOp::NurbsCurve {
            control_points,
            weights,
            knots,
            degree,
        } => {
            assert_eq!(control_points.len(), 4);
            assert_eq!(weights.len(), 4);
            assert_eq!(knots.len(), 8);
            assert_eq!(*degree, 3);
        }
        _ => panic!("expected NurbsCurve variant"),
    }
}

/// RED step-1 (task #4191): GeometryOp::NurbsSurface variant exists, kind_name
/// returns "NurbsSurface", and descriptor_for returns a row with
/// names=["nurbs_surface"] and operation=Some(Operation::SurfaceNurbs).
#[test]
fn geometry_op_nurbs_surface_variant_exists() {
    let op = GeometryOp::NurbsSurface {
        control_points: vec![
            vec![[0.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
            vec![[10.0, 0.0, 0.0], [10.0, 10.0, 5.0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        u_knots: vec![0.0, 0.0, 1.0, 1.0],
        v_knots: vec![0.0, 0.0, 1.0, 1.0],
        u_degree: 1,
        v_degree: 1,
    };
    match &op {
        GeometryOp::NurbsSurface {
            control_points,
            weights,
            u_knots,
            v_knots,
            u_degree,
            v_degree,
        } => {
            assert_eq!(control_points.len(), 2);
            assert_eq!(control_points[0].len(), 2);
            assert_eq!(weights.len(), 2);
            assert_eq!(weights[0].len(), 2);
            assert_eq!(u_knots.len(), 4);
            assert_eq!(v_knots.len(), 4);
            assert_eq!(*u_degree, 1);
            assert_eq!(*v_degree, 1);
        }
        _ => panic!("expected NurbsSurface variant"),
    }
    assert_eq!(op.kind_name(), "NurbsSurface");
    let desc = descriptor_for(GeometryOpDiscriminants::NurbsSurface)
        .expect("NurbsSurface must have a descriptor row");
    assert_eq!(desc.names, &["nurbs_surface"]);
    assert_eq!(desc.operation, Some(Operation::SurfaceNurbs));
}

/// RED step-1 (task 4999): `GeometryOp::Surface` variant exists, kind_name
/// returns "Surface", and descriptor_for returns a row with
/// names=["isosurface"], operation=Some(Operation::Surface), and
/// parent_role=ParentRole::SingleTarget (grid is the sole parent handle).
///
/// Op-graph shape / classifier wiring proof ONLY — no realization (PRD
/// docs/prds/v0_3/voxel-to-mesh-surfacing.md task α).
#[test]
fn geometry_op_surface_variant_exists() {
    let op = GeometryOp::Surface {
        grid: GeometryHandleId(1),
        iso_level: 0.0,
        adaptive: false,
    };
    let cloned = op.clone();
    let debug_str = format!("{:?}", op);
    assert!(debug_str.contains("Surface"));
    match &cloned {
        GeometryOp::Surface {
            grid,
            iso_level,
            adaptive,
        } => {
            assert_eq!(*grid, GeometryHandleId(1));
            assert_eq!(*iso_level, 0.0);
            assert!(!*adaptive);
        }
        _ => panic!("expected Surface variant"),
    }
    assert_eq!(op.kind_name(), "Surface");
    let desc = descriptor_for(GeometryOpDiscriminants::Surface)
        .expect("Surface must have a descriptor row");
    assert_eq!(desc.names, &["isosurface"]);
    assert_eq!(desc.operation, Some(Operation::Surface));
    assert_eq!(desc.parent_role, ParentRole::SingleTarget);
}

/// One sample op per [`GeometryOp`] variant, keyed by its kind token.
///
/// Parent fields use ids 1/2 and non-parent handle fields 2/3; edge, face and
/// open-face lists are empty.
fn one_op_per_variant() -> Vec<(&'static str, GeometryOp)> {
    vec![
        (
            "Box",
            GeometryOp::Box {
                size_x: metres(1.0),
                size_y: metres(1.0),
                size_z: metres(1.0),
            },
        ),
        (
            "Cylinder",
            GeometryOp::Cylinder {
                radius: Value::Real(1.0),
                height: Value::Real(1.0),
            },
        ),
        (
            "Sphere",
            GeometryOp::Sphere {
                radius: metres(1.0),
            },
        ),
        (
            "Tube",
            GeometryOp::Tube {
                outer_r: Value::Real(0.01),
                inner_r: Value::Real(0.005),
                height: Value::Real(0.02),
            },
        ),
        (
            "Cone",
            GeometryOp::Cone {
                bottom_radius: Value::Real(0.01),
                top_radius: Value::Real(0.005),
                height: Value::Real(0.02),
            },
        ),
        (
            "Wedge",
            GeometryOp::Wedge {
                width: Value::Real(0.02),
                depth: Value::Real(0.01),
                height: Value::Real(0.015),
                top_width: Value::Real(0.005),
            },
        ),
        (
            "Torus",
            GeometryOp::Torus {
                major_radius: Value::Real(0.02),
                minor_radius: Value::Real(0.005),
            },
        ),
        (
            "HalfSpace",
            GeometryOp::HalfSpace {
                px: Value::Real(0.0),
                py: Value::Real(0.0),
                pz: Value::Real(0.0),
                nx: Value::Real(0.0),
                ny: Value::Real(0.0),
                nz: Value::Real(1.0),
            },
        ),
        (
            "Union",
            GeometryOp::Union {
                left: GeometryHandleId(1),
                right: GeometryHandleId(2),
            },
        ),
        (
            "Difference",
            GeometryOp::Difference {
                left: GeometryHandleId(1),
                right: GeometryHandleId(2),
            },
        ),
        (
            "Intersection",
            GeometryOp::Intersection {
                left: GeometryHandleId(1),
                right: GeometryHandleId(2),
            },
        ),
        (
            "BatchDifference",
            GeometryOp::BatchDifference {
                operands: vec![GeometryHandleId(1), GeometryHandleId(2), GeometryHandleId(3)],
            },
        ),
        (
            "Fillet",
            GeometryOp::Fillet {
                target: GeometryHandleId(1),
                edges: vec![],
                radius: Value::Real(0.001),
            },
        ),
        (
            "Chamfer",
            GeometryOp::Chamfer {
                target: GeometryHandleId(1),
                edges: vec![],
                distance: Value::Real(0.001),
            },
        ),
        (
            "ChamferAsymmetric",
            GeometryOp::ChamferAsymmetric {
                target: GeometryHandleId(1),
                edges: vec![],
                d1: Value::Real(0.001),
                d2: Value::Real(0.002),
            },
        ),
        (
            "Translate",
            GeometryOp::Translate {
                target: GeometryHandleId(1),
                dx: 1.0,
                dy: 0.0,
                dz: 0.0,
            },
        ),
        (
            "Rotate",
            GeometryOp::Rotate {
                target: GeometryHandleId(1),
                axis: [0.0, 0.0, 1.0],
                angle_rad: 0.0,
            },
        ),
        (
            "Scale",
            GeometryOp::Scale {
                target: GeometryHandleId(1),
                factor: 2.0,
            },
        ),
        (
            "RotateAround",
            GeometryOp::RotateAround {
                target: GeometryHandleId(1),
                point: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                angle_rad: 0.0,
            },
        ),
        (
            "ApplyTransform",
            GeometryOp::ApplyTransform {
                target: GeometryHandleId(1),
                rotation: [1.0, 0.0, 0.0, 0.0],
                translation: [0.0, 0.0, 0.0],
            },
        ),
        (
            "AffineApply",
            GeometryOp::AffineApply {
                target: GeometryHandleId(1),
                linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                translation: [0.0, 0.0, 0.0],
            },
        ),
        (
            "ScaleNonUniform",
            GeometryOp::ScaleNonUniform {
                target: GeometryHandleId(1),
                sx: 2.0,
                sy: 1.0,
                sz: 0.5,
            },
        ),
        (
            "LinearPattern",
            GeometryOp::LinearPattern {
                target: GeometryHandleId(1),
                direction: [1.0, 0.0, 0.0],
                count: 3,
                spacing: Value::Real(0.01),
            },
        ),
        (
            "CircularPattern",
            GeometryOp::CircularPattern {
                target: GeometryHandleId(1),
                axis_origin: [0.0, 0.0, 0.0],
                axis_dir: [0.0, 0.0, 1.0],
                count: 4,
                angle: Value::Real(std::f64::consts::TAU),
            },
        ),
        (
            "Mirror",
            GeometryOp::Mirror {
                target: GeometryHandleId(1),
                plane_origin: [0.0, 0.0, 0.0],
                plane_normal: [1.0, 0.0, 0.0],
            },
        ),
        (
            "LinearPattern2D",
            GeometryOp::LinearPattern2D {
                target: GeometryHandleId(1),
                direction1: [1.0, 0.0, 0.0],
                count1: 2,
                spacing1: Value::Real(0.01),
                direction2: [0.0, 1.0, 0.0],
                count2: 2,
                spacing2: Value::Real(0.01),
            },
        ),
        (
            "ArbitraryPattern",
            GeometryOp::ArbitraryPattern {
                target: GeometryHandleId(1),
                transforms: vec![([1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0])],
            },
        ),
        (
            "Loft",
            GeometryOp::Loft {
                profiles: vec![GeometryHandleId(1), GeometryHandleId(2)],
            },
        ),
        (
            "Extrude",
            GeometryOp::Extrude {
                profile: GeometryHandleId(1),
                distance: Value::Real(0.01),
            },
        ),
        (
            "Revolve",
            GeometryOp::Revolve {
                profile: GeometryHandleId(1),
                axis_origin: [0.0, 0.0, 0.0],
                axis_dir: [0.0, 0.0, 1.0],
                angle_rad: std::f64::consts::TAU,
            },
        ),
        (
            "Sweep",
            GeometryOp::Sweep {
                profile: GeometryHandleId(1),
                path: GeometryHandleId(2),
            },
        ),
        (
            "Pipe",
            GeometryOp::Pipe {
                path: GeometryHandleId(2),
                radius: Value::Real(0.002),
            },
        ),
        (
            "ExtrudeSymmetric",
            GeometryOp::ExtrudeSymmetric {
                profile: GeometryHandleId(1),
                distance: Value::Real(0.01),
            },
        ),
        (
            "ExtrudeInfinite",
            GeometryOp::ExtrudeInfinite {
                profile: GeometryHandleId(1),
                axis: [0.0, 0.0, 1.0],
                both: false,
            },
        ),
        (
            "SweepGuided",
            GeometryOp::SweepGuided {
                profile: GeometryHandleId(1),
                path: GeometryHandleId(2),
                guide: GeometryHandleId(3),
            },
        ),
        (
            "LoftGuided",
            GeometryOp::LoftGuided {
                profiles: vec![GeometryHandleId(1), GeometryHandleId(2)],
                guides: vec![GeometryHandleId(3)],
            },
        ),
        (
            "LineSegment",
            GeometryOp::LineSegment {
                x1: 0.0,
                y1: 0.0,
                z1: 0.0,
                x2: 1.0,
                y2: 0.0,
                z2: 0.0,
            },
        ),
        (
            "Arc",
            GeometryOp::Arc {
                center: [0.0, 0.0, 0.0],
                radius: 1.0,
                start_angle: 0.0,
                end_angle: std::f64::consts::FRAC_PI_2,
                axis: [0.0, 0.0, 1.0],
            },
        ),
        (
            "Helix",
            GeometryOp::Helix {
                radius: 0.01,
                pitch: 0.002,
                height: 0.02,
            },
        ),
        (
            "InterpCurve",
            GeometryOp::InterpCurve {
                points: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
            },
        ),
        (
            "BezierCurve",
            GeometryOp::BezierCurve {
                control_points: vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [2.0, 0.0, 0.0]],
            },
        ),
        (
            "NurbsCurve",
            GeometryOp::NurbsCurve {
                control_points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                weights: vec![1.0, 1.0],
                knots: vec![0.0, 0.0, 1.0, 1.0],
                degree: 1,
            },
        ),
        (
            "Draft",
            GeometryOp::Draft {
                target: GeometryHandleId(1),
                faces: vec![],
                angle: Value::angle(0.1),
                plane_origin: [0.0, 0.0, 0.0],
                plane_normal: [0.0, 0.0, 1.0],
            },
        ),
        (
            "Thicken",
            GeometryOp::Thicken {
                target: GeometryHandleId(1),
                offset: Value::Real(0.001),
            },
        ),
        (
            "ThickenAsymmetric",
            GeometryOp::ThickenAsymmetric {
                target: GeometryHandleId(1),
                above: Value::Real(0.001),
                below: Value::Real(0.002),
            },
        ),
        (
            "OffsetCurve",
            GeometryOp::OffsetCurve {
                target: GeometryHandleId(1),
                distance: Value::Real(0.002),
                reference: None,
                direction: None,
            },
        ),
        (
            "ZoneSlab",
            GeometryOp::ZoneSlab {
                target: GeometryHandleId(1),
                width: Value::Real(0.002),
            },
        ),
        (
            "OffsetSolid",
            GeometryOp::OffsetSolid {
                target: GeometryHandleId(1),
                distance: Value::Real(0.002),
            },
        ),
        (
            "OffsetSurface",
            GeometryOp::OffsetSurface {
                target: GeometryHandleId(1),
                distance: Value::Real(0.002),
            },
        ),
        (
            "Shell",
            GeometryOp::Shell {
                target: GeometryHandleId(1),
                thickness: Value::Real(0.001),
                faces_to_remove: vec![0],
                open_face_handles: vec![],
            },
        ),
        // task-4160: 2-D profile face producers
        (
            "RectangleProfile",
            GeometryOp::RectangleProfile {
                width: Value::Real(0.02),
                height: Value::Real(0.01),
            },
        ),
        (
            "CircleProfile",
            GeometryOp::CircleProfile {
                radius: Value::Real(0.008),
            },
        ),
        (
            "PolygonProfile",
            GeometryOp::PolygonProfile {
                points: vec![[0.0, 0.0], [0.01, 0.0], [0.01, 0.01]],
            },
        ),
        (
            "EllipseProfile",
            GeometryOp::EllipseProfile {
                semi_major: Value::Real(0.010),
                semi_minor: Value::Real(0.005),
            },
        ),
        (
            "NurbsSurface",
            GeometryOp::NurbsSurface {
                control_points: vec![
                    vec![[0.0, 0.0, 0.0], [0.0, 0.01, 0.0]],
                    vec![[0.01, 0.0, 0.0], [0.01, 0.01, 0.005]],
                ],
                weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
                u_knots: vec![0.0, 0.0, 1.0, 1.0],
                v_knots: vec![0.0, 0.0, 1.0, 1.0],
                u_degree: 1,
                v_degree: 1,
            },
        ),
        (
            "Surface",
            GeometryOp::Surface {
                grid: GeometryHandleId(1),
                iso_level: 0.0,
                adaptive: false,
            },
        ),
        (
            "Split",
            GeometryOp::Split {
                target: GeometryHandleId(1),
                plane_origin: [0.0, 0.0, 0.0],
                plane_normal: [0.0, 0.0, 1.0],
            },
        ),
    ]
}

#[test]
fn geometry_op_kind_name_returns_stable_token_per_variant() {
    // Every GeometryOp variant must produce a stable token via kind_name().
    // Tokens are the variant names verbatim — any rename breaks this test
    // visibly (compile-time exhaustiveness + runtime string check).
    let cases: &[(&str, GeometryOp)] = &one_op_per_variant();
    // Derived count replaces the hand-maintained GEOMETRY_OP_VARIANT_COUNT
    // canary (retired in task #4670 step-5): GeometryOpDiscriminants::COUNT
    // is auto-updated by strum whenever a variant is added or removed.
    use strum::EnumCount;
    assert_eq!(
        cases.len(),
        GeometryOpDiscriminants::COUNT,
        "Update `cases` and GEOMETRY_OP_DESCRIPTORS when adding/removing GeometryOp variants",
    );
    for (expected, op) in cases {
        assert_eq!(
            op.kind_name(),
            *expected,
            "kind_name() mismatch for GeometryOp::{expected}"
        );
    }
}

/// The parent ids of each [`one_op_per_variant`] op, in field order.
///
/// Routes (sweep and pipe paths), guides and sub-handle selections (edges,
/// faces, the draft plane, the offset reference, open faces) are not parents.
const EXPECTED_PARENT_IDS: &[(&str, &[u64])] = &[
    ("Box", &[]),
    ("Cylinder", &[]),
    ("Sphere", &[]),
    ("Tube", &[]),
    ("Cone", &[]),
    ("Wedge", &[]),
    ("Torus", &[]),
    ("HalfSpace", &[]),
    ("Union", &[1, 2]),
    ("Difference", &[1, 2]),
    ("Intersection", &[1, 2]),
    ("BatchDifference", &[1, 2, 3]),
    ("Fillet", &[1]),
    ("Chamfer", &[1]),
    ("ChamferAsymmetric", &[1]),
    ("Translate", &[1]),
    ("Rotate", &[1]),
    ("Scale", &[1]),
    ("RotateAround", &[1]),
    ("ApplyTransform", &[1]),
    ("AffineApply", &[1]),
    ("ScaleNonUniform", &[1]),
    ("LinearPattern", &[1]),
    ("CircularPattern", &[1]),
    ("Mirror", &[1]),
    ("LinearPattern2D", &[1]),
    ("ArbitraryPattern", &[1]),
    ("Loft", &[1, 2]),
    ("Extrude", &[1]),
    ("Revolve", &[1]),
    ("Sweep", &[1]),
    ("Pipe", &[]),
    ("ExtrudeSymmetric", &[1]),
    ("ExtrudeInfinite", &[1]),
    ("SweepGuided", &[1]),
    ("LoftGuided", &[1, 2]),
    ("LineSegment", &[]),
    ("Arc", &[]),
    ("Helix", &[]),
    ("InterpCurve", &[]),
    ("BezierCurve", &[]),
    ("NurbsCurve", &[]),
    ("Draft", &[1]),
    ("Thicken", &[1]),
    ("ThickenAsymmetric", &[1]),
    ("OffsetCurve", &[1]),
    ("ZoneSlab", &[1]),
    ("OffsetSolid", &[1]),
    ("OffsetSurface", &[1]),
    ("Shell", &[1]),
    ("RectangleProfile", &[]),
    ("CircleProfile", &[]),
    ("PolygonProfile", &[]),
    ("EllipseProfile", &[]),
    ("NurbsSurface", &[]),
    ("Surface", &[1]),
    ("Split", &[1]),
];

fn expected_parent_ids(kind: &str) -> &'static [u64] {
    EXPECTED_PARENT_IDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, ids)| *ids)
        .unwrap_or_else(|| panic!("EXPECTED_PARENT_IDS has no row for {kind}"))
}

fn parent_ids(op: &GeometryOp) -> Vec<u64> {
    op.parents().into_iter().map(|h| h.0).collect()
}

fn with_parents_rewritten(mut op: GeometryOp) -> GeometryOp {
    for h in op.parents_mut() {
        *h = GeometryHandleId(h.0 + 1000);
    }
    op
}

#[test]
fn one_op_per_variant_drives_every_variant() {
    use strum::IntoEnumIterator;
    let driven: std::collections::HashSet<GeometryOpDiscriminants> = one_op_per_variant()
        .iter()
        .map(|(_, op)| GeometryOpDiscriminants::from(op))
        .collect();
    let all: std::collections::HashSet<GeometryOpDiscriminants> =
        GeometryOpDiscriminants::iter().collect();
    let missing: Vec<_> = all.difference(&driven).collect();
    assert!(
        missing.is_empty(),
        "one_op_per_variant has no op for {missing:?}"
    );
}

#[test]
fn expected_parent_ids_table_covers_every_variant() {
    use strum::EnumCount;
    assert_eq!(
        EXPECTED_PARENT_IDS.len(),
        GeometryOpDiscriminants::COUNT,
        "EXPECTED_PARENT_IDS needs one row per GeometryOp variant",
    );
    let kinds: std::collections::HashSet<&str> =
        EXPECTED_PARENT_IDS.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds.len(),
        EXPECTED_PARENT_IDS.len(),
        "EXPECTED_PARENT_IDS kinds must be unique",
    );
    for (kind, _) in one_op_per_variant() {
        assert!(
            kinds.contains(kind),
            "EXPECTED_PARENT_IDS has no row for {kind}"
        );
    }
}

#[test]
fn parents_returns_each_variants_parent_fields() {
    for (kind, op) in one_op_per_variant() {
        assert_eq!(
            parent_ids(&op),
            expected_parent_ids(kind),
            "parents() of GeometryOp::{kind}"
        );
    }
}

#[test]
fn parents_mut_rewrites_each_variants_parent_fields() {
    for (kind, op) in one_op_per_variant() {
        let rewritten = with_parents_rewritten(op.clone());
        let expected: Vec<u64> = expected_parent_ids(kind)
            .iter()
            .map(|id| id + 1000)
            .collect();
        assert_eq!(
            parent_ids(&rewritten),
            expected,
            "parents() of GeometryOp::{kind} after parents_mut()"
        );
        assert_eq!(
            rewritten.parent_role(),
            op.parent_role(),
            "parent_role() of GeometryOp::{kind} after parents_mut()"
        );
    }
}

#[test]
fn parents_mut_leaves_non_parent_handles_untouched() {
    let h = GeometryHandleId;
    let rewritten_target = h(1001);

    let edge_selecting_ops = [
        GeometryOp::Fillet {
            target: h(1),
            edges: vec![h(10), h(11)],
            radius: Value::Real(0.001),
        },
        GeometryOp::Chamfer {
            target: h(1),
            edges: vec![h(10), h(11)],
            distance: Value::Real(0.001),
        },
        GeometryOp::ChamferAsymmetric {
            target: h(1),
            edges: vec![h(10), h(11)],
            d1: Value::Real(0.001),
            d2: Value::Real(0.002),
        },
    ];
    for op in edge_selecting_ops {
        match with_parents_rewritten(op) {
            GeometryOp::Fillet { target, edges, .. }
            | GeometryOp::Chamfer { target, edges, .. }
            | GeometryOp::ChamferAsymmetric { target, edges, .. } => {
                assert_eq!(target, rewritten_target);
                assert_eq!(edges, vec![h(10), h(11)]);
            }
            other => panic!("unexpected GeometryOp::{}", other.kind_name()),
        }
    }

    let GeometryOp::Draft {
        target,
        faces,
        plane_origin,
        plane_normal,
        ..
    } = with_parents_rewritten(GeometryOp::Draft {
        target: h(1),
        faces: vec![h(10)],
        angle: Value::angle(0.1),
        plane_origin: [0.0, 0.0, -0.01],
        plane_normal: [0.0, 0.0, 1.0],
    })
    else {
        panic!("expected Draft");
    };
    assert_eq!(
        (target, faces, plane_origin, plane_normal),
        (
            rewritten_target,
            vec![h(10)],
            [0.0, 0.0, -0.01],
            [0.0, 0.0, 1.0]
        )
    );

    let GeometryOp::OffsetCurve {
        target, reference, ..
    } = with_parents_rewritten(GeometryOp::OffsetCurve {
        target: h(1),
        distance: Value::Real(0.002),
        reference: Some(h(10)),
        direction: None,
    })
    else {
        panic!("expected OffsetCurve");
    };
    assert_eq!((target, reference), (rewritten_target, Some(h(10))));

    let GeometryOp::Shell {
        target,
        open_face_handles,
        ..
    } = with_parents_rewritten(GeometryOp::Shell {
        target: h(1),
        thickness: Value::Real(0.001),
        faces_to_remove: vec![],
        open_face_handles: vec![h(10)],
    })
    else {
        panic!("expected Shell");
    };
    assert_eq!((target, open_face_handles), (rewritten_target, vec![h(10)]));

    let GeometryOp::Sweep { profile, path } = with_parents_rewritten(GeometryOp::Sweep {
        profile: h(1),
        path: h(10),
    }) else {
        panic!("expected Sweep");
    };
    assert_eq!((profile, path), (rewritten_target, h(10)));

    let GeometryOp::SweepGuided {
        profile,
        path,
        guide,
    } = with_parents_rewritten(GeometryOp::SweepGuided {
        profile: h(1),
        path: h(10),
        guide: h(11),
    })
    else {
        panic!("expected SweepGuided");
    };
    assert_eq!((profile, path, guide), (rewritten_target, h(10), h(11)));

    let GeometryOp::LoftGuided { profiles, guides } =
        with_parents_rewritten(GeometryOp::LoftGuided {
            profiles: vec![h(1), h(2)],
            guides: vec![h(10)],
        })
    else {
        panic!("expected LoftGuided");
    };
    assert_eq!((profiles, guides), (vec![h(1001), h(1002)], vec![h(10)]));

    let GeometryOp::Pipe { path, .. } = with_parents_rewritten(GeometryOp::Pipe {
        path: h(10),
        radius: Value::Real(0.002),
    }) else {
        panic!("expected Pipe");
    };
    assert_eq!(path, h(10), "Pipe has no parents; its path is a route");
}

#[test]
fn descriptor_parent_role_column_matches_derived_parent_role() {
    for (kind, op) in one_op_per_variant() {
        let column = descriptor_for(GeometryOpDiscriminants::from(&op))
            .unwrap_or_else(|| panic!("no descriptor row for GeometryOp::{kind}"))
            .parent_role;
        let derived = op.parent_role();
        assert_eq!(
            column, derived,
            "GeometryOp::{kind}: descriptor parent_role {column:?} != parent_role() {derived:?}"
        );
    }
}

/// RED step-1 (task 4168): `GeometryOp::ArbitraryPattern.transforms` must widen
/// from `Vec<[f64; 3]>` (translation-only) to `Vec<([f64; 4], [f64; 3])>` — a
/// per-instance (scalar-first quaternion `[qw,qx,qy,qz]`, SI-metre translation)
/// pair — mirroring `ApplyTransform{rotation,translation}` so the kernel can
/// eventually apply a full rigid transform per pattern instance instead of a
/// translation-only offset. Translation-only instances carry the identity
/// quaternion `[1.0, 0.0, 0.0, 0.0]`.
///
/// References the not-yet-widened field shape — compile-fails RED until
/// step-2 widens `ArbitraryPattern::transforms` to `Vec<([f64; 4], [f64; 3])>`
/// and migrates all constructors/matchers across crates (behavior-preserving,
/// identity quats only; rotation is not honored anywhere until step-4).
#[test]
fn arbitrary_pattern_transforms_field_is_per_instance_rotation_and_translation() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let op = GeometryOp::ArbitraryPattern {
        target: GeometryHandleId(1),
        transforms: vec![
            // Translation-only instance: identity quaternion (back-compat shape).
            ([1.0, 0.0, 0.0, 0.0], [0.02, 0.0, 0.0]),
            // Rotated instance: Y-90 quaternion (scalar-first [qw,qx,qy,qz]).
            ([s, 0.0, s, 0.0], [0.0, 0.0, 0.0]),
        ],
    };
    match &op {
        GeometryOp::ArbitraryPattern { transforms, .. } => {
            assert_eq!(transforms.len(), 2);
            // Instance 0: identity rotation, 20mm-in-SI-metres translation.
            assert_eq!(transforms[0].0, [1.0, 0.0, 0.0, 0.0]);
            assert_eq!(transforms[0].1, [0.02, 0.0, 0.0]);
            // Instance 1: Y-90 rotation quat reads back (scalar-first: qw first).
            assert!(
                (transforms[1].0[0] - s).abs() < 1e-6,
                "expected qw ~0.7071, got {}",
                transforms[1].0[0]
            );
            assert!(
                (transforms[1].0[2] - s).abs() < 1e-6,
                "expected qy ~0.7071, got {}",
                transforms[1].0[2]
            );
            assert_eq!(transforms[1].1, [0.0, 0.0, 0.0]);
        }
        other => panic!("expected ArbitraryPattern, got {other:?}"),
    }

    // Metadata token/discriminant is unchanged — still ONE pattern op.
    assert_eq!(op.kind_name(), "ArbitraryPattern");
}

/// RED step-1 (task 4190): GeometryOp::Split.kind_name() must return "Split".
///
/// References the not-yet-existing variant — compile-fails RED until step-2
/// adds `GeometryOp::Split { target, plane_origin, plane_normal }` and the
/// "Split" arm in `kind_name()`.
#[test]
fn geometry_op_split_kind_name_is_split() {
    let op = GeometryOp::Split {
        target: GeometryHandleId(1),
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    };
    assert_eq!(
        op.kind_name(),
        "Split",
        "GeometryOp::Split must return \"Split\" from kind_name()"
    );
}

/// RED step-5 (task 4193): `GeometryOp::OffsetCurve` must be constructible in
/// all three overload shapes (2-D, +reference Surface, +direction Vector3) and
/// `kind_name()` must return the stable token "OffsetCurve". Also pins that the
/// `Operation::ModifyOffsetCurve` capability-taxonomy variant exists.
///
/// References the not-yet-existing variant/Operation — compile-fails RED until
/// step-6 adds `GeometryOp::OffsetCurve { target, distance, reference, direction }`,
/// its "OffsetCurve" arm in `kind_name()`, and `Operation::ModifyOffsetCurve`.
#[test]
fn offset_curve_variant_constructs_and_kind_name_is_offset_curve() {
    // Overload 1 — planar 2-D offset (no reference, no direction).
    let plain = GeometryOp::OffsetCurve {
        target: GeometryHandleId(1),
        distance: Value::Real(0.002),
        reference: None,
        direction: None,
    };
    // Overload 2 — offset on a reference Surface (a faces() sub-handle).
    let on_surface = GeometryOp::OffsetCurve {
        target: GeometryHandleId(1),
        distance: Value::Real(0.002),
        reference: Some(GeometryHandleId(2)),
        direction: None,
    };
    // Overload 3 — offset in a given direction Vector3.
    let directional = GeometryOp::OffsetCurve {
        target: GeometryHandleId(1),
        distance: Value::Real(0.002),
        reference: None,
        direction: Some([0.0, 0.0, 1.0]),
    };
    for op in [&plain, &on_surface, &directional] {
        assert_eq!(
            op.kind_name(),
            "OffsetCurve",
            "GeometryOp::OffsetCurve must return \"OffsetCurve\" from kind_name()"
        );
    }

    // The capability-taxonomy Operation variant must exist for this op.
    let _op: Operation = Operation::ModifyOffsetCurve;
}

/// Standalone pin for GeometryOp::Wedge.kind_name() == "Wedge".
/// RED until step-4 adds GeometryOp::Wedge.
#[test]
fn geometry_op_wedge_kind_name_is_wedge() {
    let op = GeometryOp::Wedge {
        width: Value::Real(0.020),
        depth: Value::Real(0.010),
        height: Value::Real(0.015),
        top_width: Value::Real(0.005),
    };
    assert_eq!(op.kind_name(), "Wedge");
}

/// `GeometryOp::Fillet` records a curated `edges` selection alongside
/// `target`/`radius`. A non-empty list names the specific edges to round;
/// an empty list is the all-edges back-compat path (legacy 2-arg fillet).
#[test]
fn fillet_records_curated_edges_selection() {
    // Curated selection: four named edges.
    let curated = GeometryOp::Fillet {
        target: GeometryHandleId(1),
        edges: vec![
            GeometryHandleId(2),
            GeometryHandleId(3),
            GeometryHandleId(4),
            GeometryHandleId(5),
        ],
        radius: Value::Real(0.002),
    };
    match curated {
        GeometryOp::Fillet { edges, .. } => {
            assert_eq!(edges.len(), 4, "curated fillet must record all 4 edges");
        }
        _ => panic!("expected GeometryOp::Fillet"),
    }

    // Back-compat: empty edges = all-edges fillet.
    let all_edges = GeometryOp::Fillet {
        target: GeometryHandleId(1),
        edges: vec![],
        radius: Value::Real(0.002),
    };
    match all_edges {
        GeometryOp::Fillet { edges, .. } => {
            assert!(
                edges.is_empty(),
                "2-arg back-compat fillet must record an empty edge selection"
            );
        }
        _ => panic!("expected GeometryOp::Fillet"),
    }
}

/// `GeometryOp::Chamfer` records a curated `edges` selection alongside
/// `target`/`distance`. A non-empty list names the specific edges to chamfer;
/// an empty list is the all-edges back-compat path (legacy 2-arg chamfer).
/// β parallel of `fillet_records_curated_edges_selection` (task 4185).
#[test]
fn chamfer_records_curated_edges_selection() {
    // Curated selection: four named edges.
    let curated = GeometryOp::Chamfer {
        target: GeometryHandleId(1),
        edges: vec![
            GeometryHandleId(2),
            GeometryHandleId(3),
            GeometryHandleId(4),
            GeometryHandleId(5),
        ],
        distance: Value::Real(0.002),
    };
    match curated {
        GeometryOp::Chamfer { edges, .. } => {
            assert_eq!(edges.len(), 4, "curated chamfer must record all 4 edges");
        }
        _ => panic!("expected GeometryOp::Chamfer"),
    }

    // Back-compat: empty edges = all-edges chamfer.
    let all_edges = GeometryOp::Chamfer {
        target: GeometryHandleId(1),
        edges: vec![],
        distance: Value::Real(0.002),
    };
    match all_edges {
        GeometryOp::Chamfer { edges, .. } => {
            assert!(
                edges.is_empty(),
                "2-arg back-compat chamfer must record an empty edge selection"
            );
        }
        _ => panic!("expected GeometryOp::Chamfer"),
    }
}

/// `GeometryOp::ChamferAsymmetric` records all four fields: `target`, a
/// curated `edges` selection, and the two distinct setbacks `d1`/`d2`. The
/// asymmetric op always carries an explicit edge selection at the .ri
/// surface; an empty list is the all-edges back-compat path (direct-IR
/// only). β (task 4185).
#[test]
fn chamfer_asymmetric_records_fields() {
    let op = GeometryOp::ChamferAsymmetric {
        target: GeometryHandleId(1),
        edges: vec![
            GeometryHandleId(2),
            GeometryHandleId(3),
            GeometryHandleId(4),
            GeometryHandleId(5),
        ],
        d1: Value::Real(0.001),
        d2: Value::Real(0.002),
    };
    match op {
        GeometryOp::ChamferAsymmetric {
            target,
            edges,
            d1,
            d2,
        } => {
            assert_eq!(target, GeometryHandleId(1), "target must round-trip");
            assert_eq!(edges.len(), 4, "asymmetric chamfer must record all 4 edges");
            assert_eq!(d1, Value::Real(0.001), "d1 setback must round-trip");
            assert_eq!(d2, Value::Real(0.002), "d2 setback must round-trip");
        }
        _ => panic!("expected GeometryOp::ChamferAsymmetric"),
    }
}

/// `GeometryOp::ThickenAsymmetric` records all three fields: `target` and
/// the two distinct setbacks `above`/`below`. κ (task 4194).
#[test]
fn thicken_asymmetric_records_fields() {
    let op = GeometryOp::ThickenAsymmetric {
        target: GeometryHandleId(1),
        above: Value::Real(0.001),
        below: Value::Real(0.002),
    };
    assert_eq!(
        op.kind_name(),
        "ThickenAsymmetric",
        "kind_name() must return the stable token \"ThickenAsymmetric\""
    );
    match op {
        GeometryOp::ThickenAsymmetric {
            target,
            above,
            below,
        } => {
            assert_eq!(target, GeometryHandleId(1), "target must round-trip");
            assert_eq!(above, Value::Real(0.001), "above setback must round-trip");
            assert_eq!(below, Value::Real(0.002), "below setback must round-trip");
        }
        _ => panic!("expected GeometryOp::ThickenAsymmetric"),
    }
}

/// δ / contract: `GeometryOp::Draft` records a curated `faces` selection
/// alongside `target`/`angle`/the neutral plane. A non-empty list names the specific
/// faces to draft; an empty list is the all-draftable back-compat path
/// (legacy 3-arg `draft(solid, angle, plane)`).
///
/// RED until step-2 adds the `faces` field.
#[test]
fn draft_records_curated_faces_selection() {
    // Curated selection: one named face.
    let curated = GeometryOp::Draft {
        target: GeometryHandleId(1),
        faces: vec![GeometryHandleId(2)],
        angle: Value::angle(0.05),
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    };
    match curated {
        GeometryOp::Draft { faces, .. } => {
            assert_eq!(
                faces.len(),
                1,
                "curated draft must record the 1 curated face"
            );
        }
        _ => panic!("expected GeometryOp::Draft"),
    }

    // Back-compat: empty faces = all-draftable.
    let all_faces = GeometryOp::Draft {
        target: GeometryHandleId(1),
        faces: vec![],
        angle: Value::angle(0.05),
        plane_origin: [0.0, 0.0, 0.0],
        plane_normal: [0.0, 0.0, 1.0],
    };
    match all_faces {
        GeometryOp::Draft { faces, .. } => {
            assert!(
                faces.is_empty(),
                "3-arg back-compat draft must record an empty face selection"
            );
        }
        _ => panic!("expected GeometryOp::Draft"),
    }
}

/// RED step-3 (task 4670): GEOMETRY_OP_DESCRIPTORS completeness + spot-checks.
///
/// (a) For every GeometryOpDiscriminants::iter() discriminant d, exactly one
///     row must exist in GEOMETRY_OP_DESCRIPTORS (catches missing AND duplicate
///     rows — RED if a variant is added without a row).
/// (b) GEOMETRY_OP_DESCRIPTORS.len() == GeometryOpDiscriminants::COUNT.
/// (c) Spot-checks representative rows via descriptor_for, one per ParentRole
///     class.
///
/// RED until step-4 defines ParentRole, OpDescriptor, GEOMETRY_OP_DESCRIPTORS,
/// and descriptor_for.
#[test]
fn geometry_op_descriptors_table_is_complete() {
    use strum::{EnumCount, IntoEnumIterator};

    // (a) Exactly one row per discriminant.
    for d in GeometryOpDiscriminants::iter() {
        let count = GEOMETRY_OP_DESCRIPTORS.iter().filter(|r| r.disc == d).count();
        assert_eq!(
            count,
            1,
            "GEOMETRY_OP_DESCRIPTORS must have exactly 1 row for {:?}, found {}",
            d,
            count
        );
    }

    // (b) Total length matches COUNT.
    assert_eq!(
        GEOMETRY_OP_DESCRIPTORS.len(),
        GeometryOpDiscriminants::COUNT,
        "GEOMETRY_OP_DESCRIPTORS.len() must equal GeometryOpDiscriminants::COUNT"
    );

    // (c) Spot-check one row per ParentRole class.
    let box_desc = descriptor_for(GeometryOpDiscriminants::Box).expect("Box must have a descriptor");
    assert_eq!(box_desc.operation, Some(Operation::PrimitiveBox));
    assert_eq!(box_desc.parent_role, ParentRole::None);
    assert_eq!(box_desc.kind_token, "Box");

    let union_desc = descriptor_for(GeometryOpDiscriminants::Union).expect("Union must have a descriptor");
    assert_eq!(union_desc.operation, Some(Operation::BooleanUnion));
    assert_eq!(union_desc.parent_role, ParentRole::Pair);
    assert_eq!(union_desc.kind_token, "Union");

    let fillet_desc = descriptor_for(GeometryOpDiscriminants::Fillet).expect("Fillet must have a descriptor");
    assert_eq!(fillet_desc.operation, Some(Operation::ModifyFillet));
    assert_eq!(fillet_desc.parent_role, ParentRole::SingleTarget);
    assert_eq!(fillet_desc.kind_token, "Fillet");

    let extrude_desc = descriptor_for(GeometryOpDiscriminants::Extrude).expect("Extrude must have a descriptor");
    assert_eq!(extrude_desc.operation, Some(Operation::SweepExtrude));
    assert_eq!(extrude_desc.parent_role, ParentRole::SingleProfile);
    assert_eq!(extrude_desc.kind_token, "Extrude");

    let loft_desc = descriptor_for(GeometryOpDiscriminants::Loft).expect("Loft must have a descriptor");
    assert_eq!(loft_desc.operation, Some(Operation::SweepLoft));
    assert_eq!(loft_desc.parent_role, ParentRole::VariadicProfiles);
    assert_eq!(loft_desc.kind_token, "Loft");

    let split_desc = descriptor_for(GeometryOpDiscriminants::Split).expect("Split must have a descriptor");
    assert_eq!(split_desc.operation, None);
    assert_eq!(split_desc.parent_role, ParentRole::TopologySelector);
    assert_eq!(split_desc.kind_token, "Split");
}

/// RED step-1 (task 4670): GeometryOpDiscriminants enum must be iterable
/// and its count must equal its COUNT constant. Spot-checks that iter()
/// yields discriminants for Box, Split, and EllipseProfile variants.
///
/// RED until step-2 adds strum::EnumDiscriminants to GeometryOp's derive
/// and the #[strum_discriminants(...)] attribute above pub enum GeometryOp.
#[test]
fn geometry_op_discriminants_enumerate_all_variants() {
    use strum::{EnumCount, IntoEnumIterator};
    assert_eq!(
        GeometryOpDiscriminants::iter().count(),
        GeometryOpDiscriminants::COUNT,
        "GeometryOpDiscriminants::iter() count must match COUNT"
    );
    assert!(
        GeometryOpDiscriminants::iter().any(|d| d == GeometryOpDiscriminants::Box),
        "iter() must yield GeometryOpDiscriminants::Box"
    );
    assert!(
        GeometryOpDiscriminants::iter().any(|d| d == GeometryOpDiscriminants::Split),
        "iter() must yield GeometryOpDiscriminants::Split"
    );
    assert!(
        GeometryOpDiscriminants::iter()
            .any(|d| d == GeometryOpDiscriminants::EllipseProfile),
        "iter() must yield GeometryOpDiscriminants::EllipseProfile"
    );
}

/// Task 5317 step-1: `BatchDifference` is the batch form of boolean
/// difference — `operands[0]` minus every later operand. It shares the
/// `BooleanDifference` classifier, names its operands through the
/// `VariadicOperands` parent role, and has no surface function name (it is
/// a compiler peephole product).
#[test]
fn batch_difference_descriptor_row_shares_the_difference_classifier() {
    let desc = descriptor_for(GeometryOpDiscriminants::BatchDifference)
        .expect("BatchDifference must have a descriptor");
    assert_eq!(desc.operation, Some(Operation::BooleanDifference));
    assert_eq!(desc.parent_role, ParentRole::VariadicOperands);
    assert_eq!(desc.kind_token, "BatchDifference");
    assert!(
        desc.names.is_empty(),
        "BatchDifference has no surface fn name, got {:?}",
        desc.names
    );
}

/// The `len >= 2` operand invariant (a base and at least one tool), enforced
/// at construction by `GeometryOp::batch_difference` and at use by
/// `split_batch_difference_operands` from one definition.
#[test]
fn batch_difference_requires_a_base_and_at_least_one_tool() {
    let h = GeometryHandleId;
    let assert_invariant_error = |err: GeometryError, ctx: &str| match err {
        GeometryError::OperationFailed(msg) => {
            assert!(
                msg.contains("a base and at least one tool"),
                "{ctx}: message must name the invariant, got {msg:?}"
            );
            assert!(
                msg.contains("got 1 operand"),
                "{ctx}: message must name the operand count, got {msg:?}"
            );
        }
        other => panic!("{ctx}: expected OperationFailed, got {other:?}"),
    };

    let empty_tools = GeometryOp::batch_difference(h(1), vec![])
        .expect_err("a base with no tools is not a batch difference");
    assert_invariant_error(empty_tools, "batch_difference(h(1), [])");

    let one_tool = GeometryOp::batch_difference(h(1), vec![h(2)])
        .expect("a base and one tool is a valid batch difference");
    let GeometryOp::BatchDifference { operands } = one_tool else {
        panic!("batch_difference must build a BatchDifference");
    };
    assert_eq!(operands, vec![h(1), h(2)]);

    let lone = split_batch_difference_operands(&[h(1)])
        .expect_err("a lone operand has no tool to subtract");
    assert_invariant_error(lone, "split_batch_difference_operands([h(1)])");

    let operands = [h(1), h(2), h(3)];
    let (base, tools) = split_batch_difference_operands(&operands)
        .expect("three operands split into a base and two tools");
    assert_eq!(base, h(1));
    assert_eq!(tools, &[h(2), h(3)]);
}
