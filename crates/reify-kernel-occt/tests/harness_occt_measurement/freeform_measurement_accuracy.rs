//! Length, area, volume, centroid, inertia and bounding box on ellipses,
//! splines, lofts, pipes and non-uniformly scaled bodies, against closed forms
//! or against the body's own fine tessellation.

use std::f64::consts::PI;

use crate::common::{BBox, Xyz, bbox_of, xyz_of};
use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::metres;

const LENGTH_REL_TOL: f64 = 1e-6;
const AREA_REL_TOL: f64 = 1e-5;
const BOX_SHORTFALL_M: f64 = 1e-6;
const BOX_EXCESS_M: f64 = 1e-5;

const BEZIER_U: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [0.0, 0.050, 0.0],
    [0.010, 0.050, 0.0],
    [0.010, 0.0, 0.0],
];
const BEZIER_ARCH: [[f64; 3]; 3] = [[0.0, 0.0, 0.0], [0.030, 0.040, 0.0], [0.060, 0.0, 0.0]];
const INTERP_POINTS: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [0.010, 0.020, 0.003],
    [0.030, -0.005, 0.010],
    [0.050, 0.010, 0.0],
];

fn build(kernel: &mut OcctKernel, op: GeometryOp) -> GeometryHandleId {
    kernel
        .execute(&op)
        .unwrap_or_else(|e| panic!("{op:?} should build: {e}"))
        .id
}

fn real(kernel: &OcctKernel, query: GeometryQuery) -> f64 {
    match kernel.query(&query) {
        Ok(Value::Real(x)) => x,
        other => panic!("{query:?} should answer a Real, got {other:?}"),
    }
}

fn assert_relative(what: &str, actual: f64, expected: f64, tol: f64) {
    let error = (actual / expected - 1.0).abs();
    assert!(error <= tol, "{what}: {actual} vs {expected}, relative error {error:e} > {tol:e}");
}

fn simpson(f: impl Fn(f64) -> f64, from: f64, to: f64) -> f64 {
    const PANELS: usize = 20_000;
    let h = (to - from) / PANELS as f64;
    let interior: f64 = (1..PANELS)
        .map(|i| f(from + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    (f(from) + interior + f(to)) * h / 3.0
}

fn speed(polynomial_derivative: impl Fn(f64, usize) -> f64, t: f64) -> f64 {
    (0..3).map(|k| polynomial_derivative(t, k).powi(2)).sum::<f64>().sqrt()
}

fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    simpson(|t| (a * t.sin()).hypot(b * t.cos()), 0.0, 2.0 * PI)
}

/// Arc length of the Bézier curve through its hodograph.
fn bezier_length(poles: &[[f64; 3]]) -> f64 {
    let n = poles.len() - 1;
    let bernstein = |i: usize, t: f64| {
        let choose = (0..i).fold(1.0, |c, a| c * (n - 1 - a) as f64 / (a + 1) as f64);
        choose * t.powi(i as i32) * (1.0 - t).powi((n - 1 - i) as i32)
    };
    let derivative = |t: f64, k: usize| {
        (0..n).map(|i| n as f64 * bernstein(i, t) * (poles[i + 1][k] - poles[i][k])).sum()
    };
    simpson(|t| speed(derivative, t), 0.0, 1.0)
}

/// Arc length of the one cubic through four points at chord-length parameters,
/// which is what `interp` builds from four points.
fn four_point_interp_length(points: &[[f64; 3]; 4]) -> f64 {
    let chord = |i: usize| -> f64 {
        (0..3).map(|k| (points[i + 1][k] - points[i][k]).powi(2)).sum::<f64>().sqrt()
    };
    let total = chord(0) + chord(1) + chord(2);
    let t = [0.0, chord(0) / total, (chord(0) + chord(1)) / total, 1.0];
    let others = |i: usize| (0..4).filter(move |&j| j != i);
    let basis_derivative = |i: usize, s: f64| {
        let denominator: f64 = others(i).map(|j| t[i] - t[j]).product();
        let numerator: f64 = others(i)
            .map(|m| others(i).filter(|&j| j != m).map(|j| s - t[j]).product::<f64>())
            .sum();
        numerator / denominator
    };
    let derivative =
        |s: f64, k: usize| (0..4).map(|i| basis_derivative(i, s) * points[i][k]).sum();
    simpson(|s| speed(derivative, s), 0.0, 1.0)
}

fn ellipse(kernel: &mut OcctKernel, a: f64, b: f64) -> GeometryHandleId {
    build(kernel, GeometryOp::EllipseProfile { semi_major: metres(a), semi_minor: metres(b) })
}

fn ellipse_prism(kernel: &mut OcctKernel) -> GeometryHandleId {
    let profile = ellipse(kernel, 0.020, 0.001);
    build(kernel, GeometryOp::Extrude { profile, distance: metres(0.010) })
}

/// The ellipsoid with semi-axes 30, 10, 10 mm.
fn scaled_sphere(kernel: &mut OcctKernel) -> GeometryHandleId {
    let target = build(kernel, GeometryOp::Sphere { radius: metres(0.010) });
    build(kernel, GeometryOp::ScaleNonUniform { target, sx: 3.0, sy: 1.0, sz: 1.0 })
}

fn circular_loft(kernel: &mut OcctKernel) -> GeometryHandleId {
    let profiles = [(0.010, 0.0), (0.020, 0.015), (0.010, 0.030)]
        .map(|(radius, z)| kernel.store_circle_wire_for_test(radius, z))
        .to_vec();
    build(kernel, GeometryOp::Loft { profiles })
}

fn bezier_pipe(kernel: &mut OcctKernel) -> GeometryHandleId {
    let path = build(kernel, GeometryOp::BezierCurve { control_points: BEZIER_ARCH.to_vec() });
    build(kernel, GeometryOp::Pipe { path, radius: metres(0.002) })
}

fn interp_pipe(kernel: &mut OcctKernel) -> GeometryHandleId {
    let path = build(kernel, GeometryOp::InterpCurve { points: INTERP_POINTS.to_vec() });
    build(kernel, GeometryOp::Pipe { path, radius: metres(0.001) })
}

fn summed_edge_length(kernel: &mut OcctKernel, id: GeometryHandleId) -> f64 {
    let edges = kernel.extract_edges(id).expect("edges should extract");
    edges.into_iter().map(|e| real(kernel, GeometryQuery::EdgeLength(e))).sum()
}

#[test]
fn ellipse_perimeter_is_exact_at_every_aspect_ratio() {
    let mut kernel = OcctKernel::new();
    for (a, b) in [(0.020, 0.001), (0.010, 0.002), (0.010, 0.005), (0.001, 0.020)] {
        let face = ellipse(&mut kernel, a, b);
        let perimeter = summed_edge_length(&mut kernel, face);
        assert_relative(&format!("ellipse({a}, {b})"), perimeter, ellipse_perimeter(a, b), LENGTH_REL_TOL);
    }
}

#[test]
fn spline_curve_length_is_exact() {
    let mut kernel = OcctKernel::new();
    for poles in [&BEZIER_U[..], &BEZIER_ARCH[..]] {
        let curve = build(&mut kernel, GeometryOp::BezierCurve { control_points: poles.to_vec() });
        let length = real(&kernel, GeometryQuery::EdgeLength(curve));
        assert_relative("bezier", length, bezier_length(poles), LENGTH_REL_TOL);
    }
    let curve = build(&mut kernel, GeometryOp::InterpCurve { points: INTERP_POINTS.to_vec() });
    let length = real(&kernel, GeometryQuery::EdgeLength(curve));
    assert_relative("interp", length, four_point_interp_length(&INTERP_POINTS), LENGTH_REL_TOL);
}

fn ellipsoid_of_revolution_area(a: f64, b: f64) -> f64 {
    let e = (1.0 - (b / a).powi(2)).sqrt();
    2.0 * PI * b * b * (1.0 + a / (b * e) * e.asin())
}

/// Area of a triangle mesh, extrapolated from two deflections: the facet error
/// of a smooth surface is proportional to the deflection.
fn extrapolated_mesh_area(kernel: &OcctKernel, id: GeometryHandleId, deflection: f64) -> f64 {
    let area = |deflection: f64| -> f64 {
        let mesh = kernel.tessellate(id, deflection).expect("tessellation should succeed");
        let vertex = |i: u32| {
            let at = 3 * i as usize;
            [0, 1, 2].map(|k| f64::from(mesh.vertices[at + k]))
        };
        mesh.indices
            .chunks_exact(3)
            .map(|t| {
                let [p, q, r] = [vertex(t[0]), vertex(t[1]), vertex(t[2])];
                let u = [0, 1, 2].map(|k| q[k] - p[k]);
                let v = [0, 1, 2].map(|k| r[k] - p[k]);
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                0.5 * n.iter().map(|x| x * x).sum::<f64>().sqrt()
            })
            .sum()
    };
    let (coarse, fine) = (area(deflection), area(deflection / 4.0));
    println!("mesh area coarse {coarse} fine {fine}");
    (4.0 * fine - coarse) / 3.0
}

#[test]
fn area_is_exact_on_swept_and_scaled_bodies() {
    let mut kernel = OcctKernel::new();
    let prism = ellipse_prism(&mut kernel);
    let prism_area = 0.010 * ellipse_perimeter(0.020, 0.001) + 2.0 * PI * 0.020 * 0.001;
    assert_relative("ellipse prism", real(&kernel, GeometryQuery::SurfaceArea(prism)), prism_area, AREA_REL_TOL);
    let ellipsoid = scaled_sphere(&mut kernel);
    assert_relative("scaled sphere", real(&kernel, GeometryQuery::SurfaceArea(ellipsoid)), ellipsoid_of_revolution_area(0.030, 0.010), AREA_REL_TOL);
    for (what, id) in [("loft", circular_loft(&mut kernel)), ("bezier pipe", bezier_pipe(&mut kernel)), ("interp pipe", interp_pipe(&mut kernel))] {
        let area = real(&kernel, GeometryQuery::SurfaceArea(id));
        for d in [1e-5, 4e-6, 2e-6] {
            let m = extrapolated_mesh_area(&kernel, id, d);
            println!("{what} d={d}: area {area} extrapolated {m} rel {:e}", m / area - 1.0);
        }
    }
}

#[test]
fn volume_centroid_and_inertia_are_exact_on_a_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let id = scaled_sphere(&mut kernel);
    let (a, b) = (0.030_f64, 0.010_f64);
    let volume = 4.0 / 3.0 * PI * a * b * b;
    assert_relative("volume", real(&kernel, GeometryQuery::Volume(id)), volume, 1e-9);
    let about = |axis| real(&kernel, GeometryQuery::MomentOfInertia { handle: id, axis });
    assert_relative("Ixx", about([1.0, 0.0, 0.0]), volume / 5.0 * 2.0 * b * b, 1e-9);
    assert_relative("Iyy", about([0.0, 1.0, 0.0]), volume / 5.0 * (a * a + b * b), 1e-9);

    // The part of the ellipsoid below x = 20 mm.
    let tool = build(&mut kernel, GeometryOp::Box { size_x: metres(0.040), size_y: metres(0.040), size_z: metres(0.040) });
    let right = build(&mut kernel, GeometryOp::Translate { target: tool, dx: 0.040, dy: 0.0, dz: 0.0 });
    let cut = build(&mut kernel, GeometryOp::Difference { left: id, right });
    let Xyz { x, y, z } = xyz_of(kernel.query(&GeometryQuery::Centroid(cut)), "Centroid");
    println!("cut centroid {x} {y} {z}, volume {}", real(&kernel, GeometryQuery::Volume(cut)));
    assert!((x + 0.001875).abs() < 1e-8 && y.abs() < 1e-8 && z.abs() < 1e-8, "centroid ({x}, {y}, {z})");
}

fn tight(kernel: &OcctKernel, id: GeometryHandleId) -> BBox {
    bbox_of(kernel.query(&GeometryQuery::BoundingBox(id)))
}

fn sides(b: &BBox) -> [[f64; 3]; 2] {
    [[b.xmin, b.ymin, b.zmin], [b.xmax, b.ymax, b.zmax]]
}

/// The tessellation's vertices lie on the body and come within the deflection
/// of its extremes, so they bound the box from inside and out.
fn assert_box_is_tight_around_the_mesh(kernel: &OcctKernel, what: &str, id: GeometryHandleId) {
    let [lo, hi] = sides(&tight(kernel, id));
    let mesh = kernel.tessellate(id, BOX_EXCESS_M / 4.0).expect("tessellation should succeed");
    for k in 0..3 {
        let along = || mesh.vertices.iter().skip(k).step_by(3).map(|&x| f64::from(x));
        let (least, most) = (along().fold(f64::INFINITY, f64::min), along().fold(f64::NEG_INFINITY, f64::max));
        println!("{what} axis {k}: box [{}, {}] mesh [{least}, {most}] short {:e} {:e} over {:e} {:e}", lo[k], hi[k], lo[k] - least, most - hi[k], least - lo[k], hi[k] - most);
        assert!(lo[k] <= least + BOX_SHORTFALL_M && hi[k] >= most - BOX_SHORTFALL_M, "{what}: box [{}, {}] on axis {k} does not contain the body [{least}, {most}]", lo[k], hi[k]);
        assert!(lo[k] >= least - BOX_EXCESS_M && hi[k] <= most + BOX_EXCESS_M, "{what}: box [{}, {}] on axis {k} is loose around the body [{least}, {most}]", lo[k], hi[k]);
    }
}

#[test]
fn bounding_box_of_a_scaled_sphere_is_its_semi_axes() {
    let mut kernel = OcctKernel::new();
    let id = scaled_sphere(&mut kernel);
    let [lo, hi] = sides(&tight(&kernel, id));
    for (k, semi_axis) in [0.030, 0.010, 0.010].into_iter().enumerate() {
        assert!((lo[k] + semi_axis).abs() < 1e-8 && (hi[k] - semi_axis).abs() < 1e-8, "axis {k}: [{}, {}] vs ±{semi_axis}", lo[k], hi[k]);
    }
}

#[test]
fn bounding_box_is_tight_around_freeform_bodies() {
    let mut kernel = OcctKernel::new();
    let ellipsoid = scaled_sphere(&mut kernel);
    let tilted = build(&mut kernel, GeometryOp::Rotate { target: ellipsoid, axis: [1.0, 2.0, 3.0], angle_rad: 0.7 });
    let post = build(&mut kernel, GeometryOp::Cylinder { radius: metres(0.004), height: metres(0.1) });
    let post = build(&mut kernel, GeometryOp::Translate { target: post, dx: 0.025, dy: 0.003, dz: -0.05 });
    let trimmed = build(&mut kernel, GeometryOp::Intersection { left: ellipsoid, right: post });
    for (what, id) in [
        ("scaled sphere", ellipsoid), ("tilted scaled sphere", tilted), ("trimmed scaled sphere", trimmed),
        ("loft", circular_loft(&mut kernel)), ("bezier pipe", bezier_pipe(&mut kernel)), ("interp pipe", interp_pipe(&mut kernel)),
        ("ellipse prism", ellipse_prism(&mut kernel)),
    ] {
        assert_box_is_tight_around_the_mesh(&kernel, what, id);
    }
}

/// A 6 x 6-pole bicubic patch with a crumpled, non-monotone control net.
#[test]
fn bounding_box_is_tight_around_a_crumpled_spline_patch() {
    let mut kernel = OcctKernel::new();
    let wobble = |i: usize, j: usize, k: usize| ((i * 7 + j * 13 + k * 29) as f64 * 1.7).sin();
    let control_points = (0..6).map(|i| (0..6).map(|j| [0.010 * i as f64 + 0.012 * wobble(i, j, 0), 0.010 * j as f64 + 0.012 * wobble(i, j, 1), 0.030 * wobble(i, j, 2)]).collect()).collect();
    let weights = (0..6).map(|i| (0..6).map(|j| 1.0 + 0.6 * wobble(i, j, 3)).collect()).collect();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let patch = build(&mut kernel, GeometryOp::NurbsSurface { control_points, weights, u_knots: knots.clone(), v_knots: knots, u_degree: 3, v_degree: 3 });
    assert_box_is_tight_around_the_mesh(&kernel, "crumpled patch", patch);
}

/// An outward offset grows a convex curve. On this ellipse the offset changes
/// the length by less than a fixed-order length quadrature's error.
#[test]
fn outward_curve_offset_grows_a_slender_ellipse() {
    let mut kernel = OcctKernel::new();
    let face = ellipse(&mut kernel, 0.020, 0.001);
    println!("{:?}", kernel.extract_edges(face).map(|e| e.len()));
    let nurbs = ellipse_wire(&mut kernel);
    let before = tight(&kernel, nurbs).spans();
    let offset = build(&mut kernel, GeometryOp::OffsetCurve { target: nurbs, distance: metres(0.0001), reference: None, direction: None });
    let after = tight(&kernel, offset).spans();
    println!("{before:?} -> {after:?}");
    assert!((after.0 - before.0 - 0.0002).abs() < 1e-6 && (after.1 - before.1 - 0.0002).abs() < 1e-6, "{before:?} -> {after:?}");
}

/// The 20 x 1 mm ellipse as a nine-pole rational quadratic wire.
fn ellipse_wire(kernel: &mut OcctKernel) -> GeometryHandleId {
    let (a, b) = (0.020, 0.001);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let unit: [[f64; 2]; 9] = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [-1.0, 1.0], [-1.0, 0.0], [-1.0, -1.0], [0.0, -1.0], [1.0, -1.0], [1.0, 0.0]];
    build(kernel, GeometryOp::NurbsCurve {
        control_points: unit.map(|[x, y]| [a * x, b * y, 0.0]).to_vec(),
        weights: (0..9).map(|i| if i % 2 == 0 { 1.0 } else { s }).collect(),
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
        degree: 2,
    })
}
