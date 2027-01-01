//! End-to-end tests for coordinate-addressed `PointForce`s
//! (coordinate-target-fea β): the static solves apply a force at the
//! coordinate it names, and the solves that do not honour one refuse it.
//!
//! Diagnostics are identified by code first; message text is a secondary
//! check. Semantics: docs/notes/fea-point-supports.md.

use reify_core::DiagnosticCode;

#[path = "common/point_target_scenes.rs"]
mod point_target_scenes;

use point_target_scenes::{assert_failed_with, cell, eval_source};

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
            &eval_source(&beam_under(name, loads)),
            name,
            DiagnosticCode::FeaPointTargetFieldInvalid,
            &[path],
        );
    }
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
        let eval = eval_source(&source.replace("SOLVE", solve));
        assert_failed_with(
            &eval,
            "BucklingPointForce",
            DiagnosticCode::FeaLoadKindUnsupported,
            &["unsupported kind 'PointForce'", "#7081"],
        );
        let result = format!("{:?}", cell(&eval, "BucklingPointForce", "result"));
        assert!(
            !result.contains("eigenvalue"),
            "{solve}: a refused solve has no eigenvalue: {result}"
        );
    }
}
