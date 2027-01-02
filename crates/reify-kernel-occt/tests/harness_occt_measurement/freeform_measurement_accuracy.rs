//! Measurement queries on ellipses, splines, lofts, pipes and non-uniformly
//! scaled bodies, against closed forms and independent numerical integration.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use crate::common::{BBox, Xyz, bbox_of, xyz_of};
use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::metres;

const LENGTH_REL_TOL: f64 = 1e-6;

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

fn tight_box(kernel: &OcctKernel, id: GeometryHandleId) -> BBox {
    bbox_of(kernel.query(&GeometryQuery::BoundingBox(id)))
}

fn assert_relative(what: &str, actual: f64, expected: f64, tol: f64) {
    let error = (actual / expected - 1.0).abs();
    assert!(
        error <= tol,
        "{what}: {actual} vs {expected}, relative error {error:e} > {tol:e}"
    );
}

// ---- Reference integrals ----------------------------------------------------

fn simpson(f: impl Fn(f64) -> f64, from: f64, to: f64) -> f64 {
    const PANELS: usize = 20_000;
    let h = (to - from) / PANELS as f64;
    let interior: f64 = (1..PANELS)
        .map(|i| f(from + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    (f(from) + interior + f(to)) * h / 3.0
}

fn norm(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    simpson(|t| (a * t.sin()).hypot(b * t.cos()), 0.0, 2.0 * PI)
}

/// The Bernstein polynomial `choose(n, i) t^i (1-t)^(n-i)`.
fn bernstein(n: usize, i: usize, t: f64) -> f64 {
    let choose = (0..i).fold(1.0, |c, a| c * (n - a) as f64 / (a + 1) as f64);
    choose * t.powi(i as i32) * (1.0 - t).powi((n - i) as i32)
}

/// Arc length of the Bézier curve, through its hodograph.
fn bezier_length(poles: &[[f64; 3]]) -> f64 {
    let n = poles.len() - 1;
    let velocity = |t: f64| {
        [0, 1, 2].map(|k| {
            (0..n)
                .map(|i| n as f64 * bernstein(n - 1, i, t) * (poles[i + 1][k] - poles[i][k]))
                .sum()
        })
    };
    simpson(|t| norm(velocity(t)), 0.0, 1.0)
}

/// Arc length of the one cubic through four points at chord-length parameters,
/// which is the curve `interp` builds from four points.
fn four_point_interp_length(points: &[[f64; 3]; 4]) -> f64 {
    let chord = |i: usize| norm([0, 1, 2].map(|k| points[i + 1][k] - points[i][k]));
    let total = chord(0) + chord(1) + chord(2);
    let t = [0.0, chord(0) / total, (chord(0) + chord(1)) / total, 1.0];
    let others = |i: usize| (0..4).filter(move |&j| j != i);
    let lagrange_derivative = |i: usize, s: f64| {
        let denominator: f64 = others(i).map(|j| t[i] - t[j]).product();
        let numerator: f64 = others(i)
            .map(|m| {
                others(i)
                    .filter(|&j| j != m)
                    .map(|j| s - t[j])
                    .product::<f64>()
            })
            .sum();
        numerator / denominator
    };
    let velocity = |s: f64| {
        [0, 1, 2].map(|k| {
            (0..4)
                .map(|i| lagrange_derivative(i, s) * points[i][k])
                .sum()
        })
    };
    simpson(|s| norm(velocity(s)), 0.0, 1.0)
}

// ---- Shapes -----------------------------------------------------------------

fn ellipse(kernel: &mut OcctKernel, a: f64, b: f64) -> GeometryHandleId {
    let (semi_major, semi_minor) = (metres(a), metres(b));
    build(
        kernel,
        GeometryOp::EllipseProfile {
            semi_major,
            semi_minor,
        },
    )
}

/// The ellipse with semi-axes `a`, `b` as a nine-pole rational quadratic wire.
fn rational_ellipse_wire(kernel: &mut OcctKernel, a: f64, b: f64) -> GeometryHandleId {
    let x = [1.0, 1.0, 0.0, -1.0, -1.0, -1.0, 0.0, 1.0, 1.0];
    let y = [0.0, 1.0, 1.0, 1.0, 0.0, -1.0, -1.0, -1.0, 0.0];
    let corner = |i: usize| i % 2 == 1;
    let op = GeometryOp::NurbsCurve {
        control_points: (0..9).map(|i| [a * x[i], b * y[i], 0.0]).collect(),
        weights: (0..9)
            .map(|i| if corner(i) { FRAC_1_SQRT_2 } else { 1.0 })
            .collect(),
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
        degree: 2,
    };
    build(kernel, op)
}

fn bezier_curve(kernel: &mut OcctKernel, poles: &[[f64; 3]]) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::BezierCurve {
            control_points: poles.to_vec(),
        },
    )
}

fn interp_curve(kernel: &mut OcctKernel) -> GeometryHandleId {
    build(
        kernel,
        GeometryOp::InterpCurve {
            points: INTERP_POINTS.to_vec(),
        },
    )
}

// ---- Length -----------------------------------------------------------------

/// Reproduces defect `explore:20270101T152414:2`.
#[test]
fn ellipse_perimeter_is_exact_at_every_aspect_ratio() {
    let mut kernel = OcctKernel::new();
    for (a, b) in [
        (0.020, 0.001),
        (0.010, 0.002),
        (0.010, 0.005),
        (0.001, 0.020),
    ] {
        let face = ellipse(&mut kernel, a, b);
        let edges = kernel.extract_edges(face).expect("edges should extract");
        let perimeter = edges
            .into_iter()
            .map(|e| real(&kernel, GeometryQuery::EdgeLength(e)))
            .sum();
        let what = format!("perimeter of ellipse({a}, {b})");
        assert_relative(&what, perimeter, ellipse_perimeter(a, b), LENGTH_REL_TOL);
    }
}

/// Reproduces defect `explore:20270101T152414:2`.
#[test]
fn spline_curve_length_is_exact() {
    let mut kernel = OcctKernel::new();
    let cases = [
        (
            "bezier U",
            bezier_curve(&mut kernel, &BEZIER_U),
            bezier_length(&BEZIER_U),
        ),
        (
            "bezier arch",
            bezier_curve(&mut kernel, &BEZIER_ARCH),
            bezier_length(&BEZIER_ARCH),
        ),
        (
            "interp",
            interp_curve(&mut kernel),
            four_point_interp_length(&INTERP_POINTS),
        ),
    ];
    for (what, curve, expected) in cases {
        let length = real(&kernel, GeometryQuery::EdgeLength(curve));
        assert_relative(what, length, expected, LENGTH_REL_TOL);
    }
}

/// A spline of 500 U bends, every one of which needs its own refinement.
#[test]
fn length_converges_on_a_curve_of_many_tight_bends() {
    const BENDS: usize = 500;
    const DEGREE: usize = 3;
    let bend = [[0.0, 0.0], [0.0, 0.050], [0.001, 0.050], [0.001, 0.0]].map(|[x, y]| [x, y, 0.0]);
    let pole = |i: usize| {
        let (nth, [x, y, z]) = (i / DEGREE, bend[i % DEGREE]);
        [x + 0.001 * nth as f64, y, z]
    };
    let knot_multiplicity = |i: usize| DEGREE + usize::from(i == 0 || i == BENDS);
    let op = GeometryOp::NurbsCurve {
        control_points: (0..=DEGREE * BENDS).map(pole).collect(),
        weights: vec![1.0; DEGREE * BENDS + 1],
        knots: (0..=BENDS)
            .flat_map(|i| vec![i as f64; knot_multiplicity(i)])
            .collect(),
        degree: DEGREE,
    };
    let mut kernel = OcctKernel::new();
    let curve = build(&mut kernel, op);
    let length = real(&kernel, GeometryQuery::EdgeLength(curve));
    let expected = BENDS as f64 * bezier_length(&bend);
    assert_relative("500 bends", length, expected, LENGTH_REL_TOL);
}

/// Regression guard: `offset_curve` finds the outward side by comparing lengths,
/// and here the offset changes the length by less than a fixed-order
/// quadrature's error.
#[test]
fn outward_curve_offset_grows_a_slender_ellipse() {
    const OFFSET: f64 = 1e-4;
    let mut kernel = OcctKernel::new();
    let target = rational_ellipse_wire(&mut kernel, 0.020, 0.001);
    let distance = metres(OFFSET);
    let op = GeometryOp::OffsetCurve {
        target,
        distance,
        reference: None,
        direction: None,
    };
    let offset = build(&mut kernel, op);
    let (x, y, _) = tight_box(&kernel, target).spans();
    let (offset_x, offset_y, _) = tight_box(&kernel, offset).spans();
    for (axis, growth) in [("x", offset_x - x), ("y", offset_y - y)] {
        assert!(
            (growth - 2.0 * OFFSET).abs() < 1e-6,
            "{axis} span grew by {growth}"
        );
    }
}

// ---- Area -------------------------------------------------------------------

/// The ellipse with semi-axes 20 and 1 mm, 10 mm tall.
fn ellipse_prism(kernel: &mut OcctKernel) -> GeometryHandleId {
    let profile = ellipse(kernel, 0.020, 0.001);
    let distance = metres(0.010);
    build(kernel, GeometryOp::Extrude { profile, distance })
}

/// The ellipsoid with semi-axes 30, 10, 10 mm.
fn scaled_sphere(kernel: &mut OcctKernel) -> GeometryHandleId {
    let radius = metres(0.010);
    let target = build(kernel, GeometryOp::Sphere { radius });
    let (sx, sy, sz) = (3.0, 1.0, 1.0);
    build(kernel, GeometryOp::ScaleNonUniform { target, sx, sy, sz })
}

/// Circles of radius 10, 20, 10 mm at z = 0, 15, 30 mm, lofted.
fn circular_loft(kernel: &mut OcctKernel) -> GeometryHandleId {
    let profiles = [(0.010, 0.0), (0.020, 0.015), (0.010, 0.030)]
        .map(|(radius, z)| kernel.store_circle_wire_for_test(radius, z))
        .to_vec();
    build(kernel, GeometryOp::Loft { profiles })
}

fn pipe(kernel: &mut OcctKernel, path: GeometryHandleId, radius: f64) -> GeometryHandleId {
    let radius = metres(radius);
    build(kernel, GeometryOp::Pipe { path, radius })
}

fn bezier_pipe(kernel: &mut OcctKernel) -> GeometryHandleId {
    let path = bezier_curve(kernel, &BEZIER_ARCH);
    pipe(kernel, path, 0.002)
}

fn interp_pipe(kernel: &mut OcctKernel) -> GeometryHandleId {
    let path = interp_curve(kernel);
    pipe(kernel, path, 0.001)
}

fn assert_area(kernel: &OcctKernel, what: &str, id: GeometryHandleId, expected: f64) {
    let area = real(kernel, GeometryQuery::SurfaceArea(id));
    assert_relative(what, area, expected, 1e-5);
}

/// Reproduces defect `explore:20270101T152414:3`.
#[test]
fn area_is_exact_on_an_ellipse_prism() {
    let mut kernel = OcctKernel::new();
    let prism = ellipse_prism(&mut kernel);
    let (a, b, height) = (0.020, 0.001, 0.010);
    let expected = height * ellipse_perimeter(a, b) + 2.0 * PI * a * b;
    assert_area(&kernel, "ellipse prism", prism, expected);
}

/// Reproduces defect `explore:20270101T152414:3`.
#[test]
fn area_is_exact_on_a_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let ellipsoid = scaled_sphere(&mut kernel);
    let (a, b) = (0.030_f64, 0.010_f64);
    let e = (1.0 - (b / a).powi(2)).sqrt();
    let expected = 2.0 * PI * b * b * (1.0 + a / (b * e) * e.asin());
    assert_area(&kernel, "scaled sphere", ellipsoid, expected);
}

#[test]
fn area_is_exact_on_a_circular_loft() {
    let mut kernel = OcctKernel::new();
    let loft = circular_loft(&mut kernel);
    let (end_radius, bulge, height) = (0.010, 0.040, 0.030);
    let ring = |t: f64| {
        let radius = end_radius + bulge * t * (1.0 - t);
        2.0 * PI * radius * (bulge * (1.0 - 2.0 * t)).hypot(height)
    };
    let expected = simpson(ring, 0.0, 1.0) + 2.0 * PI * end_radius * end_radius;
    assert_area(&kernel, "circular loft", loft, expected);
}

/// Pinned from a 4000 x 4000 midpoint rule over the built lateral surface plus
/// the exact end discs. Neither the tessellation (#8274) nor `2 pi r L`, which
/// the built surface misses by about 2e-4, can be the reference.
#[test]
fn area_matches_direct_sampling_on_pipes() {
    let mut kernel = OcctKernel::new();
    let bezier = bezier_pipe(&mut kernel);
    assert_area(&kernel, "bezier pipe", bezier, 9.642730629e-4);
    let interp = interp_pipe(&mut kernel);
    assert_area(&kernel, "interp pipe", interp, 5.774409500e-4);
}

// ---- Volume moments ---------------------------------------------------------

#[test]
fn volume_and_inertia_are_exact_on_a_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let handle = scaled_sphere(&mut kernel);
    let (a, b) = (0.030, 0.010);
    let volume = 4.0 / 3.0 * PI * a * b * b;
    let measured = real(&kernel, GeometryQuery::Volume(handle));
    assert_relative("volume", measured, volume, 1e-9);
    for (what, axis, expected) in [
        ("Ixx", [1.0, 0.0, 0.0], volume / 5.0 * 2.0 * b * b),
        ("Iyy", [0.0, 1.0, 0.0], volume / 5.0 * (a * a + b * b)),
    ] {
        let moment = real(&kernel, GeometryQuery::MomentOfInertia { handle, axis });
        assert_relative(what, moment, expected, 1e-9);
    }
}

/// The ellipsoid without its part beyond x = 20 mm = 2/3 of the semi-axis `a`:
/// its centroid is at -a/16.
#[test]
fn centroid_is_exact_on_a_cut_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let left = scaled_sphere(&mut kernel);
    let size = metres(0.040);
    let cube = GeometryOp::Box {
        size_x: size,
        size_y: size,
        size_z: size,
    };
    let target = build(&mut kernel, cube);
    let beyond = GeometryOp::Translate {
        target,
        dx: 0.040,
        dy: 0.0,
        dz: 0.0,
    };
    let right = build(&mut kernel, beyond);
    let cut = build(&mut kernel, GeometryOp::Difference { left, right });
    let Xyz { x, y, z } = xyz_of(kernel.query(&GeometryQuery::Centroid(cut)), "Centroid");
    let distance = norm([x + 0.030 / 16.0, y, z]);
    assert!(
        distance < 1e-8,
        "centroid ({x}, {y}, {z}) is {distance} m off"
    );
}
