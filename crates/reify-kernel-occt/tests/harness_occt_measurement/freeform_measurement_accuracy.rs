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

/// A box centred on the origin.
fn cuboid(kernel: &mut OcctKernel, size: [f64; 3]) -> GeometryHandleId {
    let [size_x, size_y, size_z] = size.map(metres);
    let op = GeometryOp::Box {
        size_x,
        size_y,
        size_z,
    };
    build(kernel, op)
}

fn assert_centroid(kernel: &OcctKernel, id: GeometryHandleId, expected: [f64; 3], tol: f64) {
    let Xyz { x, y, z } = xyz_of(kernel.query(&GeometryQuery::Centroid(id)), "Centroid");
    let distance = norm([x - expected[0], y - expected[1], z - expected[2]]);
    assert!(
        distance < tol,
        "centroid ({x}, {y}, {z}) is {distance} m off"
    );
}

/// The ellipsoid without its part beyond x = 20 mm = 2/3 of the semi-axis `a`:
/// its centroid is at -a/16.
#[test]
fn centroid_is_exact_on_a_cut_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let left = scaled_sphere(&mut kernel);
    let target = cuboid(&mut kernel, [0.040; 3]);
    let beyond = GeometryOp::Translate {
        target,
        dx: 0.040,
        dy: 0.0,
        dz: 0.0,
    };
    let right = build(&mut kernel, beyond);
    let cut = build(&mut kernel, GeometryOp::Difference { left, right });
    assert_centroid(&kernel, cut, [-0.030 / 16.0, 0.0, 0.0], 1e-8);
}

/// The half of `left` where `x cos(angle) + y sin(angle) < 0`.
fn halved(kernel: &mut OcctKernel, left: GeometryHandleId, angle_rad: f64) -> GeometryHandleId {
    let target = cuboid(kernel, [0.200; 3]);
    let beside = GeometryOp::Translate {
        target,
        dx: 0.100,
        dy: 0.0,
        dz: 0.0,
    };
    let target = build(kernel, beside);
    let axis = [0.0, 0.0, 1.0];
    let turned = GeometryOp::Rotate {
        target,
        axis,
        angle_rad,
    };
    let right = build(kernel, turned);
    build(kernel, GeometryOp::Difference { left, right })
}

/// At these angles the cut's section edge runs along the face's first `u`, and
/// its pcurve leaves that line only by rounding noise.
///
/// Reproduces defect `review:13367:620e02f250ef`.
#[test]
fn volume_and_area_are_exact_on_halved_freeform_bodies() {
    let mut kernel = OcctKernel::new();

    let loft = circular_loft(&mut kernel);
    let half = halved(&mut kernel, loft, 270.6_f64.to_radians());
    let (end_radius, bulge, height) = (0.010, 0.040, 0.030);
    let radius = |t: f64| end_radius + bulge * t * (1.0 - t);
    let half_ring = |t: f64| PI * radius(t) * (bulge * (1.0 - 2.0 * t)).hypot(height);
    let volume = PI / 2.0 * height * simpson(|t| radius(t).powi(2), 0.0, 1.0);
    let section = 2.0 * height * simpson(radius, 0.0, 1.0);
    let area = simpson(half_ring, 0.0, 1.0) + PI * end_radius * end_radius + section;
    let measured = real(&kernel, GeometryQuery::Volume(half));
    assert_relative("volume of half a loft", measured, volume, 1e-6);
    assert_area(&kernel, "half a loft", half, area);

    let angle = 48.6_f64.to_radians();
    let ellipsoid = scaled_sphere(&mut kernel);
    let half = halved(&mut kernel, ellipsoid, angle);
    let (a, b) = (0.030_f64, 0.010_f64);
    let volume = 2.0 / 3.0 * PI * a * b * b;
    let e = (1.0 - (b / a).powi(2)).sqrt();
    let section = PI * b / (angle.sin() / a).hypot(angle.cos() / b);
    let area = PI * b * b * (1.0 + a / (b * e) * e.asin()) + section;
    let measured = real(&kernel, GeometryQuery::Volume(half));
    assert_relative("volume of half a scaled sphere", measured, volume, 1e-6);
    assert_area(&kernel, "half a scaled sphere", half, area);
}

/// Two boxes, each cut into two bars by a slot. The faces' cones from the vertex
/// mean, which lies in or near the slot, cancel part of the way through the sum.
///
/// Reproduces defect `review:13367:9e33f5d8ac82`.
#[test]
fn centroid_and_inertia_are_exact_when_face_contributions_cancel() {
    let mut kernel = OcctKernel::new();

    // Bars of 6 x 1 x 2 mm at y = -2 and 2 mm.
    let left = cuboid(&mut kernel, [0.006, 0.005, 0.002]);
    let right = cuboid(&mut kernel, [0.008, 0.003, 0.004]);
    let handle = build(&mut kernel, GeometryOp::Difference { left, right });
    assert_centroid(&kernel, handle, [0.0; 3], 1e-12);
    for (what, axis, expected) in [
        ("Ixx", [1.0, 0.0, 0.0], 1.06e-13),
        ("Iyy", [0.0, 1.0, 0.0], 8.0e-14),
        ("Izz", [0.0, 0.0, 1.0], 1.7e-13),
    ] {
        let moment = real(&kernel, GeometryQuery::MomentOfInertia { handle, axis });
        assert_relative(what, moment, expected, 1e-9);
    }

    // Bars of 1 and 3 mm along y, centred at y = -2.5 and 1.5 mm.
    let left = cuboid(&mut kernel, [0.002, 0.006, 0.003]);
    let target = cuboid(&mut kernel, [0.004, 0.002, 0.005]);
    let off_centre = GeometryOp::Translate {
        target,
        dx: 0.0,
        dy: -0.001,
        dz: 0.0,
    };
    let right = build(&mut kernel, off_centre);
    let uneven = build(&mut kernel, GeometryOp::Difference { left, right });
    assert_centroid(&kernel, uneven, [0.0, 0.0005, 0.0], 1e-12);
}

// ---- Bounding box -----------------------------------------------------------

/// The least and the greatest x, y, z.
type Corners = [[f64; 3]; 2];

/// How far a side may lie inside (`short`) or outside (`loose`) the body.
#[derive(Clone, Copy)]
struct BoxTolerance {
    short: f64,
    loose: f64,
}

const EXACT: BoxTolerance = BoxTolerance {
    short: 1e-8,
    loose: 1e-8,
};
/// The acceptance bounds, for a reference or a body that is itself approximate.
const APPROXIMATE: BoxTolerance = BoxTolerance {
    short: 1e-6,
    loose: 1e-5,
};

fn assert_box(
    kernel: &OcctKernel,
    what: &str,
    id: GeometryHandleId,
    [least, most]: Corners,
    tol: BoxTolerance,
) {
    let b = tight_box(kernel, id);
    let (lo, hi) = ([b.xmin, b.ymin, b.zmin], [b.xmax, b.ymax, b.zmax]);
    let wrong: Vec<String> = (0..3)
        .flat_map(|k| [("min", k, lo[k] - least[k]), ("max", k, most[k] - hi[k])])
        .filter(|&(_, _, short)| short > tol.short || -short > tol.loose)
        .map(|(side, k, short)| format!("{side} on axis {k}: {short:e} m"))
        .collect();
    assert!(
        wrong.is_empty(),
        "{what}: box sides inside the body by {wrong:?}"
    );
}

/// The box of the body's own fine tessellation. Not for a pipe, whose mesh
/// misses the surface by 20 um (#8274).
fn mesh_corners(kernel: &OcctKernel, id: GeometryHandleId) -> Corners {
    let mesh = kernel
        .tessellate(id, 5e-6)
        .expect("tessellation should succeed");
    let coordinate = |k: usize| {
        mesh.vertices
            .iter()
            .skip(k)
            .step_by(3)
            .map(|&x| f64::from(x))
    };
    [
        [0, 1, 2].map(|k| coordinate(k).fold(f64::INFINITY, f64::min)),
        [0, 1, 2].map(|k| coordinate(k).fold(f64::NEG_INFINITY, f64::max)),
    ]
}

/// Reproduces defect `explore:20270101T152414:4`.
#[test]
fn bounding_box_of_a_scaled_sphere_is_its_semi_axes() {
    let mut kernel = OcctKernel::new();
    let ellipsoid = scaled_sphere(&mut kernel);
    let corners = [[-0.030, -0.010, -0.010], [0.030, 0.010, 0.010]];
    assert_box(&kernel, "scaled sphere", ellipsoid, corners, EXACT);
}

/// Row `k` of the rotation by `angle` about `axis`, by Rodrigues' formula.
fn rotation_row(axis: [f64; 3], angle: f64, k: usize) -> [f64; 3] {
    let n = axis.map(|x| x / norm(axis));
    let (sin, cos) = angle.sin_cos();
    [0, 1, 2].map(|i| {
        let identity = if i == k { cos } else { 0.0 };
        let cross = match (i + 3 - k) % 3 {
            0 => 0.0,
            1 => -n[(k + 2) % 3] * sin,
            _ => n[(k + 1) % 3] * sin,
        };
        identity + cross + (1.0 - cos) * n[k] * n[i]
    })
}

#[test]
fn bounding_box_of_a_tilted_scaled_sphere_is_its_support() {
    let (axis, angle_rad) = ([1.0, 2.0, 3.0], 0.7);
    let mut kernel = OcctKernel::new();
    let target = scaled_sphere(&mut kernel);
    let rotate = GeometryOp::Rotate {
        target,
        axis,
        angle_rad,
    };
    let tilted = build(&mut kernel, rotate);
    let semi_axes = [0.030, 0.010, 0.010];
    let extent = [0, 1, 2].map(|k| {
        let row = rotation_row(axis, angle_rad, k);
        norm([0, 1, 2].map(|i| row[i] * semi_axes[i]))
    });
    assert_box(
        &kernel,
        "tilted scaled sphere",
        tilted,
        [extent.map(|x| -x), extent],
        EXACT,
    );
}

/// Reproduces defect `explore:20270101T152414:4`.
#[test]
fn bounding_box_of_a_circular_loft_reaches_its_waist() {
    let mut kernel = OcctKernel::new();
    let loft = circular_loft(&mut kernel);
    let corners = [[-0.020, -0.020, 0.0], [0.020, 0.020, 0.030]];
    assert_box(&kernel, "circular loft", loft, corners, APPROXIMATE);
}

#[test]
fn bounding_box_of_an_ellipse_prism_is_its_semi_axes() {
    let mut kernel = OcctKernel::new();
    let prism = ellipse_prism(&mut kernel);
    let corners = [[-0.020, -0.001, 0.0], [0.020, 0.001, 0.010]];
    assert_box(&kernel, "ellipse prism", prism, corners, EXACT);
}

/// Pinned from 4000 x 4000 samples of the built lateral surface plus the exact
/// end discs.
#[test]
fn bounding_box_matches_direct_sampling_on_pipes() {
    let mut kernel = OcctKernel::new();
    let bezier = bezier_pipe(&mut kernel);
    let corners = [[-0.0016, -0.0012, -0.002], [0.0616, 0.021997379, 0.002]];
    assert_box(&kernel, "bezier pipe", bezier, corners, APPROXIMATE);
    let interp = interp_pipe(&mut kernel);
    let corners = [
        [-0.000988258, -0.008806000, -0.001106252],
        [0.050947407, 0.021415665, 0.011004556],
    ];
    assert_box(&kernel, "interp pipe", interp, corners, APPROXIMATE);
}

/// A surface's extreme outside the trimmed face must not count.
#[test]
fn bounding_box_is_tight_around_a_trimmed_scaled_sphere() {
    let mut kernel = OcctKernel::new();
    let left = scaled_sphere(&mut kernel);
    let (radius, height) = (metres(0.004), metres(0.100));
    let target = build(&mut kernel, GeometryOp::Cylinder { radius, height });
    let post = GeometryOp::Translate {
        target,
        dx: 0.025,
        dy: 0.003,
        dz: -0.050,
    };
    let right = build(&mut kernel, post);
    let trimmed = build(&mut kernel, GeometryOp::Intersection { left, right });
    let corners = mesh_corners(&kernel, trimmed);
    assert_box(
        &kernel,
        "trimmed scaled sphere",
        trimmed,
        corners,
        APPROXIMATE,
    );
}

/// Where the circles of radii `r` about the origin and `s` about `c` cross.
fn circle_crossings(r: f64, c: [f64; 2], s: f64) -> [[f64; 2]; 2] {
    let d = c[0].hypot(c[1]);
    let along = (r * r - s * s + d * d) / (2.0 * d);
    let across = (r * r - along * along).sqrt();
    let (x, y) = (c[0] / d, c[1] / d);
    [across, -across].map(|h| [along * x - h * y, along * y + h * x])
}

/// The boolean approximates the curve where ball and cylinder meet, and here that
/// curve stops 10 um short of the faces it bounds. Seen from above, the body is
/// where the two discs overlap.
#[test]
fn bounding_box_contains_a_face_beyond_its_approximated_edge() {
    let (ball, post) = (0.020, 0.01324645755862501);
    let centre = [0.007744568189212253, 0.011372447511572676];
    let mut kernel = OcctKernel::new();
    let target = build(
        &mut kernel,
        GeometryOp::Sphere {
            radius: metres(ball),
        },
    );
    let axis = [
        0.4018121045559103,
        -0.2279904489628479,
        0.8868863443610288,
    ];
    let rotate = GeometryOp::Rotate {
        target,
        axis,
        angle_rad: 1.1583151886136343,
    };
    let left = build(&mut kernel, rotate);
    let (radius, height) = (metres(post), metres(0.100));
    let target = build(&mut kernel, GeometryOp::Cylinder { radius, height });
    let [dx, dy] = centre;
    let right = build(
        &mut kernel,
        GeometryOp::Translate {
            target,
            dx,
            dy,
            dz: -0.050,
        },
    );
    let body = build(&mut kernel, GeometryOp::Intersection { left, right });

    let [p, q] = circle_crossings(ball, centre, post);
    let nearest = dx.hypot(dy) - post;
    let top = (ball * ball - nearest * nearest).sqrt();
    let corners = [[dx - post, dy - post, -top], [p[0].max(q[0]), ball, top]];
    assert_box(&kernel, "ball in a post", body, corners, APPROXIMATE);
}

/// A spline patch with the given degrees and clamped knots along u and v.
fn spline_patch(
    kernel: &mut OcctKernel,
    [u_degree, v_degree]: [usize; 2],
    [u_knots, v_knots]: [&[f64]; 2],
    pole: impl Fn(usize, usize) -> [f64; 3],
    weight: impl Fn(usize, usize) -> f64,
) -> GeometryHandleId {
    let (rows, columns) = (u_knots.len() - u_degree - 1, v_knots.len() - v_degree - 1);
    let op = GeometryOp::NurbsSurface {
        control_points: (0..rows)
            .map(|i| (0..columns).map(|j| pole(i, j)).collect())
            .collect(),
        weights: (0..rows)
            .map(|i| (0..columns).map(|j| weight(i, j)).collect())
            .collect(),
        u_knots: u_knots.to_vec(),
        v_knots: v_knots.to_vec(),
        u_degree,
        v_degree,
    };
    build(kernel, op)
}

/// Regression guard: many interior extremes, some of them close together.
#[test]
fn bounding_box_is_tight_around_a_crumpled_spline_patch() {
    let wobble = |i: usize, j: usize, k: usize| ((i * 7 + j * 13 + k * 29) as f64 * 1.7).sin();
    let pole = |i: usize, j: usize| {
        [
            0.010 * i as f64 + 0.012 * wobble(i, j, 0),
            0.010 * j as f64 + 0.012 * wobble(i, j, 1),
            0.030 * wobble(i, j, 2),
        ]
    };
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let mut kernel = OcctKernel::new();
    let weight = |i, j| 1.0 + 0.6 * wobble(i, j, 3);
    let patch = spline_patch(&mut kernel, [3, 3], [&knots, &knots], pole, weight);
    let corners = mesh_corners(&kernel, patch);
    assert_box(&kernel, "crumpled patch", patch, corners, APPROXIMATE);
}

/// Along a crease, where the surface is only continuous, a coordinate can peak
/// inside the face without being stationary.
///
/// Reproduces defect `explore:20270101T152414:4`.
#[test]
fn bounding_box_reaches_a_crease_inside_a_face() {
    let mut kernel = OcctKernel::new();
    let unit = |_, _| 1.0;

    // A ruled roof whose ridge is the cubic with heights 0, 13, 2, 0 mm.
    let (ridge, heights) = ([0.0, 1.0, 0.0], [0.0, 0.013, 0.002, 0.0]);
    let pole = |i: usize, j: usize| [0.010 * i as f64, 0.010 * j as f64, ridge[i] * heights[j]];
    let knots: [&[f64]; 2] = [
        &[0.0, 0.0, 1.0, 2.0, 2.0],
        &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    ];
    let roof = spline_patch(&mut kernel, [1, 3], knots, pole, unit);
    let height = |t: f64| (0..4).map(|j| bernstein(3, j, t) * heights[j]).sum();
    let top = (0..=100_000)
        .map(|i| height(i as f64 * 1e-5))
        .fold(0.0, f64::max);
    assert_box(
        &kernel,
        "cubic ridge",
        roof,
        [[0.0; 3], [0.020, 0.030, top]],
        EXACT,
    );

    // A biquadratic and a bilinear peak, creased both ways through the top.
    let quadratic = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    let quadratic_rise = [0.0, 0.4, 1.0, 0.4, 0.0];
    let linear = [0.0, 0.0, 1.0, 2.0, 2.0];
    let linear_rise = [0.0, 1.0, 0.0];
    let cases: [(usize, &[f64], &[f64]); 2] =
        [(2, &quadratic, &quadratic_rise), (1, &linear, &linear_rise)];
    for (degree, knots, rise) in cases {
        let step = 0.020 / (rise.len() - 1) as f64;
        let pole =
            |i: usize, j: usize| [step * i as f64, step * j as f64, 0.010 * rise[i] * rise[j]];
        let peak = spline_patch(&mut kernel, [degree; 2], [knots; 2], pole, unit);
        let corners = [[0.0; 3], [0.020, 0.020, 0.010]];
        assert_box(
            &kernel,
            &format!("degree {degree} peak"),
            peak,
            corners,
            EXACT,
        );
    }
}
