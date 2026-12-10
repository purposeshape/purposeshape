//! Unit tests for `fea::combine`: `linear_combine`, `to_global` and `diagnose`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use reify_core::{DimensionVector, Type};
use reify_ir::{FieldSourceKind, InterpolationKind, SampledField, SampledGridKind, Value};
use reify_test_support::multi_case_result_value;

use super::*;
use crate::fea::eval_fea;
use crate::fea::test_support::*;

// ── linear_combine dispatcher signal ────────────────────────────────────

#[test]
fn linear_combine_dispatcher_returns_some() {
    // `linear_combine` must be a recognised FEA function name — `eval_fea`
    // must return `Some(_)`, not `None`. The actual value may be Undef
    // (wrong arity), but `None` would mean the arm is missing.
    assert!(eval_fea("linear_combine", &[]).is_some());
}

#[test]
fn linear_combine_zero_args_returns_undef() {
    // arity must be exactly 2 (base_results, weights).
    assert!(eval_fea("linear_combine", &[]).unwrap().is_undef());
}

#[test]
fn linear_combine_three_args_returns_undef() {
    // arity must be exactly 2 — three args rejects.
    let a = Value::Int(1);
    let b = Value::Int(2);
    let c = Value::Int(3);
    assert!(eval_fea("linear_combine", &[a, b, c]).unwrap().is_undef());
}

// ── linear_combine base/weights argument-shape rejection ────────────────

#[test]
fn linear_combine_non_map_base_returns_undef() {
    // args[0] must be a Map — an Int rejects immediately.
    let weights = Value::Map(BTreeMap::new());
    assert!(
        eval_fea("linear_combine", &[Value::Int(42), weights])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_base_without_cases_field_returns_undef() {
    // A Map without a "cases" key is not a valid MultiCaseResult struct.
    let mut m = BTreeMap::new();
    m.insert(Value::String("other_field".to_string()), Value::Int(1));
    let base = Value::Map(m);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
    let weights = Value::Map(weights_map);
    assert!(
        eval_fea("linear_combine", &[base, weights])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_base_cases_field_non_map_returns_undef() {
    // "cases" key present but value is not a Map.
    let mut m = BTreeMap::new();
    m.insert(Value::String("cases".to_string()), Value::Int(99));
    let base = Value::Map(m);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
    let weights = Value::Map(weights_map);
    assert!(
        eval_fea("linear_combine", &[base, weights])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_non_map_weights_returns_undef() {
    // args[1] must be a Map — a Real rejects immediately.
    let mcr = multi_case_result_value(&[]);
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Real(1.0)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_empty_weights_returns_undef() {
    // weights map must be non-empty.
    let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
    let empty_weights = Value::Map(BTreeMap::new());
    assert!(
        eval_fea("linear_combine", &[mcr, empty_weights])
            .unwrap()
            .is_undef()
    );
}

// ── linear_combine weights iteration validation ──────────────────────────

#[test]
fn linear_combine_non_string_weight_key_returns_undef() {
    // Weight keys must be Value::String — Int key rejects.
    let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::Int(7), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_non_numeric_weight_value_returns_undef() {
    // Weight values must be numeric (as_f64() returns Some) — String rejects.
    let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(
        Value::String("A".to_string()),
        Value::String("oops".to_string()),
    );
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_unknown_case_name_returns_undef() {
    // Weight references a case name absent from base_results.cases.
    let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("missing".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_case_value_not_a_map_returns_undef() {
    // base_results.cases["A"] is Value::Int(123) — not a Map.
    let mcr = multi_case_result_value(&[("A", Value::Int(123))]);
    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
            .unwrap()
            .is_undef()
    );
}

// ── linear_combine test helpers ─────────────────────────────────────────

/// Build a fixture `ElasticResult`-shaped Map carrying a non-Undef Sampled
/// `frame` field in addition to displacement and stress. Used by the
/// `linear_combine` frame-derivation test (step-5/step-6): the combined
/// result must inherit the reference case's `frame`, not always emit Undef.
fn make_fixture_elastic_result_with_frame(
    displacement: Value,
    stress: Value,
    frame: Value,
) -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("displacement".to_string()), displacement);
    m.insert(Value::String("stress".to_string()), stress);
    m.insert(Value::String("frame".to_string()), frame);
    m.insert(Value::String("max_von_mises".to_string()), Value::Real(0.0));
    m.insert(Value::String("converged".to_string()), Value::Bool(true));
    m.insert(Value::String("iterations".to_string()), Value::Int(0));
    Value::Map(m)
}

// ── to_global tests (step-3 / step-4) ───────────────────────────────────
//
// `to_global(stress, frame)` rotates a Sampled stress Field (stride-9 3x3
// tensor, local frame) by a Sampled frame Field (stride-9 3x3 local->global
// rotation) per grid point: sigma_global = F*sigma*F^T. Output is a Sampled
// stress Field carrying the stress field's grid metadata, name "to_global".

/// Build a Sampled 3x3-matrix Field with the given per-grid matrices and a
/// `Matrix<3,3,quantity>` codomain (stride-9 row-major buffer).
fn make_matrix3x3_field(name: &str, grid: &[f64], mats: Vec<[f64; 9]>, quantity: Type) -> Value {
    let codomain = Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(quantity),
    };
    wrap_sampled_field(
        make_sampled_tensor_3x3_1d(name, grid.to_vec(), mats),
        Type::dimensionless_scalar(),
        codomain,
    )
}

fn pressure_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::PRESSURE,
    }
}

const IDENTITY_3X3: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
// +90deg about z, local->global, row-major: [[0,-1,0],[1,0,0],[0,0,1]].
const Z90_3X3: [f64; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Identity-frame to_global is a per-grid no-op: output stress == input.
///
/// RED before step-4: `to_global` is not dispatched in `eval_fea`, so
/// `eval_fea("to_global", ..)` returns `None` and `.unwrap()` panics.
#[test]
fn to_global_identity_frame_is_noop() {
    let grid = vec![0.0, 1.0];
    let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
    let s1 = [10.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 30.0];
    let stress = make_matrix3x3_field("stress", &grid, vec![s0, s1], pressure_ty());
    let frame = make_matrix3x3_field(
        "frame",
        &grid,
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );
    let result = eval_fea("to_global", &[stress, frame]).unwrap();
    let out = extract_sampled(&result);
    let mut expected = Vec::new();
    expected.extend_from_slice(&s0);
    expected.extend_from_slice(&s1);
    assert!(
        approx_eq_slice(&out.data, &expected, 1e-12),
        "identity-frame to_global must be a no-op, got {:?}",
        out.data
    );
    assert_eq!(out.name, "to_global");
}

/// A +90deg-about-z frame rotates a known per-grid stress field to the
/// hand-computed global tensors, and the output is a Sampled Field carrying
/// the stress field's grid metadata, domain/codomain, and name "to_global".
///
/// RED before step-4 (see `to_global_identity_frame_is_noop`).
#[test]
fn to_global_z90_frame_matches_hand_computed_and_preserves_metadata() {
    let grid = vec![0.0, 1.0];
    let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
    let s1 = [10.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 30.0];
    let stress = make_matrix3x3_field("stress", &grid, vec![s0, s1], pressure_ty());
    let frame = make_matrix3x3_field(
        "frame",
        &grid,
        vec![Z90_3X3, Z90_3X3],
        Type::dimensionless_scalar(),
    );

    // Capture reference grid metadata + domain/codomain from the stress field.
    let (ref_dom, ref_cod, ref_sf) = as_sampled_field(&stress).unwrap();
    let ref_axis = ref_sf.axis_grids.clone();
    let ref_bounds_min = ref_sf.bounds_min.clone();
    let ref_bounds_max = ref_sf.bounds_max.clone();
    let ref_spacing = ref_sf.spacing.clone();
    let ref_kind = ref_sf.kind;
    let ref_dom_c = ref_dom.clone();
    let ref_cod_c = ref_cod.clone();

    let result = eval_fea("to_global", &[stress, frame]).unwrap();

    // Hand-computed: point0 = z90 of s0; point1 = z90 of diag swaps xx<->yy.
    let e0 = [2.0, -4.0, -6.0, -4.0, 1.0, 5.0, -6.0, 5.0, 3.0];
    let e1 = [20.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 30.0];
    let mut expected = Vec::new();
    expected.extend_from_slice(&e0);
    expected.extend_from_slice(&e1);
    let out = extract_sampled(&result);
    assert!(
        approx_eq_slice(&out.data, &expected, 1e-12),
        "z90 to_global mismatch: {:?}",
        out.data
    );
    assert_eq!(out.axis_grids, ref_axis, "axis_grids must be preserved");
    assert_eq!(out.bounds_min, ref_bounds_min, "bounds_min must be preserved");
    assert_eq!(out.bounds_max, ref_bounds_max, "bounds_max must be preserved");
    assert_eq!(out.spacing, ref_spacing, "spacing must be preserved");
    assert_eq!(out.kind, ref_kind, "grid kind must be preserved");
    assert_eq!(out.name, "to_global");
    match &result {
        Value::Field {
            domain_type,
            codomain_type,
            source,
            ..
        } => {
            assert_eq!(domain_type, &ref_dom_c, "domain_type must be preserved");
            assert_eq!(codomain_type, &ref_cod_c, "codomain_type must be preserved");
            assert!(matches!(source, FieldSourceKind::Sampled));
        }
        other => panic!("expected Sampled Value::Field, got {:?}", other),
    }
}

/// All shape-failure modes collapse to `Value::Undef` (silent-Undef).
///
/// RED before step-4 (see `to_global_identity_frame_is_noop`).
#[test]
fn to_global_negative_paths_return_undef() {
    let grid = vec![0.0, 1.0];
    let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
    let valid_stress = make_matrix3x3_field("stress", &grid, vec![s0, s0], pressure_ty());
    let valid_frame = make_matrix3x3_field(
        "frame",
        &grid,
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );

    // arity != 2 (one arg, three args).
    assert!(
        eval_fea("to_global", std::slice::from_ref(&valid_stress))
            .unwrap()
            .is_undef()
    );
    assert!(
        eval_fea(
            "to_global",
            &[valid_stress.clone(), valid_frame.clone(), Value::Real(1.0)]
        )
        .unwrap()
        .is_undef()
    );
    // non-Sampled stress arg.
    assert!(
        eval_fea("to_global", &[Value::Real(1.0), valid_frame.clone()])
            .unwrap()
            .is_undef()
    );
    // non-Sampled frame arg.
    assert!(
        eval_fea("to_global", &[valid_stress.clone(), Value::Real(1.0)])
            .unwrap()
            .is_undef()
    );
    // stress codomain not 3x3 (a Vector3 displacement field).
    assert!(
        eval_fea(
            "to_global",
            &[make_valid_displacement_field_v3(&grid), valid_frame.clone()]
        )
        .unwrap()
        .is_undef()
    );
    // frame codomain not 3x3 (a Vector3 field).
    assert!(
        eval_fea(
            "to_global",
            &[valid_stress.clone(), make_valid_displacement_field_v3(&grid)]
        )
        .unwrap()
        .is_undef()
    );
    // stride violation: a 3×3 codomain but a data buffer length that is not
    // grid_count*9 — pins the defensive stride guard in `to_global`
    // (`data.len() != grid * 9`). `make_matrix3x3_field` always emits a
    // correct stride, so build the malformed field directly via the
    // length-agnostic `make_sampled_1d` (grid has 2 points → valid len 18;
    // supply 17 = 2*9 - 1). The field still passes `as_sampled_field`, the
    // 3×3-codomain gate, and grid-count equality, so it reaches the stride guard.
    let matrix3x3_cod = Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(pressure_ty()),
    };
    let short_stress = wrap_sampled_field(
        make_sampled_1d("stress", grid.clone(), vec![0.0_f64; grid.len() * 9 - 1]),
        Type::dimensionless_scalar(),
        matrix3x3_cod.clone(),
    );
    assert!(
        eval_fea("to_global", &[short_stress, valid_frame.clone()])
            .unwrap()
            .is_undef(),
        "stress stride violation (data.len != grid*9) must be Undef"
    );
    // Pin the right-hand operand of the same `||` guard: valid stress, but a
    // frame field whose data buffer length is not grid_count*9.
    let short_frame = wrap_sampled_field(
        make_sampled_1d("frame", grid.clone(), vec![0.0_f64; grid.len() * 9 - 1]),
        Type::dimensionless_scalar(),
        matrix3x3_cod,
    );
    assert!(
        eval_fea("to_global", &[valid_stress.clone(), short_frame])
            .unwrap()
            .is_undef(),
        "frame stride violation (data.len != grid*9) must be Undef"
    );

    // stress/frame grid-count mismatch (2 vs 3 grid points).
    let grid3 = vec![0.0, 1.0, 2.0];
    let frame3 = make_matrix3x3_field(
        "frame",
        &grid3,
        vec![IDENTITY_3X3, IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );
    assert!(
        eval_fea("to_global", &[valid_stress, frame3])
            .unwrap()
            .is_undef()
    );
}

/// Robustness guard (review amendment): two Sampled 3×3 fields with EQUAL
/// grid-point counts but genuinely different grids (here, different axis
/// coordinates) are grid-incoherent and must collapse to Undef rather than
/// being silently index-paired. Pins the full-signature `same_grid` guard
/// (kind + bounds + spacing + axis-grid coordinates), which a bare
/// point-count comparison would have passed.
#[test]
fn to_global_mismatched_grid_same_count_returns_undef() {
    // Both fields carry 2 grid points and valid stride-9 buffers, so the
    // stride guard and any point-count check pass; only the full
    // grid-signature compare distinguishes them: stress on axis [0,1],
    // frame on axis [0,2] (same count, different coordinates → different
    // bounds_max/spacing/axis_grids).
    let s = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
    let stress = make_matrix3x3_field("stress", &[0.0, 1.0], vec![s, s], pressure_ty());
    let frame = make_matrix3x3_field(
        "frame",
        &[0.0, 2.0],
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );
    assert!(
        eval_fea("to_global", &[stress, frame]).unwrap().is_undef(),
        "grid-incoherent stress/frame (equal point count, different axis \
             coordinates) must collapse to Undef"
    );
}

// ── linear_combine happy path ────────────────────────────────────────────

#[test]
fn linear_combine_single_case_weight_two_doubles_displacement_and_stress() {
    // Single-case MultiCaseResult where case "A" has Sampled 1-D Real-codomain
    // fields. Calling linear_combine with weight=2.0 should double all data.
    let axis = vec![0.0, 1.0, 2.0];

    let disp_sf = make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0, 3.0]);
    let disp_field = wrap_sampled_field(disp_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());

    let stress_sf = make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0, 30.0]);
    let stress_field = wrap_sampled_field(stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());

    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("A".to_string()), Value::Real(2.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();

    // Result must be a Map (struct instance), not Undef.
    assert!(
        !result.is_undef(),
        "linear_combine should return a Map, not Undef"
    );
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Check displacement field: data should be [2.0, 4.0, 6.0].
    let disp = result_map
        .get(&Value::String("displacement".to_string()))
        .expect("result must have 'displacement' key");
    let disp_sf = extract_sampled(disp);
    assert_eq!(
        disp_sf.data,
        vec![2.0, 4.0, 6.0],
        "displacement data should be 2x input"
    );

    // Check stress field: data should be [20.0, 40.0, 60.0].
    let stress = result_map
        .get(&Value::String("stress".to_string()))
        .expect("result must have 'stress' key");
    let stress_sf = extract_sampled(stress);
    assert_eq!(
        stress_sf.data,
        vec![20.0, 40.0, 60.0],
        "stress data should be 2x input"
    );

    // frame must be Undef (tet-elastic convention).
    let frame = result_map
        .get(&Value::String("frame".to_string()))
        .expect("result must have 'frame' key");
    assert!(frame.is_undef(), "frame must be Value::Undef");

    // max_von_mises = max(|[20,40,60]|) = 60.0.
    let mvm = result_map
        .get(&Value::String("max_von_mises".to_string()))
        .expect("result must have 'max_von_mises' key");
    assert_eq!(*mvm, Value::Real(60.0), "max_von_mises should be 60.0");

    // converged = true.
    let converged = result_map
        .get(&Value::String("converged".to_string()))
        .expect("result must have 'converged' key");
    assert_eq!(*converged, Value::Bool(true));

    // iterations = Undef (synthesised, not solved — distinguishes from solver-converged-on-iter-0).
    let iterations = result_map
        .get(&Value::String("iterations".to_string()))
        .expect("result must have 'iterations' key");
    assert_eq!(*iterations, Value::Undef);
}

/// `linear_combine` inherits the reference (BTreeMap-lex-first weighted)
/// case's `frame` field rather than emitting `Value::Undef`, when the cases
/// carry a frame. The reference case is the lex-first weight key ("D" < "L"),
/// so the output frame must bit-equal case "D"'s frame (identity), NOT case
/// "L"'s (z90) — proving it is the *reference* case's frame, not just *a*
/// frame. A frame is a geometric per-element local->global rotation of the
/// SHARED mesh (grid-equality already enforced on displacement/stress), so
/// inheriting one case's frame is well-defined; summing rotations is not.
///
/// RED before step-6: `linear_combine` hard-coded `frame: Value::Undef`
/// in its result map, so the non-Undef assertion failed. The frame-less companion
/// (`frame == Undef`) is covered by
/// `linear_combine_single_case_weight_two_doubles_displacement_and_stress`.
#[test]
fn linear_combine_inherits_reference_case_frame() {
    let axis = vec![0.0, 1.0];
    let grid = vec![0.0, 1.0];

    // Shared-grid displacement + stress so metadata_matches passes across
    // both cases. The frame field is NOT metadata-validated, so the two
    // cases may legitimately carry distinct frame Values.
    let make_disp = || {
        wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };
    let make_stress = || {
        wrap_sampled_field(
            make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };

    // Distinct frames per case: D = identity, L = z90.
    let frame_d = make_matrix3x3_field(
        "frame_d",
        &grid,
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );
    let frame_l = make_matrix3x3_field(
        "frame_l",
        &grid,
        vec![Z90_3X3, Z90_3X3],
        Type::dimensionless_scalar(),
    );

    let case_d =
        make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_d.clone());
    let case_l =
        make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_l.clone());
    let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
    weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    let frame = result_map
        .get(&Value::String("frame".to_string()))
        .expect("result must have 'frame' key");
    assert!(
        !frame.is_undef(),
        "frame must be inherited (non-Undef) when the cases carry a frame"
    );
    assert_eq!(
        *frame, frame_d,
        "frame must bit-equal the reference (lex-first 'D') case's frame"
    );
    assert_ne!(
        *frame, frame_l,
        "frame must NOT be the non-reference 'L' case's frame"
    );
}

/// Robustness guard: when the reference (lex-first) case carries a frame
/// whose grid-point count does NOT match its stress grid, the combined
/// `frame` collapses to `Value::Undef` rather than inheriting a
/// grid-inconsistent rotation (which would misbehave downstream in
/// `to_global`). The independently-valid displacement/stress combination is
/// unaffected.
#[test]
fn linear_combine_frame_grid_mismatch_collapses_to_undef() {
    let axis = vec![0.0, 1.0]; // displacement/stress grid: 2 points
    let frame_axis = vec![0.0, 1.0, 2.0]; // reference frame grid: 3 points (mismatch)

    let make_disp = || {
        wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };
    let make_stress = || {
        wrap_sampled_field(
            make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };

    // Reference ("D", lex-first) frame on a mismatched 3-point grid.
    let frame_bad = make_matrix3x3_field(
        "frame_bad",
        &frame_axis,
        vec![IDENTITY_3X3, IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );
    // Companion case frame on the correct 2-point grid (not the reference).
    let frame_ok = make_matrix3x3_field(
        "frame_ok",
        &axis,
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );

    let case_d =
        make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_bad);
    let case_l = make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_ok);
    let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
    weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Displacement/stress still combine — the frame guard does not poison
    // the independently-valid superposition.
    assert!(
        result_map.contains_key(&Value::String("displacement".to_string())),
        "displacement must still be combined despite the frame grid mismatch"
    );
    assert!(
        result_map.contains_key(&Value::String("stress".to_string())),
        "stress must still be combined despite the frame grid mismatch"
    );

    // The grid-inconsistent reference frame collapses to Undef.
    let frame = result_map
        .get(&Value::String("frame".to_string()))
        .expect("result must have 'frame' key");
    assert!(
        frame.is_undef(),
        "frame must collapse to Undef when the reference frame grid-point count \
             mismatches the stress grid"
    );
}

/// Robustness guard (review amendment): when the reference (lex-first) case's
/// frame is a Sampled field whose grid-point count matches the stress grid but
/// whose codomain is NOT a 3×3 matrix (here, a stride-1 scalar field), the
/// combined `frame` collapses to Undef rather than inheriting a
/// structurally-invalid rotation field. Pins the codomain (and own-stride)
/// half of the frame guard, mirroring to_global's 3×3-codomain contract — the
/// grid-count check alone would have inherited this malformed frame verbatim.
#[test]
fn linear_combine_frame_wrong_codomain_collapses_to_undef() {
    let axis = vec![0.0, 1.0]; // shared 2-point grid for disp / stress / frame

    let make_disp = || {
        wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };
    let make_stress = || {
        wrap_sampled_field(
            make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        )
    };

    // Reference ("D", lex-first) frame: a stride-1 SCALAR field on the
    // matching 2-point grid. Grid-point count matches the stress grid, but the
    // codomain is not 3×3 — so it must NOT be inherited.
    let frame_scalar = wrap_sampled_field(
        make_sampled_1d("frame_scalar", axis.clone(), vec![1.0, 1.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // Companion case ("L") frame is a valid 3×3 (not the reference).
    let frame_ok = make_matrix3x3_field(
        "frame_ok",
        &axis,
        vec![IDENTITY_3X3, IDENTITY_3X3],
        Type::dimensionless_scalar(),
    );

    let case_d =
        make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_scalar);
    let case_l = make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_ok);
    let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
    weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Displacement/stress still combine — the frame guard does not poison the
    // independently-valid superposition.
    assert!(
        result_map.contains_key(&Value::String("displacement".to_string())),
        "displacement must still be combined despite the non-3×3 frame"
    );

    let frame = result_map
        .get(&Value::String("frame".to_string()))
        .expect("result must have 'frame' key");
    assert!(
        frame.is_undef(),
        "frame must collapse to Undef when the reference frame codomain is not 3×3"
    );
}

// ── linear_combine multi-case LRFD happy path ───────────────────────────

/// Shared body for the Map-shape and SI-shape LRFD weighted-sum tests.
/// `make_er(displacement, stress)` builds one per-case ElasticResult;
/// calling it twice with different builders verifies both shapes produce
/// identical numerical output.
fn run_linear_combine_lrfd_body(make_er: impl Fn(Value, Value) -> Value) {
    // Two cases "D" and "L" with the LRFD combination 1.4D + 1.7L.
    // Expected combined disp: [1.4*1+1.7*10, 1.4*2+1.7*20] = [18.4, 36.8]
    // Expected combined stress: [1.4*100+1.7*1000, 1.4*200+1.7*2000] = [1840, 3680]
    let axis = vec![0.0, 1.0];

    let d_disp = wrap_sampled_field(
        make_sampled_1d("disp_d", axis.clone(), vec![1.0, 2.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let d_stress = wrap_sampled_field(
        make_sampled_1d("stress_d", axis.clone(), vec![100.0, 200.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let l_disp = wrap_sampled_field(
        make_sampled_1d("disp_l", axis.clone(), vec![10.0, 20.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let l_stress = wrap_sampled_field(
        make_sampled_1d("stress_l", axis.clone(), vec![1000.0, 2000.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );

    let case_d = make_er(d_disp, d_stress);
    let case_l = make_er(l_disp, l_stress);
    let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("D".to_string()), Value::Real(1.4));
    weights_map.insert(Value::String("L".to_string()), Value::Real(1.7));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
    assert!(!result.is_undef(), "linear_combine should return a Map");

    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    let disp = result_map
        .get(&Value::String("displacement".to_string()))
        .expect("result must have 'displacement' key");
    let disp_sf = extract_sampled(disp);
    assert!(
        approx_eq_slice(&disp_sf.data, &[18.4, 36.8], 1e-9),
        "displacement data mismatch: {:?}",
        disp_sf.data
    );

    let stress = result_map
        .get(&Value::String("stress".to_string()))
        .expect("result must have 'stress' key");
    let stress_sf = extract_sampled(stress);
    assert!(
        approx_eq_slice(&stress_sf.data, &[1840.0, 3680.0], 1e-9),
        "stress data mismatch: {:?}",
        stress_sf.data
    );

    let mvm = result_map
        .get(&Value::String("max_von_mises".to_string()))
        .expect("result must have 'max_von_mises' key");
    match mvm {
        Value::Real(v) => assert!((v - 3680.0).abs() <= 1e-9, "max_von_mises mismatch: {}", v),
        other => panic!("expected Value::Real for max_von_mises, got {:?}", other),
    }
}

#[test]
fn linear_combine_lrfd_d_and_l_produces_correct_weighted_sum() {
    run_linear_combine_lrfd_body(make_fixture_elastic_result_with_fields);
}

// SI per-case ElasticResults (solve_load_cases real-solver shape) must
// produce identical output to Map per-cases for the same LRFD fixture.
#[test]
fn linear_combine_structure_instance_per_case_superposes_not_undef() {
    run_linear_combine_lrfd_body(make_elastic_result_si_with_fields);
}

#[test]
fn linear_combine_negative_weight_produces_signed_difference() {
    // Negative weights are valid (e.g. 1.4D - 0.7L LRFD code combination).
    // Pins IEEE-754 multiply-and-add behaviour for negative weight values.
    // A = [10.0, 20.0], B = [4.0, 8.0], weights {A: 1.4, B: -0.7}
    // expected = [1.4*10 - 0.7*4, 1.4*20 - 0.7*8] = [14.0-2.8, 28.0-5.6] = [11.2, 22.4]
    let axis = vec![0.0, 1.0];
    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis.clone(), vec![10.0, 20.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis.clone(), vec![100.0, 200.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = wrap_sampled_field(
        make_sampled_1d("db", axis.clone(), vec![4.0, 8.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", axis.clone(), vec![40.0, 80.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
    let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

    let mut weights_map = BTreeMap::new();
    weights_map.insert(Value::String("A".to_string()), Value::Real(1.4));
    weights_map.insert(Value::String("B".to_string()), Value::Real(-0.7));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
    assert!(!result.is_undef());
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    let disp = result_map
        .get(&Value::String("displacement".to_string()))
        .expect("result must have 'displacement' key");
    let disp_sf = extract_sampled(disp);
    assert!(
        approx_eq_slice(&disp_sf.data, &[11.2, 22.4], 1e-9),
        "displacement data mismatch with negative weight: {:?}",
        disp_sf.data
    );
    // stress = [1.4*100 - 0.7*40, 1.4*200 - 0.7*80] = [140-28, 280-56] = [112, 224]
    let stress = result_map
        .get(&Value::String("stress".to_string()))
        .expect("result must have 'stress' key");
    let stress_sf = extract_sampled(stress);
    assert!(
        approx_eq_slice(&stress_sf.data, &[112.0, 224.0], 1e-9),
        "stress data mismatch with negative weight: {:?}",
        stress_sf.data
    );
    // max_von_mises = max(|[112, 224]|) = 224.0
    match result_map
        .get(&Value::String("max_von_mises".to_string()))
        .unwrap()
    {
        Value::Real(v) => assert!((v - 224.0).abs() <= 1e-9, "max_von_mises: {}", v),
        other => panic!("expected Real, got {:?}", other),
    }
}

// ── linear_combine mesh/codomain/source incompatibility rejection ────────

#[test]
fn linear_combine_displacement_grid_axis_lengths_mismatch_returns_undef() {
    // Case A displacement has 5 grid points, case B has 4 — mismatch → Undef.
    let a_disp = wrap_sampled_field(
        make_sampled_1d(
            "da",
            vec![0.0, 1.0, 2.0, 3.0, 4.0],
            vec![1.0, 2.0, 3.0, 4.0, 5.0],
        ),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d(
            "sa",
            vec![0.0, 1.0, 2.0, 3.0, 4.0],
            vec![10.0, 20.0, 30.0, 40.0, 50.0],
        ),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = wrap_sampled_field(
        make_sampled_1d("db", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", vec![0.0, 1.0, 2.0, 3.0], vec![10.0, 20.0, 30.0, 40.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
    let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_stress_grid_bounds_min_mismatch_returns_undef() {
    // Cases share displacement grids but stress grids differ in bounds_min.
    let axis_a = vec![0.0, 1.0, 2.0];
    let axis_b = vec![1.0, 2.0, 3.0]; // different bounds
    let shared = wrap_sampled_field(
        make_sampled_1d("d", axis_a.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis_a.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", axis_b, vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(shared.clone(), a_stress);
    let case_b = make_fixture_elastic_result_with_fields(shared, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

/// Per-case stress fields on one grid whose payloads differ in length
/// (stride 1 vs 2) cannot be superposed, so the combination is Undef.
#[test]
fn linear_combine_stress_same_grid_different_data_length_returns_undef() {
    let axis = vec![0.0, 1.0, 2.0];
    let shared_disp = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", axis, vec![10.0, 11.0, 20.0, 21.0, 30.0, 31.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
    let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_codomain_type_mismatch_returns_undef() {
    // Case A stress has Real codomain, case B has Pressure codomain.
    let axis = vec![0.0, 1.0, 2.0];
    let shared_disp = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        },
    );
    let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
    let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_displacement_non_sampled_source_returns_undef() {
    // Case B's displacement has FieldSourceKind::Analytical — non-Sampled → Undef.
    let axis = vec![0.0, 1.0, 2.0];
    let shared_stress = wrap_sampled_field(
        make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis, vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = Value::Field {
        domain_type: Type::dimensionless_scalar(),
        codomain_type: Type::dimensionless_scalar(),
        source: FieldSourceKind::Analytical,
        lambda: Arc::new(Value::Undef),
    };
    let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
    let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_displacement_sampled_with_non_sampledfield_lambda_returns_undef() {
    // Case B's displacement is Sampled-source but lambda is Value::Undef (degenerate).
    let axis = vec![0.0, 1.0, 2.0];
    let shared_stress = wrap_sampled_field(
        make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis, vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = Value::Field {
        domain_type: Type::dimensionless_scalar(),
        codomain_type: Type::dimensionless_scalar(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::Undef), // Sampled but non-SampledField lambda
    };
    let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
    let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

// ── linear_combine Pressure codomain preservation ────────────────────────

#[test]
fn linear_combine_pressure_codomain_stress_preserves_dimension() {
    // Both cases have Pressure-codomain stress. The combined result must:
    //   1. propagate codomain_type = Type::Scalar { PRESSURE } (not coerce to Real)
    //   2. produce correct weighted data
    //   3. compute max_von_mises over the combined Pressure-valued data
    let axis = vec![0.0, 1.0];
    let pressure = Type::Scalar {
        dimension: DimensionVector::PRESSURE,
    };

    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis.clone(), vec![1.0, 2.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = wrap_sampled_field(
        make_sampled_1d("db", axis.clone(), vec![1.0, 2.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );

    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis.clone(), vec![100e6, 250e6]),
        Type::dimensionless_scalar(),
        pressure.clone(),
    );
    let b_stress = wrap_sampled_field(
        make_sampled_1d("sb", axis.clone(), vec![150e6, 200e6]),
        Type::dimensionless_scalar(),
        pressure.clone(),
    );

    let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
    let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
    assert!(!result.is_undef());

    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Stress field must preserve Pressure codomain_type.
    let stress_field = result_map
        .get(&Value::String("stress".to_string()))
        .expect("result must have 'stress' key");
    match stress_field {
        Value::Field { codomain_type, .. } => {
            assert_eq!(*codomain_type, pressure, "codomain_type must be Pressure");
        }
        other => panic!("expected Value::Field, got {:?}", other),
    }

    // Combined stress data: [100e6+150e6, 250e6+200e6] = [250e6, 450e6].
    let stress_sf = extract_sampled(stress_field);
    assert!(
        approx_eq_slice(&stress_sf.data, &[250e6, 450e6], 1.0),
        "stress data mismatch: {:?}",
        stress_sf.data
    );

    // max_von_mises = 450e6.
    match result_map
        .get(&Value::String("max_von_mises".to_string()))
        .unwrap()
    {
        Value::Real(v) => assert!((v - 450e6).abs() <= 1.0, "max_von_mises: {}", v),
        other => panic!("expected Real, got {:?}", other),
    }
}

// ── linear_combine NaN safety ────────────────────────────────────────────

#[test]
fn linear_combine_combined_stress_with_nan_yields_finite_max_von_mises() {
    // If one stress data element propagates to NaN (e.g. from a NaN input),
    // max_von_mises should be the max of the *finite* values, not NaN.
    // Consistent with envelope_reduce's is_finite discipline.
    let axis = vec![0.0, 1.0, 2.0];

    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // Stress data with NaN at index 1.
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis.clone(), vec![100.0, f64::NAN, 300.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );

    let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
    let mcr = multi_case_result_value(&[("A", case_a)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
    assert!(!result.is_undef());

    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // max_von_mises must be finite — NaN at index 1 is skipped.
    // Finite values: |100.0|=100.0, |300.0|=300.0 → max = 300.0.
    match result_map
        .get(&Value::String("max_von_mises".to_string()))
        .unwrap()
    {
        Value::Real(v) => {
            assert!(v.is_finite(), "max_von_mises must be finite, got {}", v);
            assert!(
                (*v - 300.0).abs() <= 1e-9,
                "max_von_mises must be 300.0, got {}",
                v
            );
        }
        other => panic!("expected Value::Real, got {:?}", other),
    }
}

// ── linear_combine all-non-finite stress → Undef max_von_mises ──────────

#[test]
fn linear_combine_all_nonfinite_stress_yields_undef_max_von_mises() {
    // When all combined stress data is non-finite (e.g. all NaN), the
    // max_von_mises slot must be Value::Undef — not Value::Real(0.0).
    // RED: `linear_combine`'s former fold(0.0, f64::max) collapsed the
    // empty/all-non-finite filter result to Real(0.0), which is
    // indistinguishable from genuine zero stress.
    // After step-5 lands the reduce(f64::max) returns None → Undef.
    let axis = vec![0.0, 1.0, 2.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // All stress data is NaN — no finite values.
    let stress_field = wrap_sampled_field(
        make_sampled_1d("s", axis, vec![f64::NAN, f64::NAN, f64::NAN]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
    // The function should not return Undef wholesale — only the
    // max_von_mises slot is Undef; the displacement field is still present.
    assert!(
        !result.is_undef(),
        "linear_combine must return a Map even when all stress is NaN"
    );
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Displacement must still be present.
    assert!(
        result_map.contains_key(&Value::String("displacement".to_string())),
        "result must contain displacement even when stress is all-NaN"
    );

    // max_von_mises must be Undef — distinguishable from genuine zero stress.
    let mvm = result_map
        .get(&Value::String("max_von_mises".to_string()))
        .expect("result must have 'max_von_mises' key");
    assert!(
        mvm.is_undef(),
        "max_von_mises must be Value::Undef when all stress is non-finite, \
             got {:?} — must be distinguishable from genuine zero stress",
        mvm
    );
}

#[test]
fn linear_combine_empty_stress_buffer_yields_undef_max_von_mises() {
    // When the stress SampledField has zero data points (n_stress = 0),
    // combined_stress is an empty Vec.  reduce(f64::max) on an empty
    // iterator returns None → max_von_mises must be Value::Undef.
    //
    // This pins the second None-branch of the reduce logic: the
    // all-non-finite test (above) exercises "non-empty but all-NaN";
    // this test exercises "empty buffer" directly.  A future refactor
    // reintroducing fold(0.0, f64::max) on an empty buffer would
    // collapse this to Real(0.0) and be caught immediately.
    let axis = vec![0.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis, vec![1.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // Stress field with zero data points — construct directly since
    // make_sampled_1d panics on empty axis.
    let empty_stress_sf = SampledField {
        name: "s".to_string(),
        kind: SampledGridKind::Regular1D,
        bounds_min: vec![0.0],
        bounds_max: vec![0.0],
        spacing: vec![1.0],
        axis_grids: vec![vec![]],
        interpolation: InterpolationKind::Linear,
        data: vec![],
        oob_emitted: AtomicBool::new(false),
    };
    let stress_field = wrap_sampled_field(empty_stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
    assert!(
        !result.is_undef(),
        "linear_combine must return a Map even when stress buffer is empty"
    );
    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };

    // Displacement field must still be produced.
    assert!(
        result_map.contains_key(&Value::String("displacement".to_string())),
        "result must contain displacement even when stress buffer is empty"
    );

    // max_von_mises must be Undef — empty buffer is distinct from genuine
    // zero stress (which would have finite data summing to zero).
    let mvm = result_map
        .get(&Value::String("max_von_mises".to_string()))
        .expect("result must have 'max_von_mises' key");
    assert!(
        mvm.is_undef(),
        "max_von_mises must be Value::Undef when stress buffer is empty (n_stress=0), \
             got {:?} — empty buffer is distinct from genuine zero stress",
        mvm
    );
}

// ── linear_combine malformed ElasticResult Map rejection ─────────────────

#[test]
fn linear_combine_case_missing_displacement_key_returns_undef() {
    // Case A's ElasticResult Map has no "displacement" key (only stress etc.)
    let axis = vec![0.0, 1.0, 2.0];
    let stress_field = wrap_sampled_field(
        make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // Build a partial ElasticResult missing the displacement key.
    let mut partial = BTreeMap::new();
    partial.insert(Value::String("stress".to_string()), stress_field);
    partial.insert(
        Value::String("max_von_mises".to_string()),
        Value::Real(30.0),
    );
    partial.insert(Value::String("converged".to_string()), Value::Bool(true));
    partial.insert(Value::String("iterations".to_string()), Value::Int(0));
    let partial_case = Value::Map(partial);

    let mcr = multi_case_result_value(&[("A", partial_case)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_case_missing_stress_key_returns_undef() {
    // Case A's ElasticResult Map has no "stress" key (only displacement etc.)
    let axis = vec![0.0, 1.0, 2.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis, vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    // Build a partial ElasticResult missing the stress key.
    let mut partial = BTreeMap::new();
    partial.insert(Value::String("displacement".to_string()), disp_field);
    partial.insert(Value::String("max_von_mises".to_string()), Value::Real(3.0));
    partial.insert(Value::String("converged".to_string()), Value::Bool(true));
    partial.insert(Value::String("iterations".to_string()), Value::Int(0));
    let partial_case = Value::Map(partial);

    let mcr = multi_case_result_value(&[("A", partial_case)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

// ── linear_combine NaN/Inf weight rejection ──────────────────────────────

#[test]
fn linear_combine_nan_weight_returns_undef() {
    // A NaN weight would poison the accumulator and cause max_von_mises to
    // collapse to 0.0 (via the is_finite filter). Reject at the weight-
    // validation stage instead — matching the silent-Undef discipline.
    let axis = vec![0.0, 1.0, 2.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let stress_field = wrap_sampled_field(
        make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(f64::NAN));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef(),
        "NaN weight must reject to Undef"
    );
}

#[test]
fn linear_combine_inf_weight_returns_undef() {
    // ±Inf weights would poison the accumulator just as NaN does.
    // This is a regression-pin test: `linear_combine`'s is_finite() weight
    // guard already rejects ±Inf, so it passes against current code.
    // It locks the guard in place before the weight-extraction rewrite in
    // step-3 (dimensionless-only Scalar match).
    let axis = vec![0.0, 1.0, 2.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let stress_field = wrap_sampled_field(
        make_sampled_1d("s", axis, vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);

    // +Inf weight must reject to Undef.
    let mut wm_pos = BTreeMap::new();
    wm_pos.insert(Value::String("A".to_string()), Value::Real(f64::INFINITY));
    assert!(
        eval_fea("linear_combine", &[mcr.clone(), Value::Map(wm_pos)])
            .unwrap()
            .is_undef(),
        "+Inf weight must reject to Undef"
    );

    // -Inf weight must reject to Undef.
    let mut wm_neg = BTreeMap::new();
    wm_neg.insert(
        Value::String("A".to_string()),
        Value::Real(f64::NEG_INFINITY),
    );
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm_neg)])
            .unwrap()
            .is_undef(),
        "-Inf weight must reject to Undef"
    );
}

// ── linear_combine dimensionful scalar weight rejection ──────────────────

#[test]
fn linear_combine_dimensionful_scalar_weight_returns_undef() {
    // A Value::Scalar with a non-dimensionless dimension (e.g. 1.4 m) must
    // reject to Undef. RED: `linear_combine`'s former weight_val.as_f64()
    // silently accepts the SI-numeric component (1.4) regardless of dimension,
    // so the call succeeds and returns a Map. After step-3 lands the explicit
    // pattern match rejects non-dimensionless Value::Scalar.
    let axis = vec![0.0, 1.0, 2.0];
    let disp_field = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let stress_field = wrap_sampled_field(
        make_sampled_1d("s", axis, vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);

    // Weight is 1.4 m — a dimensionful scalar (LENGTH dimension).
    let mut wm = BTreeMap::new();
    wm.insert(
        Value::String("A".to_string()),
        Value::Scalar {
            si_value: 1.4,
            dimension: DimensionVector::LENGTH,
        },
    );
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef(),
        "dimensionful scalar weight (1.4 m) must reject to Undef"
    );
}

// ── linear_combine stress-field source rejection (symmetric with disp) ───

#[test]
fn linear_combine_stress_non_sampled_source_returns_undef() {
    // Case B's stress has FieldSourceKind::Analytical — non-Sampled → Undef.
    // Symmetric to linear_combine_displacement_non_sampled_source_returns_undef.
    let axis = vec![0.0, 1.0, 2.0];
    let shared_disp = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis, vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = Value::Field {
        domain_type: Type::dimensionless_scalar(),
        codomain_type: Type::dimensionless_scalar(),
        source: FieldSourceKind::Analytical,
        lambda: Arc::new(Value::Undef),
    };
    let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
    let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

#[test]
fn linear_combine_stress_sampled_with_non_sampledfield_lambda_returns_undef() {
    // Case B's stress is Sampled-source but lambda is Value::Undef (degenerate).
    // Symmetric to linear_combine_displacement_sampled_with_non_sampledfield_lambda_returns_undef.
    let axis = vec![0.0, 1.0, 2.0];
    let shared_disp = wrap_sampled_field(
        make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_stress = wrap_sampled_field(
        make_sampled_1d("sa", axis, vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_stress = Value::Field {
        domain_type: Type::dimensionless_scalar(),
        codomain_type: Type::dimensionless_scalar(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::Undef), // Sampled but non-SampledField lambda
    };
    let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
    let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

// ── linear_combine Int weight accepted ───────────────────────────────────

#[test]
fn linear_combine_int_weight_accepted() {
    // Value::Int is a valid weight (as_f64() returns Some and the result is
    // finite). Pinned because the doc lists Int as accepted and a match that
    // accidentally restricts to Real would silently break integer weights.
    let axis = vec![0.0, 1.0, 2.0];
    let disp_sf = make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]);
    let disp_field = wrap_sampled_field(disp_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
    let stress_sf = make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]);
    let stress_field = wrap_sampled_field(stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
    let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
    let mcr = multi_case_result_value(&[("A", case_a)]);

    let mut wm = BTreeMap::new();
    // Int weight 2 — must be treated identically to Real(2.0).
    wm.insert(Value::String("A".to_string()), Value::Int(2));

    let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
    assert!(!result.is_undef(), "Int weight must be accepted");

    let result_map = match &result {
        Value::Map(m) => m,
        other => panic!("expected Value::Map, got {:?}", other),
    };
    let disp = result_map
        .get(&Value::String("displacement".to_string()))
        .unwrap();
    let disp_sf = extract_sampled(disp);
    assert_eq!(
        disp_sf.data,
        vec![2.0, 4.0, 6.0],
        "Int(2) weight must double displacement"
    );
}

// ── linear_combine displacement codomain mismatch ────────────────────────

#[test]
fn linear_combine_displacement_codomain_type_mismatch_returns_undef() {
    // Case A displacement has Real codomain, case B has Pressure codomain.
    // Symmetric to linear_combine_codomain_type_mismatch_returns_undef
    // (which only tests stress codomain mismatch).
    let axis = vec![0.0, 1.0, 2.0];
    let shared_stress = wrap_sampled_field(
        make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let a_disp = wrap_sampled_field(
        make_sampled_1d("da", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let b_disp = wrap_sampled_field(
        make_sampled_1d("db", axis.clone(), vec![1.0, 2.0, 3.0]),
        Type::dimensionless_scalar(),
        Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        }, // codomain mismatch
    );
    let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
    let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
    let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
    let mut wm = BTreeMap::new();
    wm.insert(Value::String("A".to_string()), Value::Real(1.0));
    wm.insert(Value::String("B".to_string()), Value::Real(1.0));
    assert!(
        eval_fea("linear_combine", &[mcr, Value::Map(wm)])
            .unwrap()
            .is_undef()
    );
}

// ── task 3029: fea::diagnose unit tests (multi-load-case FEA #10) ─────────

// step-5 (RED): empty weights map → MultiLoadEmptyWeights diagnostic.
// Mirrors the trigger in linear_combine_empty_weights_returns_undef. RED
// until fea::diagnose is introduced in step-6.
#[test]
fn diagnose_linear_combine_empty_weights() {
    let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
    let empty_weights = Value::Map(BTreeMap::new());
    let diag = diagnose("linear_combine", &[mcr, empty_weights])
        .expect("empty weights must produce a diagnostic");
    assert_eq!(
        diag.code,
        Some(reify_core::DiagnosticCode::MultiLoadEmptyWeights)
    );
    assert_eq!(
        diag.message,
        "linear_combine: weights map is empty. Specify at least one weighted base case."
    );
}

// step-7 (RED): weights map references an unknown (misspelled) case →
// MultiLoadUnknownCaseInWeights, with the available case names sorted and
// comma-space joined. RED until the unknown-case arm lands in step-8.
#[test]
fn diagnose_linear_combine_unknown_case() {
    let mcr = multi_case_result_value(&[
        ("operating", make_fixture_elastic_result(0)),
        ("overload", make_fixture_elastic_result(0)),
    ]);
    let mut weights = BTreeMap::new();
    weights.insert(Value::String("operatng".to_string()), Value::Real(1.0));
    let diag = diagnose("linear_combine", &[mcr, Value::Map(weights)])
        .expect("unknown case must produce a diagnostic");
    assert_eq!(
        diag.code,
        Some(reify_core::DiagnosticCode::MultiLoadUnknownCaseInWeights)
    );
    assert_eq!(
        diag.message,
        "linear_combine: weights map references unknown case 'operatng'. Available cases: [operating, overload]. Did you misspell the case name?"
    );
}

// step-9 (RED): two cases whose displacement fields use incompatible meshes
// (different grid lengths → metadata_matches false) → MultiLoadIncompatibleMeshes.
// The first weighted case (BTreeMap key order → 'operating') is the reference
// (<name1>); the first case whose field metadata mismatches it ('overload')
// is named in <name2>. A grid-length mismatch is the structural proxy for
// differing mesh_size / element_order in ElasticOptions. RED until the
// incompatible-mesh arm lands in step-10.
/// Shared body for the Map-shape and SI-shape incompatible-mesh diagnose tests.
/// `make_er(displacement, stress)` builds one per-case ElasticResult.
///
/// 'operating' has 5 grid points; 'overload' has 4 — grid-length mismatch is
/// the proxy for differing mesh_size / element_order in ElasticOptions.
fn run_diagnose_linear_combine_incompatible_meshes_body(
    make_er: impl Fn(Value, Value) -> Value,
) {
    let op_disp = wrap_sampled_field(
        make_sampled_1d(
            "od",
            vec![0.0, 1.0, 2.0, 3.0, 4.0],
            vec![1.0, 2.0, 3.0, 4.0, 5.0],
        ),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let op_stress = wrap_sampled_field(
        make_sampled_1d(
            "os",
            vec![0.0, 1.0, 2.0, 3.0, 4.0],
            vec![10.0, 20.0, 30.0, 40.0, 50.0],
        ),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let ov_disp = wrap_sampled_field(
        make_sampled_1d("vd", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let ov_stress = wrap_sampled_field(
        make_sampled_1d("vs", vec![0.0, 1.0, 2.0, 3.0], vec![10.0, 20.0, 30.0, 40.0]),
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
    );
    let operating = make_er(op_disp, op_stress);
    let overload = make_er(ov_disp, ov_stress);
    let mcr = multi_case_result_value(&[("operating", operating), ("overload", overload)]);
    let mut weights = BTreeMap::new();
    weights.insert(Value::String("operating".to_string()), Value::Real(1.0));
    weights.insert(Value::String("overload".to_string()), Value::Real(1.0));
    let diag = diagnose("linear_combine", &[mcr, Value::Map(weights)])
        .expect("incompatible meshes must produce a diagnostic");
    assert_eq!(
        diag.code,
        Some(reify_core::DiagnosticCode::MultiLoadIncompatibleMeshes)
    );
    assert_eq!(
        diag.message,
        "linear_combine: cases 'operating' and 'overload' use incompatible meshes \
             (different mesh_size or element_order in their ElasticOptions). \
             Superposition requires matching mesh / element-order layouts. \
             Re-solve with consistent options or compute envelopes instead."
    );
}

#[test]
fn diagnose_linear_combine_incompatible_meshes() {
    run_diagnose_linear_combine_incompatible_meshes_body(
        make_fixture_elastic_result_with_fields,
    );
}

// amend (task 3029): regression guard for the reviewer-flagged ordering
// divergence. A weight entry naming an EXISTING case whose value is a
// non-Map (e.g. a bare Int, not an ElasticResult struct) is where
// linear_combine bails — undiagnosed — at its case-container check, BEFORE it
// examines any later weight entry. diagnose must mirror that per-entry bail:
// visiting the non-Map case 'aaa' first (BTreeMap key order: 'aaa' < 'zzz')
// must yield None, NOT a spurious MultiLoadUnknownCaseInWeights for the
// later unknown case 'zzz'. (Before the phase-1 case-value-Map check was
// hoisted ahead of the later entries, diagnose mis-emitted unknown-case for
// 'zzz' even though linear_combine's real Undef cause was the non-Map 'aaa'.)
#[test]
fn diagnose_linear_combine_non_map_case_before_unknown_stays_undiagnosed() {
    let mcr = multi_case_result_value(&[("aaa", Value::Int(5))]);
    let mut weights = BTreeMap::new();
    weights.insert(Value::String("aaa".to_string()), Value::Real(1.0));
    weights.insert(Value::String("zzz".to_string()), Value::Real(1.0));
    assert!(
        diagnose("linear_combine", &[mcr, Value::Map(weights)]).is_none(),
        "a non-Map case value at an earlier weight entry must stay undiagnosed \
             (mirroring linear_combine's per-entry bail), not be misattributed to \
             the later unknown-case entry"
    );
}

// SI per-case ElasticResults (solve_load_cases shape) must trigger the same
// MultiLoadIncompatibleMeshes diagnostic as Map per-cases for identical mesh
// mismatch — verifying the diagnose-mirrors-linear_combine invariant holds
// for real-solver inputs.
#[test]
fn diagnose_linear_combine_incompatible_meshes_over_structure_instance_cases() {
    run_diagnose_linear_combine_incompatible_meshes_body(make_elastic_result_si_with_fields);
}
