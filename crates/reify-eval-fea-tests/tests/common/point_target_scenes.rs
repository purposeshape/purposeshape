//! The harness of the coordinate-target FEA e2e binaries: compile a `.ri`
//! scene as `reify check` does, evaluate it through the real engine with the
//! compute functions registered, and read its cells, diagnostics and sampled
//! displacement.
//!
//! Not a test binary. A consumer includes it with
//! `#[path = "common/point_target_scenes.rs"] mod point_target_scenes;`.

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::EvalResult;
use reify_ir::{FieldSourceKind, SampledField, Value};
use reify_test_support::check_faithful::{FaithfulCheck, check_file, check_source_as};
use reify_test_support::make_simple_engine;
use reify_test_support::test_package::manifest_dir;

/// The stdlib modules an inline scene uses, as [`eval_scene`] imports them.
const SCENE_IMPORTS: &str = "\
import std.fea.multi_case
import std.materials.fea
import std.modal.analysis
import std.si_units
import std.solver.buckling
import std.solver.elastic
import std.units
";

/// The evaluation of the committed `tests/fixtures/<stem>.ri`.
pub fn eval_fixture(stem: &str) -> EvalResult {
    let path = format!("tests/fixtures/{stem}.ri");
    evaluate(&check_file(&manifest_dir().join(path)))
}

/// The evaluation of the inline scene `structures`, written without its
/// imports.
pub fn eval_scene(structures: &str) -> EvalResult {
    evaluate(&check_source_as(
        "scene",
        &format!("{SCENE_IMPORTS}{structures}"),
    ))
}

/// What `reify check` accepted, evaluated with every compute function the
/// static, modal, buckling and shell solves need.
fn evaluate(check: &FaithfulCheck) -> EvalResult {
    assert!(check.errors().is_empty(), "{:#?}", check.errors());
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    // The shell route inserts an upstream shell-extract node (shell_solve_e2e.rs).
    reify_eval::register_shell_extract_compute_fns(&mut engine);
    engine.eval(check.entry())
}

pub fn cell<'a>(eval: &'a EvalResult, structure: &str, name: &str) -> &'a Value {
    eval.values
        .get(&ValueCellId::new(structure, name))
        .unwrap_or_else(|| panic!("cell {structure}.{name} not found"))
}

pub fn result_field<'a>(result: &'a Value, field: &str) -> Option<&'a Value> {
    match result {
        Value::StructureInstance(data) => data.fields.get(&field.to_string()),
        _ => None,
    }
}

pub fn errors(eval: &EvalResult) -> Vec<&Diagnostic> {
    eval.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

pub fn assert_no_errors(eval: &EvalResult) {
    assert!(
        errors(eval).is_empty(),
        "no Error expected: {:#?}",
        errors(eval)
    );
}

pub fn assert_converged(label: &str, result: &Value) {
    assert_eq!(
        result_field(result, "converged"),
        Some(&Value::Bool(true)),
        "{label}: the solve must converge"
    );
}

/// The resampled displacement of a static result. The grid nodes coincide
/// with the FE nodes; data is x-outer / z-inner with 3 contiguous components.
pub struct Displacement<'a>(&'a SampledField);

impl<'a> Displacement<'a> {
    pub fn of(result: &'a Value) -> Self {
        match result_field(result, "displacement") {
            Some(Value::Field {
                source: FieldSourceKind::Sampled,
                lambda,
                ..
            }) => match lambda.as_ref() {
                Value::SampledField(sf) => Displacement(sf),
                other => panic!("displacement lambda must be a SampledField, got {other:?}"),
            },
            other => panic!("result must carry a Sampled displacement Field, got {other:?}"),
        }
    }

    fn grid_index(&self, axis: usize, coordinate: f64) -> usize {
        let grid = &self.0.axis_grids[axis];
        let i = ((coordinate - self.0.bounds_min[axis]) / self.0.spacing[axis]).round() as usize;
        assert!(
            i < grid.len() && (grid[i] - coordinate).abs() < 1e-9,
            "coordinate {coordinate} on axis {axis} is not a grid node"
        );
        i
    }

    /// uz at the grid node `p` (SI metres).
    pub fn uz_at(&self, p: [f64; 3]) -> f64 {
        let [ix, iy, iz] = [0, 1, 2].map(|axis| self.grid_index(axis, p[axis]));
        let ny = self.0.axis_grids[1].len();
        let nz = self.0.axis_grids[2].len();
        self.0.data[((ix * ny + iy) * nz + iz) * 3 + 2]
    }

    pub fn max_abs_uz(&self) -> f64 {
        self.0
            .data
            .iter()
            .skip(2)
            .step_by(3)
            .fold(0.0, |m, uz| m.max(uz.abs()))
    }
}

/// `eval` holds an Error carrying `code` whose message names every one of
/// `needles`, and `structure`'s `result` cell carries no displacement Field.
pub fn assert_failed_with(
    eval: &EvalResult,
    structure: &str,
    code: DiagnosticCode,
    needles: &[&str],
) {
    let coded: Vec<_> = errors(eval)
        .into_iter()
        .filter(|d| d.code == Some(code))
        .collect();
    assert!(
        !coded.is_empty(),
        "{structure}: expected an Error with code {code:?}, got {:#?}",
        eval.diagnostics
    );
    for needle in needles {
        assert!(
            coded.iter().any(|d| d.message.contains(needle)),
            "{structure}: the {code:?} Error must name {needle:?}: {coded:#?}"
        );
    }
    let result = eval.values.get(&ValueCellId::new(structure, "result"));
    assert!(
        !matches!(
            result.and_then(|r| result_field(r, "displacement")),
            Some(Value::Field { .. })
        ),
        "{structure}: a failed solve must not yield a displacement Field"
    );
}
