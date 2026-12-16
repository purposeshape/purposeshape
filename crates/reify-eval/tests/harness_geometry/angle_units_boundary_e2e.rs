//! The in-process half of the angle-units §9 boundary gate
//! (`docs/prds/v0_6/angle-units-surface-convergence.md`, task 5796): rows B1
//! and B4 at both the compile and the eval layer, B2, B2b and B3, observed on
//! the emitted `GeometryOp`s of a mock-kernel build.
//!
//! The process-boundary twin, which reads `reify eval`'s exit code and stderr,
//! is `crates/reify-cli/tests/harness_cli_surface/angle_units_boundary_gate.rs`.

use reify_constraints::SimpleConstraintChecker;
use reify_core::units::ANGLE_MIGRATION_HINT;
use reify_core::{Diagnostic, Severity};
use reify_eval::{BuildScheduler, Engine, SolverPosture};
use reify_ir::{ExportFormat, GeometryOp};
use reify_test_support::{MockGeometryKernel, compile_source_with_stdlib};

/// What one lenient compile plus mock-kernel build of a fixture produced.
struct Built {
    compile: Vec<Diagnostic>,
    build: Vec<Diagnostic>,
    ops: Vec<GeometryOp>,
}

/// Compiles `source` LENIENTLY (compile errors are returned, not panicked on,
/// so the eval gate is still reached) and builds it against a mock kernel.
fn build(source: &str) -> Built {
    let compiled = compile_source_with_stdlib(source);
    let kernel = MockGeometryKernel::new();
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
fn rejection_lines(built: &Built) -> Vec<&Diagnostic> {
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
    let rejections = rejection_lines(&built);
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
