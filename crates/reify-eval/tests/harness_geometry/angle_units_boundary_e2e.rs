//! The in-process half of the angle-units §9 boundary gate
//! (`docs/prds/v0_6/angle-units-surface-convergence.md`, task 5796): rows B1
//! and B4 at both the compile and the eval layer, B2, B2b and B3, observed on
//! the emitted `GeometryOp`s of a mock-kernel build.
//!
//! The process-boundary twin, which reads `reify eval`'s exit code and stderr,
//! is `crates/reify-cli/tests/harness_cli_surface/angle_units_boundary_gate.rs`.

use reify_constraints::SimpleConstraintChecker;
use reify_core::units::ANGLE_MIGRATION_HINT;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval::{BuildScheduler, Engine, SolverPosture};
use reify_ir::{ExportFormat, GeometryOp};
use reify_test_support::{MockGeometryKernel, bootstrap_compile_source_with_stdlib};

/// What one lenient compile plus mock-kernel build of a fixture produced.
struct Built {
    compile: Vec<Diagnostic>,
    build: Vec<Diagnostic>,
    ops: Vec<GeometryOp>,
}

/// Compiles `source` LENIENTLY (compile errors are returned, not panicked on,
/// so the eval gate is still reached) and builds it against a mock kernel.
///
/// The mock answers every sub-shape extract with no sub-shapes. Without that
/// answer it has no topology fixture for a `box`, so primitive attribute
/// seeding emits a `topology-attribute seeding failed` Warning on every box
/// fixture. That Warning comes from the test double, not from the angle path.
///
/// `reify_test_support::build_against_mock_kernel` constructs its own bare
/// `MockGeometryKernel::new()` and takes no kernel, so it cannot carry that
/// extractor; hence this local copy of the engine wiring. The scheduler pin is
/// not redundant with the default: `Engine::new` reads `REIFY_BUILD_SCHEDULER`
/// from the process environment, and the pin keeps an inherited `legacy` from
/// changing what these rows measure.
fn build(source: &str) -> Built {
    let compiled = bootstrap_compile_source_with_stdlib(source);
    let kernel = MockGeometryKernel::new().with_topology_extractor(|_, _| Ok(Vec::new()));
    let ops_ref = kernel.operations_ref();
    let mut engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(kernel)),
    );
    engine.set_build_scheduler(BuildScheduler::UnifiedDag);
    let result = engine.build(&compiled, ExportFormat::Step);
    let ops = ops_ref
        .lock()
        .unwrap()
        .iter()
        .map(|record| record.op.clone())
        .collect();
    Built {
        compile: compiled.diagnostics,
        build: result.diagnostics,
        ops,
    }
}

/// The C1 rejection line, the file's one copy of its template.
fn angle_rejection_line(builtin: &str, arg: &str, got: &str) -> String {
    format!("{builtin}: {arg} argument expects Angle, got {got}; {ANGLE_MIGRATION_HINT}")
}

fn structure(lets: &str) -> String {
    format!("structure def S {{\n{lets}\n}}\n")
}

fn at_least_warning(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| matches!(d.severity, Severity::Warning | Severity::Error))
        .collect()
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// Every diagnostic, in either layer, that reads as an argument rejection.
fn rejection_diagnostics(built: &Built) -> Vec<&Diagnostic> {
    built
        .compile
        .iter()
        .chain(built.build.iter())
        .filter(|d| {
            d.message.contains("argument expects") || d.message.contains(ANGLE_MIGRATION_HINT)
        })
        .collect()
}

const REVOLVE_FULL_BLAME: &str = "a failure here means the TAU that the revolve_full lowering in \
     reify-compiler/src/geometry.rs synthesizes is no longer ANGLE-typed (PRD D10 / PRD 1 task 5742)";

#[test]
fn revolve_full_synthesized_tau_survives_the_angle_gate() {
    let built = build(&structure(
        "    let g = revolve_full(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0))",
    ));

    let compile_errors = errors(&built.compile);
    assert!(
        compile_errors.is_empty(),
        "revolve_full must compile clean; {REVOLVE_FULL_BLAME}; got: {compile_errors:#?}"
    );
    let rejections = rejection_diagnostics(&built);
    assert!(
        rejections.is_empty(),
        "no layer may reject revolve_full's angle; {REVOLVE_FULL_BLAME}; got: {rejections:#?}"
    );
    let noisy = at_least_warning(&built.build);
    assert!(
        noisy.is_empty(),
        "revolve_full must build with no Warning or Error; {REVOLVE_FULL_BLAME}; got: {noisy:#?}"
    );

    let revolves: Vec<&GeometryOp> = built
        .ops
        .iter()
        .filter(|op| matches!(op, GeometryOp::Revolve { .. }))
        .collect();
    assert_eq!(
        revolves.len(),
        1,
        "revolve_full must emit exactly one Revolve; {REVOLVE_FULL_BLAME}; ops: {:#?}",
        built.ops
    );
    match revolves[0] {
        GeometryOp::Revolve {
            axis_origin,
            axis_dir,
            angle_rad,
            ..
        } => {
            assert!(
                *angle_rad == std::f64::consts::TAU,
                "angle_rad must be exactly TAU, got {angle_rad:?}; {REVOLVE_FULL_BLAME}"
            );
            assert_eq!(*axis_dir, [0.0, 1.0, 0.0], "axis_dir");
            assert_eq!(*axis_origin, [-0.01, 0.0, 0.0], "axis_origin");
        }
        other => unreachable!("filtered to Revolve, got {other:?}"),
    }
}

#[test]
fn the_gate_under_revolve_full_rejects_a_dimensionless_or_length_tau() {
    let prefix = "revolve: angle argument expects Angle, got ";
    let suffix = format!("; {ANGLE_MIGRATION_HINT}");
    for (tau, exact) in [
        (
            "6.283185307179586",
            Some(angle_rejection_line("revolve", "angle", "Real")),
        ),
        ("6.283185307179586mm", None),
    ] {
        let built = build(&structure(&format!(
            "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), {tau})"
        )));
        let build_errors = errors(&built.build);
        let rejection = build_errors
            .iter()
            .find(|d| d.message.starts_with(prefix) && d.message.ends_with(&suffix))
            .unwrap_or_else(|| {
                panic!(
                    "angle {tau}: the eval gate revolve_full's TAU passes through must reject \
                     a non-Angle angle by name; build errors: {build_errors:#?}"
                )
            });
        if let Some(exact) = exact {
            assert_eq!(rejection.message, exact, "angle {tau}");
        }
        assert!(
            !built
                .ops
                .iter()
                .any(|op| matches!(op, GeometryOp::Revolve { .. })),
            "angle {tau}: the rejected Revolve must not reach the kernel; ops: {:#?}",
            built.ops
        );
    }
}

/// One gated producer called with a bare angle.
struct BareAngleCase {
    label: &'static str,
    builtin: &'static str,
    arg: &'static str,
    got: &'static str,
    lets: &'static str,
    /// Matches the op the rejected call must NOT hand the kernel.
    dropped: fn(&GeometryOp) -> bool,
}

fn bare_angle_cases() -> [BareAngleCase; 9] {
    [
        BareAngleCase {
            label: "rotate/3",
            builtin: "rotate",
            arg: "angle",
            got: "Int",
            lets: "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 45)",
            dropped: |op| matches!(op, GeometryOp::Rotate { .. }),
        },
        BareAngleCase {
            label: "rotate_around/4",
            builtin: "rotate_around",
            arg: "angle",
            got: "Int",
            lets: "    let g = rotate_around(box(10mm, 10mm, 10mm), point3(0mm, 0mm, 0mm), dir(0, 0, 1), 45)",
            dropped: |op| matches!(op, GeometryOp::RotateAround { .. }),
        },
        BareAngleCase {
            label: "revolve/4",
            builtin: "revolve",
            arg: "angle",
            got: "Real",
            lets: "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 6.28)",
            dropped: |op| matches!(op, GeometryOp::Revolve { .. }),
        },
        BareAngleCase {
            label: "revolve/3",
            builtin: "revolve",
            arg: "angle",
            got: "Int",
            lets: "    let g = revolve(rectangle(20mm, 10mm), axis_y(point3(-10mm, 0mm, 0mm)), 90)",
            dropped: |op| matches!(op, GeometryOp::Revolve { .. }),
        },
        BareAngleCase {
            label: "arc start_angle",
            builtin: "arc",
            arg: "start_angle",
            got: "Int",
            lets: "    let c = arc(point3(0mm, 0mm, 0mm), 5mm, 0, 90deg, dir(0, 0, 1))",
            dropped: |op| matches!(op, GeometryOp::Arc { .. }),
        },
        BareAngleCase {
            label: "arc end_angle",
            builtin: "arc",
            arg: "end_angle",
            got: "Real",
            lets: "    let c = arc(point3(0mm, 0mm, 0mm), 5mm, 0deg, 1.57, dir(0, 0, 1))",
            dropped: |op| matches!(op, GeometryOp::Arc { .. }),
        },
        BareAngleCase {
            label: "draft/3",
            builtin: "draft",
            arg: "angle",
            got: "Int",
            lets: "    let g = draft(box(20mm, 20mm, 20mm), 5, plane_xy(-10mm))",
            dropped: |op| matches!(op, GeometryOp::Draft { .. }),
        },
        BareAngleCase {
            label: "draft/4",
            builtin: "draft",
            arg: "angle",
            got: "Int",
            lets: "    let b = box(20mm, 20mm, 20mm)\n    let g = draft(b, faces_by_normal(b, dir(1, 0, 0), 1deg), 5, plane_xy(-10mm))",
            dropped: |op| matches!(op, GeometryOp::Draft { .. }),
        },
        BareAngleCase {
            label: "circular_pattern/4",
            builtin: "circular_pattern",
            arg: "angle",
            got: "Int",
            lets: "    let g = circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, 360)",
            dropped: |op| matches!(op, GeometryOp::CircularPattern { .. }),
        },
    ]
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.severity, d.message))
        .collect()
}

#[test]
fn every_gated_producer_rejects_a_bare_angle_at_both_layers() {
    let cases = bare_angle_cases();
    let mut failures = Vec::new();
    for case in &cases {
        let expected = angle_rejection_line(case.builtin, case.arg, case.got);
        let built = build(&structure(case.lets));
        // B4, the compile slot.
        if !built.compile.iter().any(|d| {
            d.severity == Severity::Error
                && d.code == Some(DiagnosticCode::ArgTypeMismatch)
                && d.message == expected
        }) {
            failures.push(format!(
                "{}: COMPILE layer has no ArgTypeMismatch Error `{expected}`; compile: {:#?}",
                case.label,
                messages(&built.compile)
            ));
        }
        // B1, the eval gate, reached because the compile was lenient.
        if !built
            .build
            .iter()
            .any(|d| d.severity == Severity::Error && d.message == expected)
        {
            failures.push(format!(
                "{}: EVAL layer has no Error `{expected}`; build: {:#?}",
                case.label,
                messages(&built.build)
            ));
        }
        let leaked: Vec<&GeometryOp> = built.ops.iter().filter(|op| (case.dropped)(op)).collect();
        if !leaked.is_empty() {
            failures.push(format!(
                "{}: the rejected op still reached the kernel: {leaked:?}",
                case.label
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failure(s) across {} bare-angle rows (B1/B4):\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

fn arg_type_mismatches(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ArgTypeMismatch))
        .collect()
}

#[test]
fn angle_slot_arity_forms_do_not_misfire() {
    let orientation = build(&structure(
        "    let g = rotate(box(10mm, 10mm, 10mm), orient_identity())",
    ));
    let mismatches = arg_type_mismatches(&orientation.compile);
    let compile_errors = errors(&orientation.compile);
    assert!(
        mismatches.is_empty() && compile_errors.is_empty(),
        "rotate's 2-arg orientation form must draw no ArgTypeMismatch and no compile \
         Error; compile: {:#?}",
        messages(&orientation.compile)
    );
    assert!(
        orientation
            .ops
            .iter()
            .any(|op| matches!(op, GeometryOp::Rotate { .. })),
        "rotate's 2-arg orientation form must emit a Rotate; ops: {:#?}",
        orientation.ops
    );

    let mut failures = Vec::new();
    for (label, lets) in [
        (
            "revolve/3 90deg",
            "    let g = revolve(rectangle(20mm, 10mm), axis_y(point3(-10mm, 0mm, 0mm)), 90deg)",
        ),
        (
            "revolve/4 90deg",
            "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 90deg)",
        ),
        (
            "draft/3 5deg",
            "    let g = draft(box(20mm, 20mm, 20mm), 5deg, plane_xy(-10mm))",
        ),
        (
            "draft/4 5deg",
            "    let b = box(20mm, 20mm, 20mm)\n    let g = draft(b, faces_by_normal(b, dir(1, 0, 0), 1deg), 5deg, plane_xy(-10mm))",
        ),
        (
            "circular_pattern/4 360deg",
            "    let g = circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, 360deg)",
        ),
    ] {
        let built = build(&structure(lets));
        let mismatches = arg_type_mismatches(&built.compile);
        // Unfiltered: a fixture that stops compiling draws some other
        // diagnostic and no ArgTypeMismatch, which would leave the
        // code-filtered check green and vacuous. Errors alone are not enough:
        // an arity mistake is a compile Error, but an unresolved function (a
        // renamed helper such as `faces_by_normal`) is only a compile Warning.
        // The build layer is not asserted clean here: the mock's empty
        // topology resolves draft/4's face selector to zero faces, a
        // build-layer Error from the test double. The four forms the mock can
        // build are held build-clean by dimensioned_angles_build_clean_with_unchanged_angle_rad.
        let noisy_compile = at_least_warning(&built.compile);
        if !mismatches.is_empty() || !noisy_compile.is_empty() {
            failures.push(format!(
                "{label}: expected no compile Warning or Error, ArgTypeMismatch included; \
                 compile: {:#?}",
                messages(&built.compile)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "a dimensioned angle in every arity form must compile with no Warning or \
         Error, ArgTypeMismatch included:\n\n{}",
        failures.join("\n\n")
    );

    // The retired 9-arg circular_pattern is taught by its arity error. Its slot
    // line (the `oz` Length at index 3) is accepted migration noise and is not
    // asserted absent (builtin_signatures.rs `circular_pattern_slots_only_its_angle`).
    let retired = build(&structure(
        "    let g = circular_pattern(box(10mm, 10mm, 10mm), 0mm, 0mm, 0mm, 0, 0, 1, 4, 360deg)",
    ));
    let arity =
        "circular_pattern() expects 4 arguments: circular_pattern(geo, axis, count, angle), got 9";
    assert!(
        retired
            .compile
            .iter()
            .chain(retired.build.iter())
            .any(|d| d.severity == Severity::Error && d.message == arity),
        "a retired 9-arg circular_pattern must carry the Error `{arity}`; compile: {:#?}; \
         build: {:#?}",
        messages(&retired.compile),
        messages(&retired.build)
    );
}

/// One degree in SI radians, computed the way the unit table defines `deg`
/// (stdlib `units.ri` `deg : Angle = 3.141592653589793 / 180`, reify-core
/// `units.rs` `PI / 180.0`).
const DEG: f64 = std::f64::consts::PI / 180.0;

/// The four dimensioned spellings, as (label, preamble lets, angle expression,
/// expected SI radians).
const SPELLINGS: [(&str, &str, &str, f64); 4] = [
    ("45deg", "", "45deg", 45.0 * DEG),
    ("1.5rad", "", "1.5rad", 1.5),
    ("let-bound", "    let a : Angle = 45deg\n", "a", 45.0 * DEG),
    (
        "30deg + 15deg",
        "",
        "30deg + 15deg",
        30.0 * DEG + 15.0 * DEG,
    ),
];

type AngleExtractor = fn(&GeometryOp) -> Option<f64>;

/// Each angle producer, as (label, lets template with an `{ANGLE}` placeholder,
/// the extractor reading the angle off the producer's op variant).
const PRODUCERS: [(&str, &str, AngleExtractor); 7] = [
    (
        "rotate/3",
        "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), {ANGLE})",
        |op| match op {
            GeometryOp::Rotate { angle_rad, .. } => Some(*angle_rad),
            _ => None,
        },
    ),
    (
        "rotate_around/4",
        "    let g = rotate_around(box(10mm, 10mm, 10mm), point3(0mm, 0mm, 0mm), dir(0, 0, 1), {ANGLE})",
        |op| match op {
            GeometryOp::RotateAround { angle_rad, .. } => Some(*angle_rad),
            _ => None,
        },
    ),
    (
        "revolve/4",
        "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), {ANGLE})",
        |op| match op {
            GeometryOp::Revolve { angle_rad, .. } => Some(*angle_rad),
            _ => None,
        },
    ),
    (
        "revolve/3",
        "    let g = revolve(rectangle(20mm, 10mm), axis_y(point3(-10mm, 0mm, 0mm)), {ANGLE})",
        |op| match op {
            GeometryOp::Revolve { angle_rad, .. } => Some(*angle_rad),
            _ => None,
        },
    ),
    (
        "arc end_angle",
        "    let c = arc(point3(0mm, 0mm, 0mm), 5mm, 0deg, {ANGLE}, dir(0, 0, 1))",
        |op| match op {
            GeometryOp::Arc { end_angle, .. } => Some(*end_angle),
            _ => None,
        },
    ),
    (
        "draft/3",
        "    let g = draft(box(20mm, 20mm, 20mm), {ANGLE}, plane_xy(-10mm))",
        |op| match op {
            GeometryOp::Draft { angle, .. } => Some(angle.radians()),
            _ => None,
        },
    ),
    (
        "circular_pattern/4",
        "    let g = circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, {ANGLE})",
        |op| match op {
            GeometryOp::CircularPattern { angle, .. } => Some(angle.radians()),
            _ => None,
        },
    ),
];

#[test]
fn dimensioned_angles_build_clean_with_unchanged_angle_rad() {
    let mut failures = Vec::new();
    for (spelling, preamble, angle, golden) in SPELLINGS {
        for (producer, template, extract) in PRODUCERS {
            let label = format!("{producer} with {spelling}");
            let lets = format!("{preamble}{}", template.replace("{ANGLE}", angle));
            let built = build(&structure(&lets));
            let noisy_compile = at_least_warning(&built.compile);
            if !noisy_compile.is_empty() {
                failures.push(format!(
                    "{label}: compile Warning/Error {:#?}",
                    messages(&built.compile)
                ));
            }
            let noisy_build = at_least_warning(&built.build);
            if !noisy_build.is_empty() {
                failures.push(format!(
                    "{label}: build Warning/Error {:#?}",
                    messages(&built.build)
                ));
            }
            let rejections = rejection_diagnostics(&built);
            if !rejections.is_empty() {
                failures.push(format!("{label}: rejection diagnostic {rejections:#?}"));
            }
            let angles: Vec<f64> = built.ops.iter().filter_map(extract).collect();
            if angles != [golden] {
                failures.push(format!(
                    "{label}: expected exactly one op with angle {golden:?}, got {angles:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failure(s) across the dimensioned-angle rows (B2):\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn unit_vector_direction_components_stay_bare() {
    let revolve = build(&structure(
        "    let g = revolve(rectangle(20mm, 10mm), point3(-10mm, 0mm, 0mm), dir(0.0, 1.0, 0.0), 2 * pi * 1rad)",
    ));
    let noisy: Vec<&Diagnostic> = at_least_warning(&revolve.compile)
        .into_iter()
        .chain(at_least_warning(&revolve.build))
        .collect();
    assert!(
        noisy.is_empty(),
        "revolve with bare dir(...) components must have no Warning or Error; got: {noisy:#?}"
    );
    let rejections = rejection_diagnostics(&revolve);
    assert!(
        rejections.is_empty(),
        "bare direction components must not be gated in any dimension (C1 inv. 4); \
         got: {rejections:#?}"
    );
    let revolves: Vec<([f64; 3], f64)> = revolve
        .ops
        .iter()
        .filter_map(|op| match op {
            GeometryOp::Revolve {
                axis_dir,
                angle_rad,
                ..
            } => Some((*axis_dir, *angle_rad)),
            _ => None,
        })
        .collect();
    assert_eq!(
        revolves,
        [([0.0, 1.0, 0.0], std::f64::consts::TAU)],
        "one Revolve about +Y through exactly TAU (2·π·1 is exact in f64)"
    );

    let rotate = build(&structure(
        "    let g = rotate(box(10mm, 10mm, 10mm), dir(0, 0, 1), 45deg)",
    ));
    let rejections = rejection_diagnostics(&rotate);
    assert!(
        rejections.is_empty(),
        "rotate's integer dir(...) components must not be gated; got: {rejections:#?}"
    );
    let axes: Vec<[f64; 3]> = rotate
        .ops
        .iter()
        .filter_map(|op| match op {
            GeometryOp::Rotate { axis, .. } => Some(*axis),
            _ => None,
        })
        .collect();
    assert_eq!(axes, [[0.0, 0.0, 1.0]], "one Rotate about +Z");
}
