//! Kernel-free measurement forms resolve on the kernel-less engine (task 7394).
//!
//! `angle(Direction, Direction)` and `distance(Point, Point)` are pure math:
//! neither needs a realized geometry kernel. On the pure value-eval surface
//! (`Engine::eval` / `check` with no kernel, the posture `reify check`'s
//! lightweight arm uses) both must evaluate to a defined value and must not be
//! reported by the unresolved-geometry-consumer detector.
//!
//! The geometry arities of `distance` (a Geometry operand, or an operand that
//! is itself a geometry consumer such as `centroid(b)`) still need a kernel,
//! so they stay Undef and stay reported. Severity is deliberately not pinned:
//! the kernel-less emission's severity is owned by another task.

use reify_constraints::SimpleConstraintChecker;
use reify_core::{DiagnosticCode, ValueCellId};
use reify_eval::Engine;
use reify_ir::Value;
use reify_test_support::{errors_only, bootstrap_parse_and_compile_with_stdlib};

fn kernel_less_engine() -> Engine {
    Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        None,
    )
}

fn compile_clean(source: &str, label: &str) -> reify_compiler::CompiledModule {
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);
    let compile_errors = errors_only(&compiled);
    assert!(
        compile_errors.is_empty(),
        "{label} must compile with no errors; got: {compile_errors:#?}"
    );
    compiled
}

fn eval_unresolved(diagnostics: &[reify_core::Diagnostic]) -> Vec<&reify_core::Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::EvalUnresolved))
        .collect()
}

/// `examples/kernel_queries/angle_smoke.ri` holds no geometry, so the
/// kernel-less engine must evaluate `angle(dir(1,0,0), dir(0,1,0))` itself:
/// exactly π/2 (the unit operands' dot is exactly 0.0), with no
/// EvalUnresolved diagnostic.
#[test]
fn angle_smoke_example_resolves_on_kernel_less_eval() {
    let path =
        reify_test_support::examples_corpus::examples_dir().join("kernel_queries/angle_smoke.ri");
    let source =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let compiled = compile_clean(&source, "examples/kernel_queries/angle_smoke.ri");

    let mut engine = kernel_less_engine();
    let result = engine.eval(&compiled);

    assert_eq!(
        result
            .values
            .get(&ValueCellId::new("AngleSmoke", "angle_ab")),
        Some(&Value::angle(std::f64::consts::FRAC_PI_2)),
        "AngleSmoke.angle_ab must be exactly Value::angle(FRAC_PI_2) on kernel-less eval"
    );
    let unresolved = eval_unresolved(&result.diagnostics);
    assert!(
        unresolved.is_empty(),
        "kernel-less eval of angle_smoke.ri must emit no EvalUnresolved; got: {unresolved:#?}"
    );
}

const POINT_DISTANCE_SRC: &str = r#"structure def D {
    let p = point3(0m, 0m, 0m)
    let q = point3(3m, 4m, 0m)
    let d = distance(p, q)
}"#;

/// `distance` of two LENGTH points is Euclidean and kernel-free: the 3-4-5
/// triangle in metres is exactly 5 m in SI, on both `eval` and `check`.
#[test]
fn point_point_distance_resolves_on_kernel_less_eval_and_check() {
    let compiled = compile_clean(POINT_DISTANCE_SRC, "POINT_DISTANCE_SRC");
    let cell = ValueCellId::new("D", "d");

    let mut engine = kernel_less_engine();
    let result = engine.eval(&compiled);
    assert_eq!(
        result.values.get(&cell),
        Some(&Value::length(5.0)),
        "D.d must be exactly Value::length(5.0) on kernel-less eval"
    );
    let unresolved = eval_unresolved(&result.diagnostics);
    assert!(
        unresolved.is_empty(),
        "kernel-less eval must emit no EvalUnresolved for distance(Point, Point); \
         got: {unresolved:#?}"
    );

    let mut check_engine = kernel_less_engine();
    let check = check_engine.check(&compiled);
    let unresolved = eval_unresolved(&check.diagnostics);
    assert!(
        unresolved.is_empty(),
        "kernel-less check must emit no EvalUnresolved for distance(Point, Point); \
         got: {unresolved:#?}"
    );
}

const GEOMETRY_DISTANCE_SRC: &str = r#"structure def G {
    let b = box(10mm, 10mm, 10mm)
    let q = point3(0mm, 0mm, 20mm)
    let d = distance(b, q)
    let d_nested = distance(centroid(b), q)
}"#;

/// Guard: the geometry arity `distance(Geometry, Point)` and a Point operand
/// that is itself a geometry consumer (`centroid(b)`) still need a kernel.
/// Both cells stay Undef on kernel-less eval and each is reported by its own
/// EvalUnresolved diagnostic naming `distance`.
#[test]
fn geometry_arities_of_distance_still_flag_on_kernel_less_eval() {
    let compiled = compile_clean(GEOMETRY_DISTANCE_SRC, "GEOMETRY_DISTANCE_SRC");

    let mut engine = kernel_less_engine();
    let result = engine.eval(&compiled);

    for cell in ["d", "d_nested"] {
        assert_eq!(
            result.values.get(&ValueCellId::new("G", cell)),
            Some(&Value::Undef),
            "G.{cell} needs a realized kernel, so it must stay Undef on kernel-less eval"
        );
    }

    let naming_distance = eval_unresolved(&result.diagnostics)
        .into_iter()
        .filter(|d| d.message.contains("`distance`"))
        .count();
    assert_eq!(
        naming_distance, 2,
        "expected one EvalUnresolved naming `distance` per geometry-arity cell \
         (`d`, `d_nested`); full diagnostics: {:#?}",
        result.diagnostics
    );
}
