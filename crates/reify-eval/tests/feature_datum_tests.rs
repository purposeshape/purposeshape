//! Feature → datum *bundle* tests (geometric-relations ε, step-11).
//!
//! Exercises [`reify_eval::feature_datum::feature_datum_bundle`] — the function
//! that gathers a realized feature's datum candidates from the **union** of
//!
//!   * **analytic classification** — per sub-face / sub-edge
//!     `FaceAnalyticDatum` / `EdgeAnalyticDatum` kernel queries, and
//!   * **construction-history datum-traits** — `Revolve → Axis`,
//!     `Extrude → Direction`,
//!
//! then deduplicates each projection group by geometric equivalence (design
//! §2.3). These tests drive the function directly with a staged
//! [`MockGeometryKernel`] (no engine build needed) plus an explicit
//! [`SweptKind`] standing in for the realization's recovered construction
//! history; the kernel-end-to-end `cylinder.axis` projection over real OCCT
//! geometry is the concern of the later eval / example steps (15 / 17).
//!
//! ## Construction-history source (deviation note)
//!
//! The revolution axis / extrusion direction *geometry* is NOT carried by the
//! `TopologyAttributeTable` / `AttributeHistory` (those record only role
//! markers — `RevolvedFace`, `Cap`, `Side`). The post-build source that
//! actually carries the axis origin/direction is the
//! [`SweptKindTable`](reify_eval::SweptKindTable) (`SweptKind::Revolve { axis_origin,
//! axis_dir, .. }` / `SweptKind::Extrude { axis, .. }`), recovered from the
//! `GeometryOp` stream at realization time. `feature_datum_bundle` therefore
//! takes the recovered [`SweptKind`] as its construction-history input — a
//! faithful realization of the plan's "Revolve→Axis / Extrude→Direction"
//! contract via the table that genuinely holds that geometry.

use reify_core::{DiagnosticCode, Severity};
use reify_eval::feature_datum::{
    Datum, FeatureDatumBundle, feature_datum_bundle, feature_datum_projection,
};
use reify_eval::{ExtrudeSpan, SweptKind};
use reify_ir::datum_projection::FeatureDatumMember;
use reify_ir::{
    AnalyticDatum, DatumAttrs, DatumForm, EdgeCurveKind, FaceSurfaceKind, GeometryHandleId, Value,
};
use reify_test_support::MockGeometryKernel;
use reify_test_support::quantities::metres;

/// A unit direction built through its only constructor.
fn unit(v: [f64; 3]) -> reify_ir::UnitVec3 {
    reify_ir::UnitVec3::from_vector(v).expect("test direction is non-degenerate")
}

/// A circular edge's kernel answer: centre, axis direction and radius.
fn circle_datum(centre: [f64; 3], axis: [f64; 3], radius: f64) -> AnalyticDatum {
    AnalyticDatum::Circle {
        centre,
        axis: unit(axis),
        radius,
    }
}

/// A straight edge's kernel answer: a point on the line and its direction.
fn line_datum(origin: [f64; 3], direction: [f64; 3]) -> AnalyticDatum {
    AnalyticDatum::Line {
        origin,
        direction: unit(direction),
    }
}

/// A planar face's kernel answer: a point on the plane and its normal.
fn plane_datum(origin: [f64; 3], normal: [f64; 3]) -> AnalyticDatum {
    AnalyticDatum::Plane {
        origin,
        normal: unit(normal),
    }
}

/// The kernel's answer for a face whose surface has no family
/// (`GeomAbs_SurfaceOfRevolution`, a BSpline, …).
fn unparameterized_surface() -> AnalyticDatum {
    AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::Other))
}

/// Assert a `Datum::Axis` is coaxial with the world Z axis: origin on the Z
/// line (x ≈ y ≈ 0) and direction parallel to ±Z (|z| ≈ 1, x ≈ y ≈ 0).
fn assert_axis_is_z_line(d: &Datum) {
    match d {
        Datum::Axis {
            origin, direction, ..
        } => {
            let direction = direction.components();
            assert!(
                origin[0].abs() < 1e-9 && origin[1].abs() < 1e-9,
                "surviving axis origin must lie on the world Z line, got {origin:?}"
            );
            assert!(
                direction[0].abs() < 1e-9
                    && direction[1].abs() < 1e-9
                    && (direction[2].abs() - 1.0).abs() < 1e-9,
                "surviving axis direction must be parallel to ±Z, got {direction:?}"
            );
        }
        other => panic!("expected a Datum::Axis, got {other:?}"),
    }
}

/// A revolved body's feature → datum bundle gathers axis candidates from BOTH
/// the analytic end-arc edges AND the construction-history Revolve trait, and
/// dedups them to **exactly one** Axis (B8's dedup, in miniature).
///
/// Staging models a revolve about the world Z axis:
///   * side face — answers `Unparameterized(Surface(Other))`, a form with no
///     lattice datum, so it contributes no analytic axis (the non-analytic-tail
///     case the history trait exists to cover);
///   * two cap faces — planar, `z = ±h`, opposite parallel planes;
///   * two end-arc edges — `GeomAbs_Circle`, axis on Z with OPPOSITE direction
///     sense (the load-bearing sign-insensitive merge);
///   * construction history — `SweptKind::Revolve` about Z.
///
/// All three axis candidates (two analytic arcs ±Z + one history Z) are
/// coaxial → dedup → 1. The two caps are distinct parallel planes → 2.
#[test]
fn revolved_cylinder_bundle_unions_analytic_and_history_to_one_axis() {
    let feature = GeometryHandleId(1);
    let side_face = GeometryHandleId(10);
    let cap_top = GeometryHandleId(11);
    let cap_bottom = GeometryHandleId(12);
    let arc_top = GeometryHandleId(20);
    let arc_bottom = GeometryHandleId(21);

    let h = 0.005; // 5 mm half-height

    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![side_face, cap_top, cap_bottom])
        .with_extracted_edges(feature, vec![arc_top, arc_bottom])
        // side_face: a form with no lattice datum → no analytic candidate.
        .with_face_analytic_datum_result(side_face, unparameterized_surface())
        .with_face_analytic_datum_result(cap_top, plane_datum([0.0, 0.0, h], [0.0, 0.0, 1.0]))
        .with_face_analytic_datum_result(cap_bottom, plane_datum([0.0, 0.0, -h], [0.0, 0.0, 1.0]))
        // Two end-arc circles: coaxial on Z with OPPOSITE direction sense.
        .with_edge_analytic_datum_result(
            arc_top,
            circle_datum([0.0, 0.0, h], [0.0, 0.0, 1.0], 0.02),
        )
        .with_edge_analytic_datum_result(
            arc_bottom,
            circle_datum([0.0, 0.0, -h], [0.0, 0.0, -1.0], 0.02),
        );

    let history = SweptKind::Revolve {
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: 2.0 * std::f64::consts::PI,
        profile: GeometryHandleId(0),
    };

    let bundle = feature_datum_bundle(feature, &mut kernel, Some(&history));

    assert_eq!(
        bundle.axes.len(),
        1,
        "analytic end-arc axes (±Z) ∪ the Revolve-history axis must dedup to \
         exactly ONE coaxial axis; got {:?}",
        bundle.axes
    );
    assert_axis_is_z_line(&bundle.axes[0]);

    // The two caps are distinct parallel planes (z = +h, z = -h) → not merged.
    assert_eq!(
        bundle.planes.len(),
        2,
        "the two opposite cap planes are parallel-but-offset and must NOT merge; \
         got {:?}",
        bundle.planes
    );
    assert!(
        bundle.directions.is_empty(),
        "a revolve contributes no Direction trait; got {:?}",
        bundle.directions
    );
}

/// A revolved cylinder exposes a LATERAL SEAM edge (`GeomAbs_Line`, parallel
/// to the revolution axis but offset by the cylinder's radius), which the
/// kernel's `EdgeAnalyticDatum` answers as a `Line` — geometrically a
/// DIFFERENT infinite line, which cannot merge coaxially with the revolution
/// axis. The bundle skips every edge whose answer is a `Line`, so only the two
/// arc circles + the `Revolve` construction-history axis contribute,
/// deduplicating to **exactly one** Z axis.
///
/// Staging adds a third extracted edge `seam_line` answering a `Line` parallel
/// to Z but offset 20 mm to the right.
#[test]
fn revolved_cylinder_bundle_with_seam_line_dedups_to_one_axis() {
    let feature = GeometryHandleId(1);
    let arc_top = GeometryHandleId(20);
    let arc_bottom = GeometryHandleId(21);
    let seam_line = GeometryHandleId(22); // lateral seam — must be filtered

    let h = 0.005_f64; // 5 mm half-height
    let r = 0.020_f64; // 20 mm cylinder radius

    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![])
        .with_extracted_edges(feature, vec![arc_top, arc_bottom, seam_line])
        // Two end-arc circles: coaxial on Z with opposite direction sense.
        .with_edge_analytic_datum_result(
            arc_top,
            circle_datum([0.0, 0.0, h], [0.0, 0.0, 1.0], 0.02),
        )
        .with_edge_analytic_datum_result(
            arc_bottom,
            circle_datum([0.0, 0.0, -h], [0.0, 0.0, -1.0], 0.02),
        )
        // Seam edge: GeomAbs_Line parallel to Z but offset by the radius —
        // a genuinely non-coaxial infinite line (perp distance = 20 mm ≫ tol).
        .with_edge_analytic_datum_result(seam_line, line_datum([r, 0.0, 0.0], [0.0, 0.0, 1.0]));

    let history = SweptKind::Revolve {
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: 2.0 * std::f64::consts::PI,
        profile: GeometryHandleId(0),
    };

    let bundle = feature_datum_bundle(feature, &mut kernel, Some(&history));

    assert_eq!(
        bundle.axes.len(),
        1,
        "the lateral seam-line edge (GeomAbs_Line, offset by radius) must NOT \
         contribute an axis candidate; only the two arc circles + the Revolve \
         history should dedup to one Z axis; got {:?}",
        bundle.axes
    );
    assert_axis_is_z_line(&bundle.axes[0]);
}

/// An extruded solid's feature → datum bundle includes an
/// `Extrude → Direction` construction-history trait.
///
/// Staging isolates the history path: the feature exposes no analytic
/// sub-shapes (empty face / edge extraction), so the only bundle contribution
/// is the `SweptKind::Extrude` direction (+Z). Pins that the bundle surfaces
/// the extrusion direction as a first-class `Datum::Direction`.
#[test]
fn extruded_solid_bundle_includes_extrude_direction_trait() {
    let feature = GeometryHandleId(2);

    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![])
        .with_extracted_edges(feature, vec![]);

    let history = SweptKind::Extrude {
        axis: [0.0, 0.0, 1.0],
        length: metres(0.01),
        span: ExtrudeSpan::OneSided,
        profile: GeometryHandleId(0),
    };

    let bundle = feature_datum_bundle(feature, &mut kernel, Some(&history));

    assert_eq!(
        bundle.directions.len(),
        1,
        "an extruded solid's bundle must include exactly one Extrude→Direction \
         trait; got {:?}",
        bundle.directions
    );
    match &bundle.directions[0] {
        Datum::Direction { direction } => {
            let direction = direction.components();
            assert!(
                direction[0].abs() < 1e-9
                    && direction[1].abs() < 1e-9
                    && (direction[2] - 1.0).abs() < 1e-9,
                "extrusion direction must be +Z, got {direction:?}"
            );
        }
        other => panic!("expected a Datum::Direction, got {other:?}"),
    }
    assert!(
        bundle.axes.is_empty() && bundle.planes.is_empty() && bundle.points.is_empty(),
        "extrude bundle (no analytic sub-shapes staged) must carry only the \
         Direction trait; got axes={:?} planes={:?} points={:?}",
        bundle.axes,
        bundle.planes,
        bundle.points
    );
}

// ─── Feature → datum PROJECTION (step-15) ─────────────────────────────────────
//
// `feature_datum_projection(bundle, member, diags)` is the resolve-time refinement
// step the `feature.<proj>` eval performs over a realized feature's deduplicated
// [`FeatureDatumBundle`] (geometric-relations ε, design §7.2): it selects the
// projection group named by `member` (`axis` / `plane` / `point` / `dir`) and
//
//   * **exactly one** datum in the group ⇒ returns that datum as its runtime
//     `Value` (the unambiguous arm of the `Axis | Axis?` refinement), with NO
//     diagnostic; or
//   * **zero or many** ⇒ the ambiguous arm: pushes a select-a-subfeature
//     diagnostic (`DiagnosticCode::FeatureDatumAmbiguous`, `Severity::Error` —
//     a user-actionable resolve-time ambiguity, mirroring the fillet
//     empty-selection precedent) and returns `Value::Undef`.
//
// These tests drive the projection directly over bundles built by
// `feature_datum_bundle` with a staged [`MockGeometryKernel`] (+ optional
// [`SweptKind`] history), exercising BOTH arms of the refinement. The
// receiver-resolution wiring (`feature.axis` member-access → feature handle →
// bundle) is the concern of the end-to-end `.ri` example step (17 / 18); here we
// pin the select-one-or-diagnose core the eval depends on.

/// Assert a `Value::Axis` lies on the world Z line: origin x ≈ y ≈ 0 and
/// direction parallel to ±Z (|z| ≈ 1, x ≈ y ≈ 0) — the runtime-`Value` analogue
/// of [`assert_axis_is_z_line`].
fn assert_value_axis_is_z_line(v: &Value) {
    match v {
        Value::Axis { origin, direction } => {
            let o = match origin.as_ref() {
                Value::Point(c) if c.len() == 3 => [
                    c[0].as_f64().expect("axis origin x is numeric"),
                    c[1].as_f64().expect("axis origin y is numeric"),
                    c[2].as_f64().expect("axis origin z is numeric"),
                ],
                other => panic!("axis origin must be a 3-component Point, got {other:?}"),
            };
            let d = match direction.as_ref() {
                Value::Direction(u) => u.components(),
                other => panic!("axis direction must be a Direction, got {other:?}"),
            };
            assert!(
                o[0].abs() < 1e-9 && o[1].abs() < 1e-9,
                "projected axis origin must lie on the world Z line, got {o:?}"
            );
            assert!(
                d[0].abs() < 1e-9 && d[1].abs() < 1e-9 && (d[2].abs() - 1.0).abs() < 1e-9,
                "projected axis direction must be parallel to ±Z, got {d:?}"
            );
        }
        other => panic!("expected Value::Axis, got {other:?}"),
    }
}

/// Build the revolved cylinder's feature → datum bundle (the staging of
/// `revolved_cylinder_bundle_unions_analytic_and_history_to_one_axis`): the
/// analytic end-arc axes (±Z) ∪ the `Revolve`-history axis dedup to exactly ONE
/// coaxial Z axis. Factored so the projection test reuses the same realized-feature
/// fixture the bundle test pins.
fn revolved_cylinder_bundle() -> reify_eval::feature_datum::FeatureDatumBundle {
    let feature = GeometryHandleId(1);
    let side_face = GeometryHandleId(10);
    let cap_top = GeometryHandleId(11);
    let cap_bottom = GeometryHandleId(12);
    let arc_top = GeometryHandleId(20);
    let arc_bottom = GeometryHandleId(21);

    let h = 0.005; // 5 mm half-height

    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![side_face, cap_top, cap_bottom])
        .with_extracted_edges(feature, vec![arc_top, arc_bottom])
        .with_face_analytic_datum_result(side_face, unparameterized_surface())
        .with_face_analytic_datum_result(cap_top, plane_datum([0.0, 0.0, h], [0.0, 0.0, 1.0]))
        .with_face_analytic_datum_result(cap_bottom, plane_datum([0.0, 0.0, -h], [0.0, 0.0, 1.0]))
        .with_edge_analytic_datum_result(
            arc_top,
            circle_datum([0.0, 0.0, h], [0.0, 0.0, 1.0], 0.02),
        )
        .with_edge_analytic_datum_result(
            arc_bottom,
            circle_datum([0.0, 0.0, -h], [0.0, 0.0, -1.0], 0.02),
        );

    let history = SweptKind::Revolve {
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: 2.0 * std::f64::consts::PI,
        profile: GeometryHandleId(0),
    };

    feature_datum_bundle(feature, &mut kernel, Some(&history))
}

/// The unambiguous arm: a realized revolved cylinder's bundle carries exactly one
/// axis datum, so `cyl.axis` projects to that single `Value::Axis` (≈ the
/// revolution axis) with no diagnostic. This is B8's refinement in miniature.
#[test]
fn cylinder_axis_projection_resolves_to_single_axis() {
    let bundle = revolved_cylinder_bundle();
    // Precondition the projection relies on (already pinned by the bundle test).
    assert_eq!(bundle.axes.len(), 1, "fixture must dedup to one axis");

    let mut diagnostics = Vec::new();
    let projected = feature_datum_projection(&bundle, FeatureDatumMember::Axis, &mut diagnostics);

    assert_value_axis_is_z_line(&projected);
    assert!(
        diagnostics.is_empty(),
        "an unambiguous feature.axis must emit no diagnostic; got {diagnostics:?}"
    );
}

/// The ambiguous arm: a plate with two holes exposes two non-coaxial hole
/// rims, so its bundle carries two axis candidates (its straight edges add
/// none). `plate.axis` cannot refine to a single `Axis`, so the projection
/// emits a select-a-subfeature diagnostic (`FeatureDatumAmbiguous`,
/// `Severity::Error`) and evaluates to `Value::Undef`.
#[test]
fn two_hole_plate_axis_projection_is_ambiguous_select_a_subfeature() {
    let feature = GeometryHandleId(3);
    let (edge_x, edge_y) = (GeometryHandleId(30), GeometryHandleId(31));
    let (rim_a, rim_b) = (GeometryHandleId(32), GeometryHandleId(33));

    // Two straight plate edges (no candidate) and two hole rims on parallel
    // but offset axes. No construction history.
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![])
        .with_extracted_edges(feature, vec![edge_x, edge_y, rim_a, rim_b])
        .with_edge_analytic_datum_result(edge_x, line_datum([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]))
        .with_edge_analytic_datum_result(edge_y, line_datum([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]))
        .with_edge_analytic_datum_result(
            rim_a,
            circle_datum([0.01, 0.01, 0.0], [0.0, 0.0, 1.0], 0.002),
        )
        .with_edge_analytic_datum_result(
            rim_b,
            circle_datum([0.03, 0.01, 0.0], [0.0, 0.0, 1.0], 0.002),
        );

    let bundle = feature_datum_bundle(feature, &mut kernel, None);
    // Precondition: the two rims are distinct axes (no over-merge), and the
    // straight edges contribute none.
    assert_eq!(
        bundle.axes.len(),
        2,
        "fixture must expose two non-coaxial axis candidates; got {:?}",
        bundle.axes
    );

    let mut diagnostics = Vec::new();
    let projected = feature_datum_projection(&bundle, FeatureDatumMember::Axis, &mut diagnostics);

    assert_eq!(
        projected,
        Value::Undef,
        "an ambiguous feature.axis must evaluate to Undef"
    );
    let ambiguous: Vec<_> = diagnostics
        .iter()
        .filter(|d| {
            d.severity == Severity::Error && d.code == Some(DiagnosticCode::FeatureDatumAmbiguous)
        })
        .collect();
    assert_eq!(
        ambiguous.len(),
        1,
        "an ambiguous feature.axis must emit exactly one FeatureDatumAmbiguous \
         (select-a-subfeature) error; got {diagnostics:?}"
    );
}

/// A degenerate (zero) sweep direction is no datum: it never enters the bundle,
/// so the projection reports the missing datum as a coded `FeatureDatumAmbiguous`
/// error rather than resolving to a silent, uncoded `Undef` (or, for an axis, an
/// `Axis` carrier whose direction is `Undef`).
#[test]
fn degenerate_sweep_direction_is_no_datum_and_projects_a_coded_error() {
    let feature = GeometryHandleId(4);
    let histories = [
        (
            FeatureDatumMember::Axis,
            SweptKind::Revolve {
                axis_origin: [0.0, 0.0, 0.0],
                axis_dir: [0.0, 0.0, 0.0],
                angle_rad: 2.0 * std::f64::consts::PI,
                profile: GeometryHandleId(0),
            },
        ),
        (
            FeatureDatumMember::Dir,
            SweptKind::Extrude {
                axis: [0.0, 0.0, 0.0],
                length: metres(0.01),
                span: ExtrudeSpan::OneSided,
                profile: GeometryHandleId(0),
            },
        ),
    ];
    for (member, history) in histories {
        let mut kernel = MockGeometryKernel::new()
            .with_extracted_faces(feature, vec![])
            .with_extracted_edges(feature, vec![]);
        let bundle = feature_datum_bundle(feature, &mut kernel, Some(&history));
        assert!(
            bundle.axes.is_empty() && bundle.directions.is_empty(),
            "a zero sweep direction must contribute no datum; got {bundle:?}"
        );

        let mut diagnostics = Vec::new();
        let projected = feature_datum_projection(&bundle, member, &mut diagnostics);
        let name = member.as_str();
        assert_eq!(projected, Value::Undef, "feature.{name}");
        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Error
                && d.code == Some(DiagnosticCode::FeatureDatumAmbiguous)),
            "feature.{name} over a zero sweep direction must emit a coded error; \
             got {diagnostics:?}"
        );
    }
}

// ─── B8 end-to-end over REAL OCCT geometry (step-17 / step-18) ────────────────
//
// The worked-example boundary test (PRD §7.2 / design §2.2): the
// `examples/geometric_relations/feature_datum_axis.ri` cylinder is built by
// revolving a rectangle 360° about a known axis through a real OCCT kernel, and
// `cyl.axis` must refine to EXACTLY ONE `Value::Axis` equal to that revolution
// axis within dedup tolerance — no select-a-subfeature ambiguity.
//
// This is the OCCT-backed half of the example test; the OCCT-free compile-clean
// half is `crates/reify-compiler/tests/feature_datum_axis_example_tests.rs`. It
// lives HERE (not the compiler crate) because realizing the revolve needs an
// OCCT engine and reify-compiler is intentionally not an OCCT-touching crate
// (scripts/occt-touching-crates.txt); see esc-4385-134.

/// Absolute path to the B8 example, resolved from this crate's manifest dir.
fn feature_datum_axis_example() -> std::path::PathBuf {
    reify_test_support::examples_corpus::examples_dir()
        .join("geometric_relations/feature_datum_axis.ri")
}

/// B8: `cyl.axis` over the realized revolved-rectangle cylinder resolves to
/// exactly one `Value::Axis` coaxial with the example's revolution axis (the
/// line through (-10 mm, 0, 0) along +Y), with no `FeatureDatumAmbiguous`
/// diagnostic. Drives the full source → compile → OCCT build → feature-datum
/// post-process path; the analytic end-arc circle axes ∪ the `Revolve` history
/// axis all dedup to the single revolution axis.
///
/// RED until step-18 creates the `.ri` fixture (panics on the missing read).
#[test]
fn feature_datum_axis_example_resolves_to_single_revolution_axis() {
    use reify_core::{ModulePath, Severity, ValueCellId};
    use reify_ir::ExportFormat;

    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!("skipping feature_datum_axis B8: OCCT not available");
        return;
    }

    let source = std::fs::read_to_string(feature_datum_axis_example()).expect(
        "failed to read examples/geometric_relations/feature_datum_axis.ri — \
         created by step-18",
    );

    let parsed = reify_syntax::parse(&source, ModulePath::single("feature_datum_axis"));
    assert!(
        parsed.errors.is_empty(),
        "parse errors: {:?}",
        parsed.errors
    );
    let compiled = reify_compiler::compile(&parsed);
    let compile_errors: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        compile_errors.is_empty(),
        "compile errors: {:#?}",
        compile_errors
    );

    let checker = reify_constraints::SimpleConstraintChecker;
    let mut planner = reify_geometry::SingleKernelHolder::new();
    planner.register_kernel(Box::new(reify_kernel_occt::OcctKernelHandle::spawn()));
    let mut engine = reify_eval::Engine::new(reify_eval::SolverPosture::SolverFree, Box::new(checker), Some(Box::new(planner)));
    let result = engine.build(&compiled, ExportFormat::Step);

    // No select-a-subfeature ambiguity for the unambiguous cylinder.
    let ambiguous: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeatureDatumAmbiguous))
        .collect();
    assert!(
        ambiguous.is_empty(),
        "cyl.axis over a revolved cylinder must be unambiguous, got: {ambiguous:?}"
    );

    // `let a : Axis = cyl.axis` resolves to exactly one Axis = the revolution axis.
    let cell = ValueCellId::new("Cyl", "a");
    let axis = result.values.get(&cell).unwrap_or_else(|| {
        panic!(
            "Cyl.a must resolve to a value (the projected revolution axis); \
             build diagnostics: {:?}",
            result.diagnostics
        )
    });

    // Known revolution axis: origin on the line {x = -10 mm, z = 0}, direction ±Y.
    const TOL: f64 = 1e-6; // 1 µm — within dedup tol; empirical values are exact.
    match axis {
        Value::Axis { origin, direction } => {
            let o = match origin.as_ref() {
                Value::Point(c) if c.len() == 3 => [
                    c[0].as_f64().expect("origin x numeric"),
                    c[1].as_f64().expect("origin y numeric"),
                    c[2].as_f64().expect("origin z numeric"),
                ],
                other => panic!("axis origin must be a 3-component Point, got {other:?}"),
            };
            let d = match direction.as_ref() {
                Value::Direction(u) => u.components(),
                other => panic!("axis direction must be a Direction, got {other:?}"),
            };
            // Direction parallel to ±Y (sign-insensitive coaxiality).
            assert!(
                d[0].abs() < TOL && d[2].abs() < TOL && (d[1].abs() - 1.0).abs() < TOL,
                "projected axis direction must be parallel to ±Y, got {d:?}"
            );
            // Origin lies on the revolution line {x = -0.01 m, z = 0} (y free).
            assert!(
                (o[0] - (-0.01)).abs() < TOL && o[2].abs() < TOL,
                "projected axis origin must lie on the line x=-10mm, z=0, got {o:?}"
            );
        }
        other => panic!("Cyl.a must be a Value::Axis, got {other:?}"),
    }
}

// ── Analytic attributes: the form → datum-lattice mapping (solver-unification α) ──
//
// The kernel answers each sub-shape with a typed `AnalyticDatum`; the bundle
// maps every family onto the lattice and keeps its attributes beside the datum
// (design §2.2's trait bundle, PRD §7.1 "Attributes, not kinds").

/// The bundle of a feature with one face, staged with `datum`.
fn one_face_bundle(datum: AnalyticDatum) -> FeatureDatumBundle {
    let feature = GeometryHandleId(1);
    let face = GeometryHandleId(10);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![face])
        .with_extracted_edges(feature, vec![])
        .with_face_analytic_datum_result(face, datum);
    feature_datum_bundle(feature, &mut kernel, None)
}

/// The bundle of a feature with one edge, staged with `datum`.
fn one_edge_bundle(datum: AnalyticDatum) -> FeatureDatumBundle {
    let feature = GeometryHandleId(1);
    let edge = GeometryHandleId(20);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![])
        .with_extracted_edges(feature, vec![edge])
        .with_edge_analytic_datum_result(edge, datum);
    feature_datum_bundle(feature, &mut kernel, None)
}

/// The one datum of `group`, or a panic naming the bundle.
fn only(group: &[Datum], bundle: &FeatureDatumBundle) -> Datum {
    match group {
        [d] => *d,
        _ => panic!("expected exactly one datum in the group, bundle {bundle:?}"),
    }
}

#[test]
fn cylinder_face_maps_to_an_axis_carrying_its_radius() {
    let bundle = one_face_bundle(AnalyticDatum::Cylinder {
        origin: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        radius: 0.003,
    });
    let axis = only(&bundle.axes, &bundle);
    assert_axis_is_z_line(&axis);
    assert_eq!(
        axis.attrs(),
        Some(DatumAttrs {
            radius: Some(0.003),
            ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cylinder))
        })
    );
}

#[test]
fn sphere_face_maps_to_a_point_carrying_its_radius() {
    let bundle = one_face_bundle(AnalyticDatum::Sphere {
        centre: [0.001, 0.002, 0.003],
        radius: 0.004,
    });
    let point = only(&bundle.points, &bundle);
    assert!(
        matches!(point, Datum::Point { position, .. } if position == [0.001, 0.002, 0.003]),
        "{point:?}"
    );
    assert_eq!(
        point.attrs(),
        Some(DatumAttrs {
            radius: Some(0.004),
            ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Sphere))
        })
    );
    assert!(
        bundle.axes.is_empty(),
        "a sphere has no axis datum: {bundle:?}"
    );
}

#[test]
fn cone_face_maps_to_an_axis_carrying_semi_angle_and_apex() {
    let bundle = one_face_bundle(AnalyticDatum::Cone {
        origin: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        semi_angle: 0.3,
        apex: [0.0, 0.0, 0.02],
    });
    let axis = only(&bundle.axes, &bundle);
    assert_axis_is_z_line(&axis);
    assert_eq!(
        axis.attrs(),
        Some(DatumAttrs {
            semi_angle: Some(0.3),
            apex: Some([0.0, 0.0, 0.02]),
            ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cone))
        })
    );
}

#[test]
fn circle_edge_maps_to_an_axis_carrying_its_radius() {
    let bundle = one_edge_bundle(AnalyticDatum::Circle {
        centre: [0.0, 0.0, 0.01],
        axis: unit([0.0, 0.0, -1.0]),
        radius: 0.0032,
    });
    let axis = only(&bundle.axes, &bundle);
    assert_axis_is_z_line(&axis);
    assert_eq!(
        axis.attrs(),
        Some(DatumAttrs {
            radius: Some(0.0032),
            ..DatumAttrs::of(DatumForm::Curve(EdgeCurveKind::Circle))
        })
    );
}

#[test]
fn ellipse_edge_maps_to_an_axis_carrying_major_as_radius_and_minor() {
    let bundle = one_edge_bundle(AnalyticDatum::Ellipse {
        centre: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        major_radius: 0.009,
        minor_radius: 0.004,
    });
    let axis = only(&bundle.axes, &bundle);
    assert_eq!(
        axis.attrs(),
        Some(DatumAttrs {
            radius: Some(0.009),
            minor_radius: Some(0.004),
            ..DatumAttrs::of(DatumForm::Curve(EdgeCurveKind::Ellipse))
        })
    );
}

#[test]
fn plane_face_carries_its_form_only() {
    let planes = one_face_bundle(AnalyticDatum::Plane {
        origin: [0.0, 0.0, 0.005],
        normal: unit([0.0, 0.0, 1.0]),
    });
    let plane = only(&planes.planes, &planes);
    assert_eq!(
        plane.attrs(),
        Some(DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Plane)))
    );
}

/// A straight edge is no symmetry axis: it contributes no candidate, and as a
/// lattice form it is not refused either.
#[test]
fn a_line_edge_contributes_no_candidate_and_no_refused_form() {
    let lines = one_edge_bundle(AnalyticDatum::Line {
        origin: [0.0, 0.0, 0.0],
        direction: unit([0.0, 0.0, 1.0]),
    });
    assert_eq!(lines, FeatureDatumBundle::default(), "{lines:?}");
}

/// The lattice has no toroidal row (design §2.2), and an unparameterized form
/// has no geometry: neither contributes a candidate.
#[test]
fn torus_and_unparameterized_faces_contribute_no_candidate() {
    let torus = one_face_bundle(AnalyticDatum::Torus {
        origin: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        major_radius: 0.02,
        minor_radius: 0.005,
    });
    let other = one_face_bundle(AnalyticDatum::Unparameterized(DatumForm::Surface(
        FaceSurfaceKind::Other,
    )));
    for bundle in [torus, other] {
        assert!(
            bundle.axes.is_empty()
                && bundle.planes.is_empty()
                && bundle.points.is_empty()
                && bundle.directions.is_empty(),
            "a refused form contributes no datum: {bundle:?}"
        );
    }
}

/// A construction-history axis has no analytic source, so no attributes.
#[test]
fn revolve_history_axis_carries_no_attributes() {
    let feature = GeometryHandleId(1);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![])
        .with_extracted_edges(feature, vec![]);
    let history = SweptKind::Revolve {
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        angle_rad: std::f64::consts::PI,
        profile: GeometryHandleId(0),
    };
    let bundle = feature_datum_bundle(feature, &mut kernel, Some(&history));
    let axis = only(&bundle.axes, &bundle);
    assert_axis_is_z_line(&axis);
    assert_eq!(axis.attrs(), None);
}

// ── Refused forms: W_DATUM_ATTRIBUTE_UNAVAILABLE (solver-unification α) ──────

/// The bundle of a torus-like feature: two staged toroidal faces and two
/// NON-coaxial circle edges (an equatorial and a meridian seam), so its
/// `.axis` group holds two candidates.
fn torus_like_bundle() -> FeatureDatumBundle {
    let feature = GeometryHandleId(1);
    let (face_a, face_b) = (GeometryHandleId(10), GeometryHandleId(11));
    let (equator, meridian) = (GeometryHandleId(20), GeometryHandleId(21));
    let torus = AnalyticDatum::Torus {
        origin: [0.0, 0.0, 0.0],
        axis: unit([0.0, 0.0, 1.0]),
        major_radius: 0.02,
        minor_radius: 0.005,
    };
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![face_a, face_b])
        .with_extracted_edges(feature, vec![equator, meridian])
        .with_face_analytic_datum_result(face_a, torus)
        .with_face_analytic_datum_result(face_b, torus)
        .with_edge_analytic_datum_result(
            equator,
            circle_datum([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.025),
        )
        .with_edge_analytic_datum_result(
            meridian,
            circle_datum([0.02, 0.0, 0.0], [0.0, 1.0, 0.0], 0.005),
        );
    feature_datum_bundle(feature, &mut kernel, None)
}

/// A refused form is recorded on the bundle once, however many sub-shapes
/// carry it.
#[test]
fn a_torus_face_is_recorded_as_a_refused_form_once() {
    let bundle = torus_like_bundle();
    assert_eq!(
        bundle.refused,
        vec![DatumForm::Surface(FaceSurfaceKind::Torus)],
        "{bundle:?}"
    );
}

/// A non-unique projection over a feature with a refused form reports the
/// ambiguity AND one coded warning naming the member and the form.
#[test]
fn an_ambiguous_projection_names_the_refused_torus_form() {
    let bundle = torus_like_bundle();
    let mut diagnostics = Vec::new();
    let value = feature_datum_projection(&bundle, FeatureDatumMember::Axis, &mut diagnostics);
    assert_eq!(value, Value::Undef);
    assert!(
        diagnostics.iter().any(|d| d.severity == Severity::Error
            && d.code == Some(DiagnosticCode::FeatureDatumAmbiguous)),
        "{diagnostics:?}"
    );
    let unavailable: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::DatumAttributeUnavailable))
        .collect();
    assert_eq!(unavailable.len(), 1, "{diagnostics:?}");
    assert_eq!(unavailable[0].severity, Severity::Warning);
    assert!(
        unavailable[0].message.contains("Torus") && unavailable[0].message.contains(".axis"),
        "{}",
        unavailable[0].message
    );
}

/// A refused form on a feature whose projection is unique stays quiet: an
/// unparameterized side face beside a unique axis.
#[test]
fn a_unique_projection_reports_no_refused_form() {
    let feature = GeometryHandleId(1);
    let side = GeometryHandleId(10);
    let arc = GeometryHandleId(20);
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![side])
        .with_extracted_edges(feature, vec![arc])
        .with_face_analytic_datum_result(
            side,
            AnalyticDatum::Unparameterized(DatumForm::Surface(FaceSurfaceKind::Other)),
        )
        .with_edge_analytic_datum_result(arc, circle_datum([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.02));
    let bundle = feature_datum_bundle(feature, &mut kernel, None);
    assert_eq!(
        bundle.refused,
        vec![DatumForm::Surface(FaceSurfaceKind::Other)]
    );
    let mut diagnostics = Vec::new();
    let value = feature_datum_projection(&bundle, FeatureDatumMember::Axis, &mut diagnostics);
    assert!(matches!(value, Value::Axis { .. }), "{value:?}");
    assert!(
        diagnostics
            .iter()
            .all(|d| d.code != Some(DiagnosticCode::DatumAttributeUnavailable)),
        "{diagnostics:?}"
    );
}

// ── Unclassified sub-shapes: a kernel fault is reported, not swallowed ───────

/// A sub-shape whose analytic-datum query errs, or whose answer does not
/// decode, is recorded on the bundle, and a non-unique projection names it in
/// its `FeatureDatumAmbiguous` error.
#[test]
fn a_failed_or_undecodable_classification_is_named_by_the_ambiguous_error() {
    let feature = GeometryHandleId(1);
    let (face, edge) = (GeometryHandleId(10), GeometryHandleId(20));
    // `face` has no staged answer, so its query errs; `edge` answers a value
    // that is no analytic-datum record.
    let mut kernel = MockGeometryKernel::new()
        .with_extracted_faces(feature, vec![face])
        .with_extracted_edges(feature, vec![edge])
        .with_query_result(edge, Value::String("not a datum record".into()));
    let bundle = feature_datum_bundle(feature, &mut kernel, None);
    assert_eq!(bundle.unclassified.len(), 2, "{bundle:?}");
    assert!(
        bundle.unclassified[0].starts_with("FaceAnalyticDatum(GeometryHandleId(10)): "),
        "{bundle:?}"
    );
    assert!(
        bundle.unclassified[1].starts_with("EdgeAnalyticDatum(GeometryHandleId(20)): "),
        "{bundle:?}"
    );

    let mut diagnostics = Vec::new();
    let value = feature_datum_projection(&bundle, FeatureDatumMember::Axis, &mut diagnostics);
    assert_eq!(value, Value::Undef);
    let ambiguous: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeatureDatumAmbiguous))
        .collect();
    assert_eq!(ambiguous.len(), 1, "{diagnostics:?}");
    assert!(
        ambiguous[0]
            .message
            .contains("2 sub-shapes the kernel could not classify"),
        "{}",
        ambiguous[0].message
    );
}
