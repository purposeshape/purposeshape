//! End-to-end tests for coordinate-addressed `PointForce`s
//! (coordinate-target-fea β): the static solves apply a force at the
//! coordinate it names, and the solves that do not honour one refuse it.
//!
//! Diagnostics are identified by code first; message text is a secondary
//! check. Semantics: docs/notes/fea-point-supports.md.

use reify_core::{DiagnosticCode, ValueCellId};
use reify_eval::EvalResult;
use reify_ir::Value;

#[path = "common/point_target_scenes.rs"]
mod point_target_scenes;

use point_target_scenes::{
    Displacement, assert_converged, assert_failed_with, assert_no_errors, cell, eval_fixture,
    eval_scene, result_field,
};

/// How many of the diagnostics of `eval` carry `code`.
fn count_of(eval: &EvalResult, code: DiagnosticCode) -> usize {
    eval.diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .count()
}

// ── the force acts at the coordinate it names ────────────────────────────────

/// BT3: Euler-Bernoulli puts the mid-span to free-end deflection ratio at
/// 0.3125 (derivation in the fixture); P1's bending stiffness error cancels
/// in it, so 10 % is two orders above the discretisation error.
#[test]
fn a_gantry_head_deflects_the_beam_by_where_it_stands() {
    let eval = eval_fixture("gantry_head_force");
    assert_no_errors(&eval);
    assert_eq!(
        count_of(&eval, DiagnosticCode::FeaNoLoads),
        0,
        "a PointForce is a load: {:#?}",
        eval.diagnostics
    );
    assert_eq!(
        count_of(&eval, DiagnosticCode::FeaPointSingularity),
        0,
        "a radius > 0 spreads the force: {:#?}",
        eval.diagnostics
    );
    for result in ["mid", "end"] {
        assert_converged(result, cell(&eval, "GantryHeadForce", result));
    }
    let ratio = match cell(&eval, "GantryHeadForce", "ratio") {
        Value::Real(ratio) => *ratio,
        Value::Scalar { si_value, .. } => *si_value,
        other => panic!("the ratio must be a number, got {other:?}"),
    };
    assert!(
        (ratio / 0.3125 - 1.0).abs() < 0.1,
        "deflection(L/2) / deflection(L) = {ratio}, expected 0.3125 within 10 %"
    );
}

/// A `LoadCase` is the same solve: one case under a `PointForce` reproduces
/// the direct solve's displacement and peak stress exactly.
#[test]
fn a_point_force_in_a_load_case_equals_the_direct_solve() {
    let eval = eval_scene(
        r#"
structure PointForceCase {
    let beam = box(200mm, 20mm, 10mm)
    let loads = [PointForce(at: point3(150mm, 10mm, 5mm), force: vec3(0N, 20N, -75N), radius: 3mm)]
    let supports = [FixedSupport(target: face(beam, "root"))]
    let options = ElasticOptions(deterministic: true)
    let direct = solve_elastic_static(
        Steel_AISI_1045(), 200mm, 20mm, 10mm, loads, supports, options
    )
    let cases = solve_load_cases(
        Steel_AISI_1045(), 200mm, 20mm, 10mm,
        [LoadCase(name: "head", loads: loads, supports: supports)], options
    )
    let swept = cases.cases["head"]
}
"#,
    );
    assert_no_errors(&eval);
    let [direct, swept] = ["direct", "swept"].map(|name| {
        let result = cell(&eval, "PointForceCase", name);
        assert_converged(name, result);
        result
    });
    assert!(Displacement::of(direct).max_abs_uz() > 0.0);
    for field in ["displacement", "max_von_mises"] {
        assert_eq!(
            result_field(direct, field),
            result_field(swept, field),
            "{field}"
        );
    }
}

// ── decode: a field that cannot place or apply the force fails coded ────────

/// A `name` structure solving a root-clamped 200 × 20 × 10 mm steel box under
/// `loads`.
fn beam_under(name: &str, loads: &str) -> String {
    format!(
        r#"
structure {name} {{
    let beam = box(200mm, 20mm, 10mm)
    let result = solve_elastic_static(
        Steel_AISI_1045(), 200mm, 20mm, 10mm, [{loads}],
        [FixedSupport(target: face(beam, "root"))],
        ElasticOptions(deterministic: true)
    )
}}
"#
    )
}

/// The index is the item's position in the whole `loads` list, and the kind
/// and field are named. Neither omission is a compile-time Error today.
#[test]
fn static_point_force_field_errors_name_the_list_index_and_field() {
    let cases = [
        (
            "PointForceNegativeRadius",
            "Gravity(), PointForce(at: point3(100mm, 10mm, 5mm), \
             force: vec3(0N, 0N, -75N), radius: -1mm)",
            "PointForce #1: radius",
        ),
        (
            "PointForceWithoutAt",
            "PointForce(force: vec3(0N, 0N, -75N))",
            "PointForce #0: at",
        ),
        (
            "PointForceWithoutForce",
            "PointForce(at: point3(100mm, 10mm, 5mm))",
            "PointForce #0: force",
        ),
    ];
    for (name, loads, path) in cases {
        assert_failed_with(
            &eval_scene(&beam_under(name, loads)),
            name,
            DiagnosticCode::FeaPointTargetFieldInvalid,
            &[path],
        );
    }
}

// ── the policies of a coordinate kind name PointForce ───────────────────────

#[test]
fn static_off_body_point_force_is_an_error() {
    let loads = "PointForce(at: point3(100mm, 10mm, 500mm), force: vec3(0N, 0N, -75N))";
    assert_failed_with(
        &eval_scene(&beam_under("PointForceOffBody", loads)),
        "PointForceOffBody",
        DiagnosticCode::FeaPointOffBody,
        &["PointForce", "[0.1, 0.01, 0.5]"],
    );
}

/// point_support_e2e's 180 × 180 × 30 mm plate (shell-classified; 36 × 36 × 6
/// C8 grid), clamped at its root under one force inside its area.
fn plate_under_a_force(options: &str) -> EvalResult {
    eval_scene(&format!(
        r#"
structure PlateUnderForce {{
    let plate = box(180mm, 180mm, 30mm)
    let result = solve_elastic_static(
        Steel_AISI_1045(), 180mm, 180mm, 30mm,
        [PointForce(at: point3(140mm, 90mm, 15mm), force: vec3(0N, 0N, -75N), radius: 10mm)],
        [FixedSupport(target: face(plate, "root"))], {options}
    )
}}
"#
    ))
}

/// The one diagnostic of `eval` carrying `code`, naming `PointForce`.
fn assert_one_naming_point_force(eval: &EvalResult, code: DiagnosticCode) {
    let coded: Vec<_> = eval
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect();
    let [diagnostic] = coded.as_slice() else {
        panic!("expected exactly one {code:?}: {:#?}", eval.diagnostics);
    };
    assert!(
        diagnostic.message.contains("PointForce"),
        "{:?}",
        diagnostic.message
    );
}

#[test]
fn static_point_force_falls_back_from_the_auto_shell_route_to_tets() {
    let eval = plate_under_a_force("ElasticOptions(deterministic: true)");
    assert_no_errors(&eval);
    assert_one_naming_point_force(&eval, DiagnosticCode::FeaPointTargetShellFallback);
    let result = cell(&eval, "PlateUnderForce", "result");
    assert_converged("plate", result);
    let sag = Displacement::of(result).uz_at([0.14, 0.09, 0.015]);
    assert!(
        sag < 0.0,
        "the plate must sag under the force, uz = {sag:e}"
    );
}

#[test]
fn static_point_force_on_a_forced_shell_route_is_an_error() {
    assert_failed_with(
        &plate_under_a_force("ElasticOptions(shell_force: ShellForce.On, deterministic: true)"),
        "PlateUnderForce",
        DiagnosticCode::FeaPointTargetRequiresTet,
        &["PointForce", "#8262"],
    );
}

/// `max_refinement_iterations: 0` only bounds the cost should a lane run;
/// declining them is the subject.
#[test]
fn static_point_force_declines_adaptive_refinement_with_a_warning() {
    let eval = eval_scene(
        r#"
structure AdaptivePointForce {
    let beam = box(200mm, 20mm, 10mm)
    let result = solve_elastic_static(
        Steel_AISI_1045(), 200mm, 20mm, 10mm,
        [PointForce(at: point3(200mm, 10mm, 5mm), force: vec3(0N, 0N, -75N), radius: 3mm)],
        [FixedSupport(target: face(beam, "root"))],
        ElasticOptions(adaptive: true, max_refinement_iterations: 0, deterministic: true)
    )
}
"#,
    );
    assert_no_errors(&eval);
    assert_one_naming_point_force(&eval, DiagnosticCode::FeaAdaptiveDeclinedPointTarget);
    let result = cell(&eval, "AdaptivePointForce", "result");
    assert_converged("single-shot", result);
    assert!(Displacement::of(result).uz_at([0.2, 0.01, 0.005]) < 0.0);
}

/// C9: a force on a single node completes with one Info that the peak stress
/// there is mesh-dependent.
#[test]
fn a_radius_0_point_force_is_noted_as_a_singularity() {
    let loads = "PointForce(at: point3(200mm, 10mm, 5mm), force: vec3(0N, 0N, -75N))";
    let eval = eval_scene(&beam_under("PointForceSingle", loads));
    assert_no_errors(&eval);
    assert_converged("radius 0", cell(&eval, "PointForceSingle", "result"));
    assert_one_naming_point_force(&eval, DiagnosticCode::FeaPointSingularity);
}

/// A zero force puts nothing on its node, so the peak stress is not noted as
/// singular there. It is how load cases share a coordinate grid
/// (docs/notes/fea-point-supports.md, Limits), at the default radius.
#[test]
fn a_zero_force_on_a_single_node_is_not_noted_as_a_singularity() {
    let loads = "PointLoad(point: vertex(beam, \"tip\"), force: 75N), \
                 PointForce(at: point3(100mm, 10mm, 5mm), force: vec3(0N, 0N, 0N))";
    let eval = eval_scene(&beam_under("ZeroPointForce", loads));
    assert_no_errors(&eval);
    let result = cell(&eval, "ZeroPointForce", "result");
    assert_converged("zero force", result);
    assert!(Displacement::of(result).max_abs_uz() > 0.0);
    assert_eq!(
        count_of(&eval, DiagnosticCode::FeaPointSingularity),
        0,
        "{:#?}",
        eval.diagnostics
    );
}

// ── buckling: the kind is refused, naming its owner (BT11) ───────────────────

/// Both buckling solves refuse a `PointForce`, and the result carries no
/// eigenvalue.
#[test]
fn buckling_refuses_a_point_force_naming_its_owner() {
    let source = r#"
structure BucklingPointForce {
    let column = box(800mm, 20mm, 20mm)
    let material = Steel_AISI_1045()
    let loads = [PointForce(at: point3(800mm, 10mm, 10mm), force: vec3(-1000N, 0N, 0N))]
    let supports = [FixedSupport(target: face(column, "base"))]
    let SOLVE
}
"#;
    let solves = [
        "result = solve_buckling(material, 800mm, 20mm, 20mm, loads, supports, BucklingOptions())",
        "result = solve_buckling_load_cases(material, 800mm, 20mm, 20mm, \
         [LoadCase(name: \"tip\", loads: loads, supports: supports)])",
    ];
    for solve in solves {
        let eval = eval_scene(&source.replace("SOLVE", solve));
        assert_failed_with(
            &eval,
            "BucklingPointForce",
            DiagnosticCode::FeaLoadKindUnsupported,
            &["unsupported kind 'PointForce'", "#7081"],
        );
        let result = eval
            .values
            .get(&ValueCellId::new("BucklingPointForce", "result"));
        let result = format!("{result:?}");
        assert!(
            !result.contains("eigenvalue"),
            "{solve}: a refused solve has no eigenvalue: {result}"
        );
    }
}
