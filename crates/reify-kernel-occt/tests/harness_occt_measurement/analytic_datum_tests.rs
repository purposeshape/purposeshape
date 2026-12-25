//! Integration tests for the analytic-datum kernel queries
//! (`GeometryQuery::FaceAnalyticDatum` / `EdgeAnalyticDatum` /
//! `ShapeLocalTolerance`) — geometric-relations ε, solver-unification α.
//!
//! The analytic-datum queries answer with a typed [`AnalyticDatum`] record
//! (decoded from the query's transitional `Value` wire by
//! [`AnalyticDatum::from_wire`]), one family per OCCT `GeomAbs_*` form:
//!   * `GeomAbs_Plane` / `Cylinder` / `Cone` / `Sphere` / `Torus` faces →
//!     `Plane` / `Cylinder{radius}` / `Cone{semi_angle, apex}` /
//!     `Sphere{radius}` / `Torus{major_radius, minor_radius}`;
//!   * `GeomAbs_Line` / `Circle` / `Ellipse` edges → `Line` / `Circle{radius}` /
//!     `Ellipse{major_radius, minor_radius}`;
//!   * every other form → `Unparameterized(form)`, never an error.
//!
//! The record's form and the `FaceSurfaceKind` / `EdgeCurveKind` queries come
//! from two C++ switches, so the vocabulary-alignment tests below cross-check
//! them over every face and edge of eight bodies.

use crate::common::{self, Xyz};
use reify_core::dimension::DimensionVector;
use reify_ir::{
    AnalyticDatum, DatumForm, EdgeCurveKind, FaceSurfaceKind, GeometryHandleId, GeometryOp,
    GeometryQuery, Value,
};
use reify_kernel_occt::OcctKernel;

/// Linear tolerance for on-axis / on-plane point comparisons (metres). OCCT's
/// analytic accessors are exact to machine precision for primitives; 1e-9 is a
/// generous margin well below the kernel confusion floor (~1e-7).
const LIN_TOL: f64 = 1e-9;
/// Direction tolerance for unit-vector component comparisons.
const DIR_TOL: f64 = 1e-9;
/// Tolerance on a radius OCCT reads back from the construction parameter.
const RADIUS_TOL: f64 = 1e-12;

// ── Shape builders ───────────────────────────────────────────────────────────

/// A kernel holding the body `op` builds, and that body's handle.
fn body_kernel(op: GeometryOp) -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let h = kernel.execute(&op).expect("body creation should succeed");
    (kernel, h.id)
}

/// A cylinder (radius, height) along +Z through the origin —
/// `BRepPrimAPI_MakeCylinder`'s default placement.
fn cylinder_op(radius: f64, height: f64) -> GeometryOp {
    GeometryOp::Cylinder {
        radius: Value::Real(radius),
        height: Value::Real(height),
    }
}

fn cylinder_kernel(radius: f64, height: f64) -> (OcctKernel, GeometryHandleId) {
    body_kernel(cylinder_op(radius, height))
}

/// A cube of `side` metres.
fn box_op(side: f64) -> GeometryOp {
    GeometryOp::Box {
        size_x: Value::Real(side),
        size_y: Value::Real(side),
        size_z: Value::Real(side),
    }
}

/// A sphere of `radius` metres centred at the origin.
fn sphere_op(radius: f64) -> GeometryOp {
    GeometryOp::Sphere {
        radius: Value::Real(radius),
    }
}

/// A truncated cone along +Z.
fn cone_op() -> GeometryOp {
    GeometryOp::Cone {
        bottom_radius: Value::Real(0.01),
        top_radius: Value::Real(0.005),
        height: Value::Real(0.02),
    }
}

/// A torus about +Z through the origin.
fn torus_op(major: f64, minor: f64) -> GeometryOp {
    GeometryOp::Torus {
        major_radius: Value::Real(major),
        minor_radius: Value::Real(minor),
    }
}

/// `rectangle(20mm, 10mm)` revolved a full turn about the line through
/// (-10mm, 0, 0) along +Y — examples/geometric_relations/feature_datum_axis.ri.
/// OCCT's rotational sweep makes its side face a true `GeomAbs_Cylinder` and
/// its caps planes (measured), so every face has a family.
fn revolved_rectangle_kernel() -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let profile = kernel
        .execute(&GeometryOp::RectangleProfile {
            width: Value::Real(0.02),
            height: Value::Real(0.01),
        })
        .expect("rectangle profile creation should succeed");
    let body = kernel
        .execute(&GeometryOp::Revolve {
            profile: profile.id,
            axis_origin: [-0.01, 0.0, 0.0],
            axis_dir: [0.0, 1.0, 0.0],
            angle_rad: 2.0 * std::f64::consts::PI,
        })
        .expect("revolve should succeed");
    (kernel, body.id)
}

/// An ellipse disk (semi-axes 5 mm × 3 mm) revolved a full turn about the line
/// through (-20mm, 0, 0) along +Y. A revolved ellipse has no analytic surface,
/// so its one face is a `GeomAbs_SurfaceOfRevolution`, a form with no family.
fn revolved_ellipse_kernel() -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let profile = kernel
        .execute(&GeometryOp::EllipseProfile {
            semi_major: Value::Real(0.005),
            semi_minor: Value::Real(0.003),
        })
        .expect("ellipse profile creation should succeed");
    let body = kernel
        .execute(&GeometryOp::Revolve {
            profile: profile.id,
            axis_origin: [-0.02, 0.0, 0.0],
            axis_dir: [0.0, 1.0, 0.0],
            angle_rad: 2.0 * std::f64::consts::PI,
        })
        .expect("revolve should succeed");
    (kernel, body.id)
}

/// A solid lofted through three coaxial circles of radii 5, 6 and 5 mm at
/// z = 0, 5 and 10 mm. The loft interpolates the sections, so its side face is
/// a `GeomAbs_BSplineSurface`; its end circles stay `GeomAbs_Circle` edges.
fn lofted_kernel() -> (OcctKernel, GeometryHandleId) {
    let mut kernel = OcctKernel::new();
    let profiles = [(0.005, 0.0), (0.006, 0.005), (0.005, 0.010)]
        .into_iter()
        .map(|(radius, z)| {
            kernel
                .execute(&GeometryOp::Arc {
                    center: [0.0, 0.0, z],
                    radius,
                    start_angle: 0.0,
                    end_angle: 2.0 * std::f64::consts::PI,
                    axis: [0.0, 0.0, 1.0],
                })
                .expect("circle section creation should succeed")
                .id
        })
        .collect();
    let body = kernel
        .execute(&GeometryOp::Loft { profiles })
        .expect("loft should succeed");
    (kernel, body.id)
}

// ── Query helpers ────────────────────────────────────────────────────────────

/// The decoded `FaceAnalyticDatum` answer for `face`.
fn face_datum(kernel: &mut OcctKernel, face: GeometryHandleId) -> AnalyticDatum {
    let wire = kernel
        .query(&GeometryQuery::FaceAnalyticDatum(face))
        .expect("FaceAnalyticDatum answers every face");
    AnalyticDatum::from_wire(&wire).expect("FaceAnalyticDatum answers with the record wire")
}

/// The decoded `EdgeAnalyticDatum` answer for `edge`.
fn edge_datum(kernel: &mut OcctKernel, edge: GeometryHandleId) -> AnalyticDatum {
    let wire = kernel
        .query(&GeometryQuery::EdgeAnalyticDatum(edge))
        .expect("EdgeAnalyticDatum answers every edge");
    AnalyticDatum::from_wire(&wire).expect("EdgeAnalyticDatum answers with the record wire")
}

fn assert_on_z_line(origin: [f64; 3], what: &str) {
    assert!(
        origin[0].abs() < LIN_TOL && origin[1].abs() < LIN_TOL,
        "{what} must lie on the Z axis (x=y=0), got {origin:?}"
    );
}

fn assert_parallel_to(direction: [f64; 3], axis: usize, what: &str) {
    for (i, c) in direction.iter().enumerate() {
        let expected = if i == axis { 1.0 } else { 0.0 };
        assert!(
            (c.abs() - expected).abs() < DIR_TOL,
            "{what} must be parallel to world axis {axis}, got {direction:?}"
        );
    }
}

/// Find the unique face of `body` whose `FaceSurfaceKind` equals `kind`.
fn find_face_of_kind(
    kernel: &mut OcctKernel,
    body: GeometryHandleId,
    kind: &str,
) -> GeometryHandleId {
    let faces = kernel
        .extract_faces(body)
        .expect("extract_faces should succeed");
    faces
        .iter()
        .copied()
        .find(|id| {
            matches!(
                kernel.query(&GeometryQuery::FaceSurfaceKind(*id)),
                Ok(Value::String(ref s)) if s == kind
            )
        })
        .unwrap_or_else(|| panic!("no face of surface-kind {kind:?} found on body {body:?}"))
}

/// Find an edge of `body` whose `EdgeCurveKind` equals `kind`.
fn find_edge_of_kind(
    kernel: &mut OcctKernel,
    body: GeometryHandleId,
    kind: &str,
) -> GeometryHandleId {
    let edges = kernel
        .extract_edges(body)
        .expect("extract_edges should succeed");
    edges
        .iter()
        .copied()
        .find(|id| {
            matches!(
                kernel.query(&GeometryQuery::EdgeCurveKind(*id)),
                Ok(Value::String(ref s)) if s == kind
            )
        })
        .unwrap_or_else(|| panic!("no edge of curve-kind {kind:?} found on body {body:?}"))
}

// ── Tests ────────────────────────────────────────────────────────────────────

/// A cylinder's lateral (`GeomAbs_Cylinder`) face answers `Cylinder`: its axis
/// is the +Z line through the origin and its radius is the construction radius.
#[test]
fn cylinder_side_face_answers_cylinder_with_radius() {
    let (mut kernel, cyl) = cylinder_kernel(0.01, 0.02);
    let side = find_face_of_kind(&mut kernel, cyl, "Cylinder");
    match face_datum(&mut kernel, side) {
        AnalyticDatum::Cylinder {
            origin,
            axis,
            radius,
        } => {
            assert_on_z_line(origin, "cylinder axis origin");
            assert_parallel_to(axis.components(), 2, "cylinder axis");
            assert!((radius - 0.01).abs() < RADIUS_TOL, "radius {radius}");
        }
        other => panic!("expected a Cylinder, got {other:?}"),
    }
}

/// A box's planar top face answers `Plane`: normal ∥ Z, origin on z = +side/2.
#[test]
fn box_planar_top_face_answers_plane() {
    let side = 0.010;
    let half = side / 2.0;
    let (mut kernel, body) = body_kernel(box_op(side));

    // All six faces of an axis-aligned box are planar; pick the +Z (top) face
    // by its centroid z ≈ +half.
    let faces = kernel
        .extract_faces(body)
        .expect("extract_faces should succeed");
    let top = faces
        .iter()
        .copied()
        .find(|id| {
            let Xyz { z, .. } =
                common::xyz_of(kernel.query(&GeometryQuery::Centroid(*id)), "Centroid");
            (z - half).abs() < 1e-6
        })
        .expect("box must have a +Z top face at z = +side/2");

    match face_datum(&mut kernel, top) {
        AnalyticDatum::Plane { origin, normal } => {
            assert_parallel_to(normal.components(), 2, "top-face normal");
            assert!(
                (origin[2] - half).abs() < LIN_TOL,
                "top-face plane origin must lie on z = +{half}, got {origin:?}"
            );
        }
        other => panic!("expected a Plane, got {other:?}"),
    }
}

/// A sphere's face answers `Sphere` with its centre and radius.
#[test]
fn sphere_face_answers_sphere_with_centre_and_radius() {
    let (mut kernel, sphere) = body_kernel(sphere_op(0.004));
    let face = find_face_of_kind(&mut kernel, sphere, "Sphere");
    match face_datum(&mut kernel, face) {
        AnalyticDatum::Sphere { centre, radius } => {
            assert!(
                centre.iter().all(|c| c.abs() < LIN_TOL),
                "sphere centre must be the origin, got {centre:?}"
            );
            assert!((radius - 0.004).abs() < RADIUS_TOL, "radius {radius}");
        }
        other => panic!("expected a Sphere, got {other:?}"),
    }
}

/// A torus face answers `Torus` with its axis and both radii. Before α the C++
/// classifier threw "non-analytic surface" here.
#[test]
fn torus_face_answers_torus_with_major_and_minor_radii() {
    let (mut kernel, torus) = body_kernel(torus_op(0.02, 0.005));
    let face = find_face_of_kind(&mut kernel, torus, "Torus");
    match face_datum(&mut kernel, face) {
        AnalyticDatum::Torus {
            origin,
            axis,
            major_radius,
            minor_radius,
        } => {
            assert_on_z_line(origin, "torus centre");
            assert_parallel_to(axis.components(), 2, "torus axis");
            assert!(
                (major_radius - 0.02).abs() < RADIUS_TOL,
                "major {major_radius}"
            );
            assert!(
                (minor_radius - 0.005).abs() < RADIUS_TOL,
                "minor {minor_radius}"
            );
        }
        other => panic!("expected a Torus, got {other:?}"),
    }
}

/// A revolved ellipse's face is a `GeomAbs_SurfaceOfRevolution`: it answers
/// `Unparameterized(Surface(Other))` rather than an error.
#[test]
fn surface_of_revolution_face_answers_unparameterized_other() {
    let (mut kernel, body) = revolved_ellipse_kernel();
    let side = find_face_of_kind(&mut kernel, body, "Other");
    assert_eq!(
        face_datum(&mut kernel, side),
        AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::Other))
    );
}

/// A straight edge answers `Line`. The fixture edge runs (0,0,0)→(10mm,0,0).
#[test]
fn straight_edge_answers_line() {
    let mut kernel = OcctKernel::new();
    let edge = kernel.store_edge_for_test();
    match edge_datum(&mut kernel, edge) {
        AnalyticDatum::Line { origin, direction } => {
            assert!(
                origin[1].abs() < LIN_TOL && origin[2].abs() < LIN_TOL,
                "line origin must lie on the X axis (y=z=0), got {origin:?}"
            );
            assert_parallel_to(direction.components(), 0, "line direction");
        }
        other => panic!("expected a Line, got {other:?}"),
    }
}

/// A cylinder's rim answers `Circle`: centred on the Z axis, axis ∥ Z, and
/// carrying the cylinder's radius.
#[test]
fn circular_edge_answers_circle_with_radius() {
    let (mut kernel, cyl) = cylinder_kernel(0.003, 0.010);
    let circle = find_edge_of_kind(&mut kernel, cyl, "Circle");
    match edge_datum(&mut kernel, circle) {
        AnalyticDatum::Circle {
            centre,
            axis,
            radius,
        } => {
            assert_on_z_line(centre, "circle centre");
            assert_parallel_to(axis.components(), 2, "circle axis");
            assert!((radius - 0.003).abs() < RADIUS_TOL, "radius {radius}");
        }
        other => panic!("expected a Circle, got {other:?}"),
    }
}

// ── Vocabulary alignment ─────────────────────────────────────────────────────

/// The eight bodies whose every face and edge the alignment tests visit.
fn alignment_bodies() -> Vec<(&'static str, (OcctKernel, GeometryHandleId))> {
    vec![
        ("cylinder", cylinder_kernel(0.003, 0.010)),
        ("box", body_kernel(box_op(0.01))),
        ("sphere", body_kernel(sphere_op(0.004))),
        ("cone", body_kernel(cone_op())),
        ("torus", body_kernel(torus_op(0.02, 0.005))),
        ("revolved rectangle", revolved_rectangle_kernel()),
        ("revolved ellipse", revolved_ellipse_kernel()),
        ("loft", lofted_kernel()),
    ]
}

/// The alignment bodies reach a freeform kind on each side, past the five
/// elementary surfaces and two conics: a misordered BSpline entry in the C++
/// switch or name table would otherwise go unvisited.
#[test]
fn alignment_bodies_cover_a_bspline_face_and_a_bspline_edge() {
    let mut surfaces = Vec::new();
    let mut curves = Vec::new();
    for (_, (mut kernel, body)) in alignment_bodies() {
        for face in kernel.extract_faces(body).expect("extract_faces") {
            surfaces.push(face_datum(&mut kernel, face).form());
        }
        for edge in kernel.extract_edges(body).expect("extract_edges") {
            if let Ok(wire) = kernel.query(&GeometryQuery::EdgeAnalyticDatum(edge)) {
                curves.push(AnalyticDatum::from_wire(&wire).expect("decodes").form());
            }
        }
    }
    assert!(
        surfaces.contains(&DatumForm::Surface(FaceSurfaceKind::BSplineSurface)),
        "{surfaces:?}"
    );
    assert!(
        curves.contains(&DatumForm::Curve(EdgeCurveKind::BSplineCurve)),
        "{curves:?}"
    );
}

/// For every face, the analytic record's form is the `FaceSurfaceKind` query's
/// answer: the C++ kind byte and the C++ kind name come from one switch.
#[test]
fn face_analytic_form_equals_face_surface_kind_on_every_face() {
    for (name, (mut kernel, body)) in alignment_bodies() {
        let faces = kernel.extract_faces(body).expect("extract_faces");
        assert!(!faces.is_empty(), "{name} has faces");
        for face in faces {
            let kind = match kernel.query(&GeometryQuery::FaceSurfaceKind(face)) {
                Ok(Value::String(s)) => FaceSurfaceKind::try_from_str(&s)
                    .unwrap_or_else(|s| panic!("{name}: unknown surface kind {s:?}")),
                other => panic!("{name}: FaceSurfaceKind answered {other:?}"),
            };
            assert_eq!(
                face_datum(&mut kernel, face).form(),
                DatumForm::Surface(kind),
                "{name}: face {face:?}"
            );
        }
    }
}

/// For every edge, the analytic record's form is the `EdgeCurveKind` query's
/// answer. An edge both queries refuse alike (a degenerate pole edge with no
/// 3D curve) is skipped; one refusing and the other answering is a failure.
#[test]
fn edge_analytic_form_equals_edge_curve_kind_on_every_edge() {
    for (name, (mut kernel, body)) in alignment_bodies() {
        let edges = kernel.extract_edges(body).expect("extract_edges");
        assert!(!edges.is_empty(), "{name} has edges");
        for edge in edges {
            let kind = kernel.query(&GeometryQuery::EdgeCurveKind(edge));
            let datum = kernel.query(&GeometryQuery::EdgeAnalyticDatum(edge));
            match (kind, datum) {
                (Ok(Value::String(s)), Ok(wire)) => {
                    let kind = EdgeCurveKind::try_from_str(&s)
                        .unwrap_or_else(|s| panic!("{name}: unknown curve kind {s:?}"));
                    let datum = AnalyticDatum::from_wire(&wire)
                        .unwrap_or_else(|e| panic!("{name}: edge {edge:?}: {e}"));
                    assert_eq!(
                        datum.form(),
                        DatumForm::Curve(kind),
                        "{name}: edge {edge:?}"
                    );
                }
                (Err(_), Err(_)) => {}
                (kind, datum) => panic!(
                    "{name}: edge {edge:?}: EdgeCurveKind {kind:?} vs EdgeAnalyticDatum {datum:?}"
                ),
            }
        }
    }
}

// ── ShapeLocalTolerance ──────────────────────────────────────────────────────

/// Assert a `Value` is a small, strictly-positive LENGTH-dimensioned scalar —
/// the shape of a clean sub-shape's `BRep_Tool::Tolerance` (a positive modelling
/// tolerance at/near OCCT's `Precision::Confusion()` ~1e-7 m, far below 1 mm).
/// This feeds the feature-datum dedup tolerance `max(floor, localTol(A), localTol(B))`.
fn assert_length_small_positive(v: &Value) {
    match v {
        Value::Scalar { si_value, dimension } => {
            assert_eq!(
                *dimension,
                DimensionVector::LENGTH,
                "local tolerance must be a LENGTH-dimensioned scalar, got dimension {dimension:?}"
            );
            assert!(
                *si_value > 0.0 && *si_value < 1e-3,
                "clean-primitive local tolerance must be small + positive (0 < t < 1 mm), got {si_value}"
            );
        }
        other => panic!("expected a LENGTH Value::Scalar local tolerance, got {other:?}"),
    }
}

/// A clean cylinder side face's local modelling tolerance
/// (`GeometryQuery::ShapeLocalTolerance`) is a small positive `Value` Length.
#[test]
fn cylinder_side_face_local_tolerance_is_small_positive_length() {
    let (mut kernel, cyl) = cylinder_kernel(0.003, 0.010);
    let side = find_face_of_kind(&mut kernel, cyl, "Cylinder");

    let tol = kernel
        .query(&GeometryQuery::ShapeLocalTolerance(side))
        .expect("ShapeLocalTolerance on a clean cylindrical face should succeed");

    assert_length_small_positive(&tol);
}

/// A clean straight edge's local modelling tolerance is a small positive
/// `Value` Length too (the query covers faces *and* edges).
#[test]
fn straight_edge_local_tolerance_is_small_positive_length() {
    let mut kernel = OcctKernel::new();
    let edge = kernel.store_edge_for_test();

    let tol = kernel
        .query(&GeometryQuery::ShapeLocalTolerance(edge))
        .expect("ShapeLocalTolerance on a clean straight edge should succeed");

    assert_length_small_positive(&tol);
}
