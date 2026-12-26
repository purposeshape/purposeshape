//! Datum-anchored tolerance zones (GD&T zones ι, PRD
//! `docs/prds/v0_6/gdt-geometric-zones-and-containment.md`).
//!
//! `line_segment(axis, start, end)` turns a datum axis into the straight wire
//! γ's `zone_cylinder` / `zone_annulus` sweep, with endpoints
//! `origin + start·dir` and `origin + end·dir`. The K tests pin the lowering
//! and the build-time decode without a kernel; the T tests realize zones
//! anchored on projected feature datums through OCCT and check volume,
//! centroid and containment oracles. Expected points are computed from the
//! BUILT datum values, so a projected axis's direction sense is never
//! hard-coded.

// bootstrap-rung:allow — compiler/eval internals: asserts the CompiledGeometryOp lowering, the build-time probe decode and OCCT Engine::build output, none of which check_faithful produces (it stops after compiling); the faithful user-facing gate is reify-cli's cli_datum_anchored_zones.rs

use std::collections::HashMap;

use reify_compiler::{CompiledGeometryOp, CurveKind};
use reify_core::Diagnostic;
use reify_ir::{ExportFormat, GeometryOp, Value, ValueMap};
use reify_test_support::mesh_fixtures::assert_rel;
use reify_test_support::{
    collect_errors, bootstrap_compile_source_with_stdlib, bootstrap_parse_and_compile_with_stdlib,
};

const PI: f64 = std::f64::consts::PI;

fn structure_with(body: &str) -> String {
    format!("structure def S {{\n{body}\n}}\n")
}

/// The one `Curve` op that `source`'s structure `S` lowers to.
fn the_curve_op(compiled: &reify_compiler::CompiledModule) -> CompiledGeometryOp {
    let template = compiled
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("structure S should compile to a template");
    let curves: Vec<&CompiledGeometryOp> = template
        .realizations
        .iter()
        .flat_map(|r| r.operations.iter())
        .filter(|op| matches!(op, CompiledGeometryOp::Curve { .. }))
        .collect();
    assert_eq!(
        curves.len(),
        1,
        "expected exactly one Curve op, got {curves:#?}"
    );
    curves[0].clone()
}

/// Build `op` against an empty value environment through the public probe.
fn probe(op: &CompiledGeometryOp) -> (Result<GeometryOp, String>, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let result = reify_eval::geometry_op_characterization_probe::compile_geometry_op_probe(
        op,
        &ValueMap::new(),
        &[],
        &[],
        &HashMap::new(),
        &HashMap::new(),
        &mut diagnostics,
    );
    (result, diagnostics)
}

fn probe_line_segment(call: &str) -> (Result<GeometryOp, String>, Vec<Diagnostic>) {
    let compiled = bootstrap_parse_and_compile_with_stdlib(&structure_with(&format!("    let w = {call}")));
    probe(&the_curve_op(&compiled))
}

#[track_caller]
fn assert_point_near(actual: [f64; 3], expected: [f64; 3], tol: f64, what: &str) {
    for axis in 0..3 {
        assert!(
            (actual[axis] - expected[axis]).abs() <= tol,
            "{what}: component {axis} is {:?}, expected {:?} within {tol:e} m",
            actual,
            expected
        );
    }
}

// ─── Kernel-free: lowering and build-time decode ─────────────────────────────

#[test]
fn axis_form_lowers_to_one_line_segment_curve_named_axis_start_end() {
    let compiled = bootstrap_parse_and_compile_with_stdlib(&structure_with(
        "    let w = line_segment(axis_through(point3(1mm, 2mm, 3mm), point3(1mm, 2mm, 13mm)), 5mm, 25mm)",
    ));
    match the_curve_op(&compiled) {
        CompiledGeometryOp::Curve {
            kind: CurveKind::LineSegment,
            args,
        } => {
            let names: Vec<&str> = args.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["axis", "start", "end"]);
        }
        other => panic!("expected Curve(LineSegment), got {other:?}"),
    }
}

#[test]
fn axis_form_endpoints_are_origin_plus_signed_distances_along_the_datum() {
    let (result, diagnostics) = probe_line_segment(
        "line_segment(axis_through(point3(1mm, 2mm, 3mm), point3(1mm, 2mm, 13mm)), 5mm, 25mm)",
    );
    match result {
        Ok(GeometryOp::LineSegment {
            x1,
            y1,
            z1,
            x2,
            y2,
            z2,
        }) => {
            assert_point_near([x1, y1, z1], [0.001, 0.002, 0.008], 1e-12, "start point");
            assert_point_near([x2, y2, z2], [0.001, 0.002, 0.028], 1e-12, "end point");
        }
        other => panic!("expected Ok(LineSegment), got {other:?}; diagnostics: {diagnostics:?}"),
    }
}

#[test]
fn axis_form_rejects_a_non_axis_first_argument() {
    let (result, _) = probe_line_segment("line_segment(5mm, 0mm, 10mm)");
    let err = result.expect_err("a Length in the axis slot must not build");
    assert!(
        err.contains("line_segment") && err.contains("expected an Axis value"),
        "the rejection must name line_segment and the Axis expectation; got {err:?}"
    );
}

#[test]
fn axis_form_rejects_a_zero_length_segment() {
    let (result, _) = probe_line_segment("line_segment(axis_z(point3(0mm, 0mm, 0mm)), 10mm, 10mm)");
    let err = result.expect_err("start == end must not build");
    assert!(
        err.contains("line_segment") && err.contains("zero-length"),
        "the rejection must name line_segment and the zero-length segment; got {err:?}"
    );
}

#[test]
fn line_segment_with_two_arguments_names_both_forms() {
    let compiled = bootstrap_compile_source_with_stdlib(&structure_with(
        "    let w = line_segment(axis_z(point3(0mm, 0mm, 0mm)), 1mm)",
    ));
    let errors = collect_errors(&compiled.diagnostics);
    assert!(
        errors.iter().any(|d| {
            d.message.contains("line_segment() expects")
                && d.message.contains("got 2")
                && d.message.contains("line_segment(axis, start, end)")
                && d.message.contains("line_segment(x1, y1, z1, x2, y2, z2)")
        }),
        "arity 2 must be one arg-count Error naming both forms; got {errors:#?}"
    );
}

// ─── OCCT oracles: zones anchored on projected datums ────────────────────────

fn occt_engine() -> reify_eval::Engine {
    let mut planner = reify_geometry::SingleKernelHolder::new();
    planner.register_kernel(Box::new(reify_kernel_occt::OcctKernelHandle::spawn()));
    reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        Some(Box::new(planner)),
    )
}

/// Every value cell of `S`, built through OCCT with zero Error diagnostics.
fn build_cells(body: &str) -> HashMap<String, Value> {
    let compiled = bootstrap_parse_and_compile_with_stdlib(&structure_with(body));
    let result = occt_engine().build(&compiled, ExportFormat::Step);
    let errors = collect_errors(&result.diagnostics);
    assert!(errors.is_empty(), "unexpected build errors: {errors:#?}");
    result
        .values
        .iter()
        .filter(|(id, _)| id.entity == "S")
        .map(|(id, v)| (id.member.clone(), v.clone()))
        .collect()
}

fn cell<'a>(cells: &'a HashMap<String, Value>, name: &str) -> &'a Value {
    cells
        .get(name)
        .unwrap_or_else(|| panic!("no cell S.{name}; cells: {:?}", cells.keys()))
}

fn si(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected a numeric value, got {value:?}"))
}

fn point(value: &Value) -> [f64; 3] {
    match value {
        Value::Point(components) if components.len() == 3 => {
            [si(&components[0]), si(&components[1]), si(&components[2])]
        }
        other => panic!("expected a 3-component point, got {other:?}"),
    }
}

fn direction(value: &Value) -> [f64; 3] {
    reify_ir::decode_direction(value)
        .unwrap_or_else(|e| panic!("expected a direction, got {value:?}: {e:?}"))
        .components()
}

/// `(origin, unit direction)` of an Axis value.
fn axis(value: &Value) -> ([f64; 3], [f64; 3]) {
    match value {
        Value::Axis {
            origin,
            direction: dir,
        } => (point(origin), direction(dir)),
        other => panic!("expected an Axis value, got {other:?}"),
    }
}

/// `(origin, unit normal)` of a Plane value.
fn plane(value: &Value) -> ([f64; 3], [f64; 3]) {
    match value {
        Value::Plane { origin, normal } => (point(origin), direction(normal)),
        other => panic!("expected a Plane value, got {other:?}"),
    }
}

fn along(origin: [f64; 3], dir: [f64; 3], distance: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| origin[i] + dir[i] * distance)
}

/// Datum A: the projected axis of a journal lying along world X, so a zone
/// that ignored the datum would sit along world Z instead.
const JOURNAL_AND_DATUM_A: &str = "\
    let journal = translate(rotate(cylinder(10mm, 40mm), dir(0.0, 1.0, 0.0), 90deg), 0mm, 10mm, 5mm)
    let datum_a : Axis = journal.axis";

#[test]
fn position_zone_is_coaxial_with_an_oblique_datum_axis() {
    let cells = build_cells(&format!(
        "{JOURNAL_AND_DATUM_A}
    let pos = Position(tolerance_value: 2mm, feature: journal, datum_refs: datum_a, material_condition: MaterialCondition.RFS)
    let d = pos.datum_refs
    let zone = zone_cylinder(line_segment(pos.datum_refs, 40mm, 55mm), pos.tolerance_value)
    let v = volume(zone)
    let c = centroid(zone)"
    ));
    assert_eq!(
        cell(&cells, "d"),
        cell(&cells, "datum_a"),
        "the lattice datum must round-trip through datum_refs"
    );
    let (origin, dir) = axis(cell(&cells, "datum_a"));
    assert!(
        dir[0].abs() > 1.0 - 1e-9,
        "datum A must lie along world X for this oracle to discriminate; got {dir:?}"
    );
    assert_rel(
        si(cell(&cells, "v")),
        PI / 4.0 * 0.002_f64.powi(2) * 0.015,
        1e-6,
        "Ø2mm position zone over 15mm",
    );
    assert_point_near(
        point(cell(&cells, "c")),
        along(origin, dir, 0.0475),
        1e-7,
        "position-zone centroid on datum A at 47.5mm",
    );
}

/// `contains(zone, p)` for a pilot whose actual axis sits `offset_mm`
/// perpendicular to datum A, inside a Ø0.1mm zone anchored on A.
fn pilot_axis_in_position_zone(offset_mm: f64) -> bool {
    let cells = build_cells(&format!(
        "{JOURNAL_AND_DATUM_A}
    let pilot = translate(rotate(cylinder(5mm, 15mm), dir(0.0, 1.0, 0.0), 90deg), 40mm, {y}mm, 5mm)
    let pos = Position(tolerance_value: 0.1mm, feature: pilot, datum_refs: datum_a, material_condition: MaterialCondition.RFS)
    let zone = zone_cylinder(line_segment(pos.datum_refs, 40mm, 55mm), pos.tolerance_value)
    let p = pilot.axis.origin + pilot.axis.dir * 7.5mm
    let inside = contains(zone, p)",
        y = 10.0 + offset_mm
    ));
    match cell(&cells, "inside") {
        Value::Bool(inside) => *inside,
        other => panic!("contains() must yield a Bool, got {other:?}"),
    }
}

#[test]
fn position_zone_contains_an_axis_inside_tolerance_and_rejects_one_outside() {
    assert!(
        pilot_axis_in_position_zone(0.02),
        "a 0.02mm offset is inside the Ø0.1mm zone"
    );
    assert!(
        !pilot_axis_in_position_zone(0.2),
        "a 0.2mm offset is outside the Ø0.1mm zone"
    );
}

#[test]
fn runout_annulus_is_coaxial_with_the_datum_axis() {
    let cells = build_cells(&format!(
        "{JOURNAL_AND_DATUM_A}
    let zone = zone_annulus(line_segment(datum_a, 40mm, 55mm), 5mm, 1mm, 15mm)
    let v = volume(zone)
    let c = centroid(zone)"
    ));
    let (origin, dir) = axis(cell(&cells, "datum_a"));
    assert_rel(
        si(cell(&cells, "v")),
        2.0 * PI * 0.005 * 0.001 * 0.015,
        1e-2,
        "runout annulus R5mm w1mm over 15mm",
    );
    assert_point_near(
        point(cell(&cells, "c")),
        along(origin, dir, 0.0475),
        1e-6,
        "runout-annulus centroid on datum A at 47.5mm",
    );
}

/// Datum B is the top face of a plate tilted 30° about world Y, so a zone that
/// ran along world Z instead of datum B's normal would miss the centroid.
#[test]
fn orientation_zone_is_normal_to_a_projected_datum_plane() {
    let cells = build_cells(
        "    let plate = translate(rotate(box(40mm, 40mm, 5mm), dir(0.0, 1.0, 0.0), 30deg), 10mm, 0mm, 0mm)
    let datum_b : Plane = single(faces_by_normal(plate, dir(0.5, 0.0, 0.8660254), 1deg)).plane
    let o = point3(15mm, 5mm, 2.5mm)
    let perp_axis = axis_through(o, o + datum_b.normal * 1mm)
    let zone = zone_cylinder(line_segment(perp_axis, 0mm, 10mm), 2mm)
    let v = volume(zone)
    let c = centroid(zone)",
    );
    let (_, normal) = plane(cell(&cells, "datum_b"));
    assert!(
        normal[2].abs() < 0.9 && normal[0].abs() > 0.4,
        "datum B's normal must be oblique to world Z for this oracle to discriminate; got {normal:?}"
    );
    assert_rel(
        si(cell(&cells, "v")),
        PI / 4.0 * 0.002_f64.powi(2) * 0.010,
        1e-6,
        "Ø2mm orientation zone over 10mm",
    );
    assert_point_near(
        point(cell(&cells, "c")),
        along([0.015, 0.005, 0.0025], normal, 0.005),
        1e-7,
        "orientation-zone centroid 5mm along datum B's normal",
    );
}
