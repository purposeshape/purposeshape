use crate::eval_builtin;
use crate::loop_closure_value::JointValue;
use crate::test_fixtures::{
    angle_range_0_to_pi, axis_x_unit, axis_y_unit, axis_z_unit, cylindrical_z_joint,
    length_range_0_to_1m, offset_prismatic_x, offset_revolute_z, planar_xy_joint,
    spherical_joint, two_link_offset_chain,
};
use reify_ir::Value;

/// The subset of `crate::joints::JOINT_KINDS` whose motion variables span
/// more than one f64 — planar (3), spherical (4 storage / 3 manifold DOF),
/// cylindrical (2).  After KCC-γ widening (PRD §5.2), every kind in this
/// list returns a non-Scalar `JointValue::{Planar,Sphere,Cyl}` from
/// `joint_range_midpoint` and the chain machinery accepts those variants
/// directly without bridging through a flat f64 vector.  See the contract
/// tests below for the JOINT_KINDS-iteration partition guard.
const MULTI_DOF_KINDS: &[&str] = &["planar", "spherical", "cylindrical"];

fn prismatic_x() -> Value {
    eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()])
}

fn revolute_z() -> Value {
    eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()])
}

/// Extract the translation Vector3 from a Transform; helper for tests.
fn translation_xyz(t: &Value) -> [f64; 3] {
    let translation = match t {
        Value::Transform { translation, .. } => translation.as_ref(),
        other => panic!("expected Transform, got {other:?}"),
    };
    let comps = match translation {
        Value::Vector(v) if v.len() == 3 => v,
        other => panic!("expected Vector3 translation, got {other:?}"),
    };
    [
        comps[0].as_f64().unwrap(),
        comps[1].as_f64().unwrap(),
        comps[2].as_f64().unwrap(),
    ]
}

/// Extract orientation (w, x, y, z) from a Transform.
fn rotation_wxyz(t: &Value) -> (f64, f64, f64, f64) {
    let rot = match t {
        Value::Transform { rotation, .. } => rotation.as_ref(),
        other => panic!("expected Transform, got {other:?}"),
    };
    match rot {
        Value::Orientation { w, x, y, z } => (*w, *x, *y, *z),
        other => panic!("expected Orientation, got {other:?}"),
    }
}

// ── chain_transform tests ────────────────────────────────────────────

#[test]
fn chain_transform_empty_chain_returns_identity() {
    let result = super::chain_transform(&[], &[]).expect("identity Transform");
    let trans = translation_xyz(&result);
    assert!(trans[0].abs() < 1e-12 && trans[1].abs() < 1e-12 && trans[2].abs() < 1e-12);
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!((w - 1.0).abs() < 1e-12);
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12);
}

#[test]
fn chain_transform_single_prismatic_x_at_half_metre() {
    let chain = vec![prismatic_x()];
    // KCC-γ: chain_transform now takes &[JointValue] directly — the
    // f64-per-joint shim via `flatten_dofs` is gone; tests pass typed
    // `JointValue::Scalar` slots straight through.
    let vals = vec![JointValue::Scalar(0.5)];
    let result = super::chain_transform(&chain, &vals).expect("Transform");
    let trans = translation_xyz(&result);
    assert!((trans[0] - 0.5).abs() < 1e-12);
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!((w - 1.0).abs() < 1e-12);
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12);
}

#[test]
fn chain_transform_two_prismatic_x_compose_left_to_right() {
    let chain = vec![prismatic_x(), prismatic_x()];
    let vals = vec![JointValue::Scalar(0.3), JointValue::Scalar(0.5)];
    let result = super::chain_transform(&chain, &vals).expect("Transform");
    let trans = translation_xyz(&result);
    assert!(
        (trans[0] - 0.8).abs() < 1e-12,
        "expected translation_x = 0.8, got {}",
        trans[0]
    );
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
}

#[test]
fn chain_transform_prismatic_then_revolute() {
    // chain = [prismatic_x at 0.5m, revolute_z at π/2]
    // After prismatic: T1 has translation [0.5,0,0], rot identity.
    // After revolute composed: rotation = rot_z(π/2), translation
    // unchanged ([0.5,0,0]) because R1*t2 + t1 with t2=0 ⇒ t1 = [0.5,0,0].
    let chain = vec![prismatic_x(), revolute_z()];
    let vals = vec![
        JointValue::Scalar(0.5),
        JointValue::Scalar(std::f64::consts::FRAC_PI_2),
    ];
    let result = super::chain_transform(&chain, &vals).expect("Transform");
    let trans = translation_xyz(&result);
    assert!((trans[0] - 0.5).abs() < 1e-12);
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
    let (w, _x, _y, z) = rotation_wxyz(&result);
    let half = std::f64::consts::FRAC_PI_4;
    assert!((w - half.cos()).abs() < 1e-12 || (w + half.cos()).abs() < 1e-12);
    assert!((z.abs() - half.sin()).abs() < 1e-12);
}

#[test]
fn chain_transform_length_mismatch_returns_none() {
    let chain = vec![prismatic_x(), prismatic_x()];
    let short = vec![JointValue::Scalar(0.3)];
    let long = vec![
        JointValue::Scalar(0.3),
        JointValue::Scalar(0.5),
        JointValue::Scalar(0.1),
    ];
    assert!(super::chain_transform(&chain, &short).is_none());
    assert!(super::chain_transform(&chain, &long).is_none());
}

// ── loop_residual_twist tests ────────────────────────────────────────

#[test]
fn loop_residual_twist_identical_chains_zero() {
    let a = vec![prismatic_x()];
    let b = vec![prismatic_x()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let vals_b = vec![JointValue::Scalar(0.5)];
    let twist: [f64; 6] =
        super::loop_residual_twist(&a, &vals_a, &b, &vals_b).expect("twist");
    for v in twist.iter() {
        assert!(v.abs() < 1e-12, "expected zero twist, got {twist:?}");
    }
}

#[test]
fn loop_residual_twist_prismatic_diff_in_x() {
    // chain_a = prismatic_x at 0.5m, chain_b = prismatic_x at 0.3m.
    // T_a inverse * T_b = pure translation (-0.2, 0, 0). log of that is
    // a twist with angular = 0 and linear = (-0.2, 0, 0).
    let a = vec![prismatic_x()];
    let b = vec![prismatic_x()];
    let vals_a = vec![JointValue::Scalar(0.5)];
    let vals_b = vec![JointValue::Scalar(0.3)];
    let twist =
        super::loop_residual_twist(&a, &vals_a, &b, &vals_b).expect("twist");
    // [ω_x, ω_y, ω_z, v_x, v_y, v_z]
    assert!(twist[0].abs() < 1e-12);
    assert!(twist[1].abs() < 1e-12);
    assert!(twist[2].abs() < 1e-12);
    assert!(
        (twist[3] + 0.2).abs() < 1e-12,
        "expected v_x ≈ -0.2, got {}",
        twist[3]
    );
    assert!(twist[4].abs() < 1e-12);
    assert!(twist[5].abs() < 1e-12);
}

#[test]
fn loop_residual_twist_two_joint_identical_chains_zero() {
    let a = vec![prismatic_x(), revolute_z()];
    let b = vec![prismatic_x(), revolute_z()];
    let vals_a = vec![
        JointValue::Scalar(0.5),
        JointValue::Scalar(std::f64::consts::FRAC_PI_2),
    ];
    let vals_b = vec![
        JointValue::Scalar(0.5),
        JointValue::Scalar(std::f64::consts::FRAC_PI_2),
    ];
    let twist: [f64; 6] =
        super::loop_residual_twist(&a, &vals_a, &b, &vals_b).expect("twist");
    for v in twist.iter() {
        assert!(v.abs() < 1e-10, "expected ~zero twist, got {twist:?}");
    }
}

#[test]
fn loop_residual_twist_length_mismatch_returns_none() {
    let a = vec![prismatic_x(), prismatic_x()];
    let b = vec![prismatic_x()];
    let vals_one = vec![JointValue::Scalar(0.5)];
    let vals_one_short = vec![JointValue::Scalar(0.3)];
    let vals_two = vec![JointValue::Scalar(0.3), JointValue::Scalar(0.1)];
    // chain_a length mismatches vals_a
    assert!(super::loop_residual_twist(&a, &vals_one, &b, &vals_one_short).is_none());
    // chain_b length mismatches vals_b
    assert!(super::loop_residual_twist(&b, &vals_one, &b, &vals_two).is_none());
}

// ── joint_range_midpoint tests ───────────────────────────────────────

#[test]
fn joint_range_midpoint_prismatic_0_to_1m() {
    // KCC-γ: widened return type — single-DOF kinds wrap their midpoint
    // in `JointValue::Scalar`.
    let j = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let mid = super::joint_range_midpoint(&j).expect("midpoint");
    match mid {
        JointValue::Scalar(s) => assert!((s - 0.5).abs() < 1e-12),
        other => panic!("expected Scalar(0.5), got {other:?}"),
    }
}

#[test]
fn joint_range_midpoint_prismatic_neg_to_pos() {
    let j = eval_builtin(
        "prismatic",
        &[
            axis_x_unit(),
            Value::Range {
                lower: Some(Box::new(Value::length(-2.0))),
                upper: Some(Box::new(Value::length(2.0))),
                lower_inclusive: true,
                upper_inclusive: true,
            },
        ],
    );
    let mid = super::joint_range_midpoint(&j).expect("midpoint");
    match mid {
        JointValue::Scalar(s) => assert!(s.abs() < 1e-12),
        other => panic!("expected Scalar(0), got {other:?}"),
    }
}

#[test]
fn joint_range_midpoint_revolute_0_to_pi() {
    let j = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    let mid = super::joint_range_midpoint(&j).expect("midpoint");
    match mid {
        JointValue::Scalar(s) => {
            assert!((s - std::f64::consts::FRAC_PI_2).abs() < 1e-12)
        }
        other => panic!("expected Scalar(π/2), got {other:?}"),
    }
}

#[test]
fn joint_range_midpoint_revolute_neg_pi_2_to_pi_2() {
    let j = eval_builtin(
        "revolute",
        &[
            axis_z_unit(),
            Value::Range {
                lower: Some(Box::new(Value::angle(-std::f64::consts::FRAC_PI_2))),
                upper: Some(Box::new(Value::angle(std::f64::consts::FRAC_PI_2))),
                lower_inclusive: true,
                upper_inclusive: true,
            },
        ],
    );
    let mid = super::joint_range_midpoint(&j).expect("midpoint");
    match mid {
        JointValue::Scalar(s) => assert!(s.abs() < 1e-12),
        other => panic!("expected Scalar(0), got {other:?}"),
    }
}

#[test]
fn joint_range_midpoint_coupling_delegates_to_parent() {
    let parent = eval_builtin("revolute", &[axis_z_unit(), angle_range_0_to_pi()]);
    let coupling = eval_builtin("couple", &[parent, Value::Real(2.0)]);
    let mid = super::joint_range_midpoint(&coupling).expect("midpoint");
    match mid {
        JointValue::Scalar(s) => assert!(
            (s - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
            "expected π/2, got {s}"
        ),
        other => panic!("expected Scalar(π/2), got {other:?}"),
    }
}

#[test]
fn joint_range_midpoint_missing_range_returns_none() {
    // Build a Map with a "kind" but no "range" key.
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("prismatic".to_string()),
    );
    let j = Value::Map(m);
    assert!(super::joint_range_midpoint(&j).is_none());
}

#[test]
fn joint_range_midpoint_unbounded_returns_none() {
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("prismatic".to_string()),
    );
    m.insert(
        Value::String("range".to_string()),
        Value::Range {
            lower: Some(Box::new(Value::length(0.0))),
            upper: None,
            lower_inclusive: true,
            upper_inclusive: false,
        },
    );
    let j = Value::Map(m);
    assert!(super::joint_range_midpoint(&j).is_none());
}

// ── twist_map_to_array tests ─────────────────────────────────────────

fn real_vec3(c: [f64; 3]) -> Value {
    Value::Vector(c.iter().map(|&x| Value::Real(x)).collect())
}

fn twist_map(fields: &[(&str, Value)]) -> Value {
    Value::Map(
        fields
            .iter()
            .map(|(k, v)| (Value::String(k.to_string()), v.clone()))
            .collect(),
    )
}

#[test]
fn twist_map_to_array_orders_angular_then_linear_and_rejects_malformed() {
    let well_formed = twist_map(&[
        ("angular", real_vec3([1.0, 2.0, 3.0])),
        ("linear", real_vec3([4.0, 5.0, 6.0])),
    ]);
    assert_eq!(
        super::twist_map_to_array(&well_formed),
        Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
    );

    let rejected = [
        ("Real", Value::Real(1.0)),
        ("List of twist Maps", Value::List(vec![well_formed.clone()])),
        (
            "Map missing linear",
            twist_map(&[("angular", real_vec3([1.0, 2.0, 3.0]))]),
        ),
        (
            "non-finite component",
            twist_map(&[
                ("angular", real_vec3([1.0, f64::NAN, 3.0])),
                ("linear", real_vec3([4.0, 5.0, 6.0])),
            ]),
        ),
    ];
    for (label, input) in &rejected {
        assert_eq!(super::twist_map_to_array(input), None, "{label}");
    }
}

// ── chain_jacobian_fd tests ──────────────────────────────────────────

fn assert_columns_close(actual: &[[f64; 6]], expected: &[[f64; 6]], tol: f64, label: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: column count mismatch"
    );
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        for k in 0..6 {
            assert!(
                (a[k] - e[k]).abs() < tol,
                "{label}: col[{i}][{k}] expected {}, got {} (diff {})",
                e[k],
                a[k],
                (a[k] - e[k]).abs(),
            );
        }
    }
}

fn analytic_jacobian_column(joint: &Value) -> [f64; 6] {
    super::twist_map_to_array(&eval_builtin("joint_jacobian", std::slice::from_ref(joint)))
        .unwrap_or_else(|| panic!("joint_jacobian has no single twist column for {joint:?}"))
}

#[test]
fn chain_jacobian_fd_single_prismatic_matches_analytic() {
    let chain = vec![prismatic_x()];
    let analytic = analytic_jacobian_column(&chain[0]);
    let vals = vec![JointValue::Scalar(0.5)];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0], 1e-6).expect("cols");
    assert_eq!(cols.len(), 1);
    assert_columns_close(&cols, &[analytic], 1e-7, "single_prismatic");
}

#[test]
fn chain_jacobian_fd_single_revolute_matches_analytic() {
    let chain = vec![revolute_z()];
    let analytic = analytic_jacobian_column(&chain[0]);
    let vals = vec![JointValue::Scalar(0.0)];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0], 1e-6).expect("cols");
    assert_eq!(cols.len(), 1);
    assert_columns_close(&cols, &[analytic], 1e-7, "single_revolute");
}

#[test]
fn chain_jacobian_fd_two_joint_returns_two_columns() {
    let chain = vec![prismatic_x(), revolute_z()];
    let vals = vec![JointValue::Scalar(0.5), JointValue::Scalar(0.0)];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0, 1], 1e-6).expect("cols");
    assert_eq!(cols.len(), 2);
    for col in &cols {
        for v in col.iter() {
            assert!(v.is_finite(), "expected finite, got {col:?}");
        }
    }
}

#[test]
fn chain_jacobian_fd_out_of_range_returns_none() {
    let chain = vec![prismatic_x()];
    let vals = vec![JointValue::Scalar(0.5)];
    assert!(super::chain_jacobian_fd(&chain, &vals, &[5], 1e-6).is_none());
}

#[test]
fn chain_jacobian_fd_zero_eps_returns_none() {
    let chain = vec![prismatic_x()];
    let vals = vec![JointValue::Scalar(0.5)];
    assert!(super::chain_jacobian_fd(&chain, &vals, &[0], 0.0).is_none());
}

#[test]
fn chain_jacobian_fd_undef_chain_returns_none() {
    let mut bogus = std::collections::BTreeMap::new();
    bogus.insert(
        Value::String("kind".to_string()),
        Value::String("bogus".to_string()),
    );
    let chain = vec![Value::Map(bogus)];
    let vals = vec![JointValue::Scalar(0.5)];
    assert!(super::chain_jacobian_fd(&chain, &vals, &[0], 1e-6).is_none());
}

#[test]
fn chain_jacobian_fd_two_joint_only_second_free_axis_aligned() {
    // chain = [prismatic_x at 0.5m, revolute_z at 0]
    // free index 1 (revolute_z) → column should be axis-aligned around Z
    // (angular ≈ [0,0,1], linear close to zero — exact form depends on
    // the SE(3) chain's left-Jacobian at the trunk; we only assert finite,
    // axis-aligned structure here).
    let chain = vec![prismatic_x(), revolute_z()];
    let vals = vec![JointValue::Scalar(0.5), JointValue::Scalar(0.0)];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[1], 1e-6).expect("cols");
    assert_eq!(cols.len(), 1);
    let col = cols[0];
    for v in col.iter() {
        assert!(v.is_finite(), "expected finite, got {col:?}");
    }
    // Angular: dominant Z component (within 1e-4 of unity at small angle).
    assert!(
        (col[2] - 1.0).abs() < 1e-4,
        "expected angular Z ≈ 1, got {}",
        col[2]
    );
}

#[test]
fn joint_range_midpoint_non_map_returns_none() {
    assert!(super::joint_range_midpoint(&Value::Real(0.5)).is_none());
}

#[test]
fn loop_residual_twist_undef_chain_returns_none() {
    // Hand-built joint Map with bogus kind triggers chain_transform → None.
    let mut bogus = std::collections::BTreeMap::new();
    bogus.insert(
        Value::String("kind".to_string()),
        Value::String("bogus".to_string()),
    );
    let a = vec![Value::Map(bogus)];
    let b = vec![prismatic_x()];
    let vals = vec![JointValue::Scalar(0.0)];
    assert!(super::loop_residual_twist(&a, &vals, &b, &vals).is_none());
}

#[test]
fn chain_transform_invalid_kind_returns_none() {
    // Hand-built joint Map with bogus kind
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("bogus".to_string()),
    );
    let chain = vec![Value::Map(m)];
    let vals = vec![JointValue::Scalar(0.5)];
    assert!(super::chain_transform(&chain, &vals).is_none());
}

// ── fixed-joint chain integration tests ─────────────────────────────

fn fixed_joint() -> Value {
    eval_builtin("fixed", &[])
}

/// A chain containing only a fixed joint must produce the identity
/// Transform — a fixed joint contributes no translation or rotation.
#[test]
fn chain_transform_single_fixed_joint_returns_identity() {
    let chain = vec![fixed_joint()];
    let vals = vec![JointValue::Scalar(0.0)];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a fixed joint");
    let trans = translation_xyz(&result);
    assert!(
        trans[0].abs() < 1e-12 && trans[1].abs() < 1e-12 && trans[2].abs() < 1e-12,
        "expected zero translation, got {trans:?}"
    );
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!(
        (w - 1.0).abs() < 1e-12,
        "expected w ≈ 1.0 (identity rotation), got {w}"
    );
    assert!(
        x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12,
        "expected x,y,z ≈ 0 (identity rotation), got {x},{y},{z}"
    );
}

/// A fixed joint mid-chain contributes identity: the net translation must
/// equal the sum of the two prismatic joints on either side of it.
/// The garbage scalar (1234.5) for the fixed slot proves value_for_joint
/// discards the input — the result is the same as passing 0.0.
#[test]
fn chain_transform_fixed_joint_in_middle_acts_as_identity_contribution() {
    // [prismatic_x @ 0.3m, fixed @ 1234.5 (ignored), prismatic_x @ 0.5m]
    // Expected: total translation_x ≈ 0.8m regardless of the fixed slot's value.
    let chain = vec![prismatic_x(), fixed_joint(), prismatic_x()];
    // The middle Scalar(1234.5) is the fixed joint's placeholder slot —
    // value_for_joint discards it.  Keeping the garbage scalar in the
    // JointValue slot proves the widened signature preserves the same
    // "ignored value" semantics the test originally pinned.
    let vals = vec![
        JointValue::Scalar(0.3),
        JointValue::Scalar(1234.5),
        JointValue::Scalar(0.5),
    ];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some with fixed joint in the middle");
    let trans = translation_xyz(&result);
    assert!(
        (trans[0] - 0.8).abs() < 1e-12,
        "expected translation_x = 0.8, got {}",
        trans[0]
    );
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
}

/// A fixed joint in the chain but NOT in free_indices must not prevent
/// chain_jacobian_fd from assembling the other (free) columns.
///
/// Strengthened: we also assert that the resulting columns equal those of a
/// reference chain with the fixed joint removed entirely (free indices
/// re-indexed to [0, 1]).  This cross-chain comparison proves the fixed
/// joint contributes exactly identity to chain composition — not merely
/// that the output is finite.
#[test]
fn chain_jacobian_fd_with_fixed_joint_outside_free_indices() {
    // chain = [prismatic_x, fixed, revolute_z]
    // free_indices = [0, 2] (the two DOF joints — fixed at index 1 is not free)
    let chain = vec![prismatic_x(), fixed_joint(), revolute_z()];
    let vals = vec![
        JointValue::Scalar(0.5),
        JointValue::Scalar(0.0),
        JointValue::Scalar(0.0),
    ];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0, 2], 1e-6)
        .expect("chain_jacobian_fd must return Some when fixed joint is not in free_indices");
    assert_eq!(cols.len(), 2, "expected 2 columns for 2 free indices");
    for col in &cols {
        for v in col.iter() {
            assert!(
                v.is_finite(),
                "expected all column entries to be finite, got {col:?}"
            );
        }
    }
    // Cross-chain reference: same joints without the fixed slot; free indices [0, 1].
    let vals_ref = vec![JointValue::Scalar(0.5), JointValue::Scalar(0.0)];
    let cols_no_fixed = super::chain_jacobian_fd(
        &[prismatic_x(), revolute_z()],
        &vals_ref,
        &[0, 1],
        1e-6,
    )
    .expect("chain_jacobian_fd reference (no fixed) must return Some");
    assert_columns_close(
        &cols,
        &cols_no_fixed,
        1e-7,
        "fixed_joint_outside_free_indices_vs_reference",
    );
}

/// A fixed joint listed in free_indices must produce a zero-twist column.
/// `value_for_joint` drops the perturbed scalar and returns `Real(0.0)` for
/// both the +eps and −eps evaluations, so `transform_at` receives identical
/// inputs both times — `T_plus == T_minus == identity` — and the
/// central-difference quotient is exactly 0.
#[test]
fn chain_jacobian_fd_with_fixed_joint_in_free_indices_yields_zero_column() {
    let chain = vec![fixed_joint()];
    let vals = vec![JointValue::Scalar(0.0)];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0], 1e-6)
        .expect("chain_jacobian_fd must return Some for a fixed-only chain");
    assert_eq!(cols.len(), 1, "expected 1 column");
    let col = cols[0];
    for (k, &v) in col.iter().enumerate() {
        assert!(
            v.abs() < 1e-10,
            "expected zero-twist column entry [{}], got {}",
            k,
            v
        );
    }
}

// ── planar joint widened tests (KCC-γ step-3) ────────────────────────

/// `joint_range_midpoint` returns `Some(JointValue::Planar([mid_x, mid_y, mid_θ]))`
/// for a planar joint.
///
/// KCC-γ widening (PRD §5.2): planar's 3-DOF free-variable space has three
/// independent range midpoints — wrapped as a `JointValue::Planar([x, y, θ])`
/// triple in canonical storage order (matches `JointValue::Planar` layout
/// and `transform_at("planar", _)`'s `Value::List([length, length, angle])`
/// surface).  `planar_xy_joint()` uses two 0..1m length ranges and a 0..π
/// angle range, so midpoints are `[0.5, 0.5, π/2]`.
#[test]
fn joint_range_midpoint_planar_returns_planar_midpoint() {
    let mid = super::joint_range_midpoint(&planar_xy_joint())
        .expect("joint_range_midpoint must return Some(Planar(..)) for a planar joint");
    match mid {
        JointValue::Planar([x, y, theta]) => {
            assert!((x - 0.5).abs() < 1e-12, "expected x = 0.5, got {x}");
            assert!((y - 0.5).abs() < 1e-12, "expected y = 0.5, got {y}");
            assert!(
                (theta - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
                "expected θ = π/2, got {theta}"
            );
        }
        other => panic!("expected JointValue::Planar([0.5, 0.5, π/2]), got {other:?}"),
    }
}

/// KCC-γ (PRD §5.2): `value_for_joint(planar, Planar([x,y,θ]))` returns
/// the canonical 3-element `Value::List([length(x), length(y), angle(θ)])`
/// surface that `transform_at("planar", _)` consumes.
#[test]
fn value_for_joint_planar_returns_value_list() {
    let jv = JointValue::Planar([0.5, 0.5, std::f64::consts::FRAC_PI_2]);
    let result = super::value_for_joint(&planar_xy_joint(), &jv)
        .expect("value_for_joint must wrap a planar JointValue into a 3-element List");
    match result {
        Value::List(items) => {
            assert_eq!(items.len(), 3, "expected 3-element list, got {items:?}");
            assert_eq!(items[0], Value::length(0.5));
            assert_eq!(items[1], Value::length(0.5));
            assert_eq!(items[2], Value::angle(std::f64::consts::FRAC_PI_2));
        }
        other => panic!("expected Value::List, got {other:?}"),
    }
}

/// KCC-γ: a chain containing only a planar joint with a non-zero x
/// motion variable composes to a pure +X translation Transform with
/// identity rotation.
#[test]
fn chain_transform_planar_only_chain_returns_transform() {
    let chain = vec![planar_xy_joint()];
    let vals = vec![JointValue::Planar([0.5, 0.0, 0.0])];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a planar-only chain");
    let trans = translation_xyz(&result);
    assert!((trans[0] - 0.5).abs() < 1e-12, "expected tx = 0.5, got {}", trans[0]);
    assert!(trans[1].abs() < 1e-12, "expected ty = 0, got {}", trans[1]);
    assert!(trans[2].abs() < 1e-12, "expected tz = 0, got {}", trans[2]);
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!((w - 1.0).abs() < 1e-12, "expected identity rotation w=1, got {w}");
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12);
}

/// KCC-γ: a mixed `[prismatic_x @ 0.5m, planar_xy @ (0.25, 0, 0)]` chain
/// composes the two translations along +X for total 0.75m.
#[test]
fn chain_transform_mixed_prismatic_planar_returns_transform() {
    let chain = vec![prismatic_x(), planar_xy_joint()];
    let vals = vec![
        JointValue::Scalar(0.5),
        JointValue::Planar([0.25, 0.0, 0.0]),
    ];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a mixed prismatic+planar chain");
    let trans = translation_xyz(&result);
    assert!((trans[0] - 0.75).abs() < 1e-12, "expected tx = 0.75, got {}", trans[0]);
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
}

/// KCC-γ: `chain_jacobian_fd` for a planar-only chain returns 3 columns
/// (one per planar storage f64 — storage_width = 3).  This matches the
/// Newton-state-width-by-storage_width contract used by `solve_loop_closure`
/// (step-12).  Per-column finiteness is the only structural assertion
/// here; sign/magnitude pins are deferred to the analytic-J widening
/// in step-6 (joints.rs:785 planar arm).
#[test]
fn chain_jacobian_fd_planar_only_emits_three_columns() {
    let chain = vec![planar_xy_joint()];
    let vals = vec![JointValue::Planar([0.0, 0.0, 0.0])];
    let cols = super::chain_jacobian_fd(&chain, &vals, &[0], 1e-6)
        .expect("chain_jacobian_fd must return Some for a planar-only chain");
    assert_eq!(cols.len(), 3, "planar slot must produce storage_width=3 columns");
    for col in &cols {
        for v in col.iter() {
            assert!(v.is_finite(), "expected finite, got {col:?}");
        }
    }
}

/// KCC-γ: `loop_residual_twist` on two identical planar chains is zero.
/// Sanity check on the multi-DOF residual path.
#[test]
fn loop_residual_twist_planar_chain_zero_for_identical_configurations() {
    let a = vec![planar_xy_joint()];
    let b = vec![planar_xy_joint()];
    let vals = vec![JointValue::Planar([0.3, 0.4, std::f64::consts::FRAC_PI_3])];
    let twist = super::loop_residual_twist(&a, &vals, &b, &vals)
        .expect("loop_residual_twist must return Some for identical planar chains");
    for v in twist.iter() {
        assert!(v.abs() < 1e-10, "expected ~zero twist, got {twist:?}");
    }
}

// ── spherical joint widened tests (KCC-γ step-3) ──────────────────────

/// `joint_range_midpoint` returns `Some(JointValue::Sphere([1, 0, 0, 0]))`
/// for a spherical joint — the identity quaternion (PRD §5.2).
///
/// KCC-γ widening: spherical is axis-isotropic (no preferred direction is
/// stored), so the natural seed for fresh-snapshot start values is the
/// identity rotation `q = (w=1, x=0, y=0, z=0)`.  The `range_angle` bound
/// constrains rotation magnitude downstream during solver iteration; the
/// midpoint seed only needs to be a valid (unit-norm) quaternion on S³.
#[test]
fn joint_range_midpoint_spherical_returns_identity_quaternion() {
    let mid = super::joint_range_midpoint(&spherical_joint())
        .expect("joint_range_midpoint must return Some(Sphere(..)) for a spherical joint");
    match mid {
        JointValue::Sphere([w, x, y, z]) => {
            assert!((w - 1.0).abs() < 1e-12, "expected w = 1, got {w}");
            assert!(x.abs() < 1e-12, "expected x = 0, got {x}");
            assert!(y.abs() < 1e-12, "expected y = 0, got {y}");
            assert!(z.abs() < 1e-12, "expected z = 0, got {z}");
        }
        other => panic!("expected JointValue::Sphere([1, 0, 0, 0]), got {other:?}"),
    }
}

/// KCC-γ (PRD §5.2): `value_for_joint(spherical, Sphere([w,x,y,z]))` returns
/// the canonical `Value::Orientation { w, x, y, z }` surface that
/// `transform_at("spherical", _)` consumes.
#[test]
fn value_for_joint_spherical_returns_value_orientation() {
    // Use a non-identity unit quaternion (rotate +π/2 about Z):
    //   w = cos(π/4), x = 0, y = 0, z = sin(π/4)
    let half = std::f64::consts::FRAC_PI_4;
    let jv = JointValue::Sphere([half.cos(), 0.0, 0.0, half.sin()]);
    let result = super::value_for_joint(&spherical_joint(), &jv)
        .expect("value_for_joint must wrap a spherical JointValue into Value::Orientation");
    match result {
        Value::Orientation { w, x, y, z } => {
            assert!((w - half.cos()).abs() < 1e-12, "expected w ≈ cos(π/4), got {w}");
            assert!(x.abs() < 1e-12);
            assert!(y.abs() < 1e-12);
            assert!((z - half.sin()).abs() < 1e-12);
        }
        other => panic!("expected Value::Orientation, got {other:?}"),
    }
}

/// KCC-γ: a spherical-only chain composed at the identity quaternion
/// yields the identity Transform.
#[test]
fn chain_transform_spherical_only_chain_returns_transform() {
    let chain = vec![spherical_joint()];
    let vals = vec![JointValue::Sphere([1.0, 0.0, 0.0, 0.0])];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a spherical-only chain");
    let trans = translation_xyz(&result);
    assert!(trans[0].abs() < 1e-12);
    assert!(trans[1].abs() < 1e-12);
    assert!(trans[2].abs() < 1e-12);
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!((w - 1.0).abs() < 1e-12);
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12);
}

// ── cylindrical joint widened tests (KCC-γ step-3) ────────────────────

/// `joint_range_midpoint` returns `Some(JointValue::Cyl([mid_d, mid_θ]))`
/// for a cylindrical joint.
///
/// KCC-γ widening (PRD §5.2): cylindrical is 2-DOF (translation along axis,
/// rotation about axis); the midpoints of `translation_range` and
/// `rotation_range` form the canonical seed.  `cylindrical_z_joint()` uses
/// a 0..1m translation range and a 0..π rotation range, so midpoints are
/// `[0.5, π/2]`.
#[test]
fn joint_range_midpoint_cylindrical_returns_cyl_midpoint() {
    let mid = super::joint_range_midpoint(&cylindrical_z_joint())
        .expect("joint_range_midpoint must return Some(Cyl(..)) for a cylindrical joint");
    match mid {
        JointValue::Cyl([d, theta]) => {
            assert!((d - 0.5).abs() < 1e-12, "expected d = 0.5, got {d}");
            assert!(
                (theta - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
                "expected θ = π/2, got {theta}"
            );
        }
        other => panic!("expected JointValue::Cyl([0.5, π/2]), got {other:?}"),
    }
}

/// KCC-γ (PRD §5.2): `value_for_joint(cylindrical, Cyl([d,θ]))` returns
/// the canonical 2-element `Value::List([length(d), angle(θ)])` surface
/// that `transform_at("cylindrical", _)` consumes.
#[test]
fn value_for_joint_cylindrical_returns_value_list() {
    let jv = JointValue::Cyl([0.5, std::f64::consts::FRAC_PI_2]);
    let result = super::value_for_joint(&cylindrical_z_joint(), &jv)
        .expect("value_for_joint must wrap a cylindrical JointValue into a 2-element List");
    match result {
        Value::List(items) => {
            assert_eq!(items.len(), 2, "expected 2-element list, got {items:?}");
            assert_eq!(items[0], Value::length(0.5));
            assert_eq!(items[1], Value::angle(std::f64::consts::FRAC_PI_2));
        }
        other => panic!("expected Value::List, got {other:?}"),
    }
}

/// KCC-γ: a cylindrical-only chain composed at d=0.5m, θ=0 yields a pure
/// translation along the joint's axis (+Z), identity rotation.
#[test]
fn chain_transform_cylindrical_only_chain_returns_transform() {
    let chain = vec![cylindrical_z_joint()];
    let vals = vec![JointValue::Cyl([0.5, 0.0])];
    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a cylindrical-only chain");
    let trans = translation_xyz(&result);
    assert!(trans[0].abs() < 1e-12);
    assert!(trans[1].abs() < 1e-12);
    assert!((trans[2] - 0.5).abs() < 1e-12, "expected tz = 0.5, got {}", trans[2]);
    let (w, x, y, z) = rotation_wxyz(&result);
    assert!((w - 1.0).abs() < 1e-12);
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12 && z.abs() < 1e-12);
}

// ── widened JOINT_KINDS-iteration partition (KCC-γ step-3) ────────────
//
// Pins the contract that `value_for_joint` and `joint_range_midpoint`
// partition `crate::joints::JOINT_KINDS` cleanly after the KCC-γ widening:
//   - `value_for_joint`: every kind returns Some when the JointValue
//     variant matches the kind (Scalar for prismatic/revolute/coupling/fixed,
//     Planar for planar, Sphere for spherical, Cyl for cylindrical).
//   - `joint_range_midpoint`: every kind returns Some EXCEPT `fixed`
//     (0-DOF, empty free-variable space).
//
// Any future kind addition is forced through this partition: an unhandled
// kind triggers `minimal_joint`'s panic (with a remediation message) and
// the assertions cleanly fail if the classification needs updating.

/// Build a minimal well-formed joint for each kind in JOINT_KINDS.
/// Mirrors `joints::tests::joint_kind_minimal_fixture` but joint-only
/// (no value_arg pairing) — a separate copy lives here so loop_closure's
/// test module is self-contained without leaking joints.rs's private
/// fixture helper.
fn minimal_joint(kind: &str) -> Value {
    match kind {
        "prismatic" => prismatic_x(),
        "revolute" => revolute_z(),
        "coupling" => eval_builtin("couple", &[prismatic_x(), Value::Real(1.0)]),
        "fixed" => eval_builtin("fixed", &[]),
        "planar" => planar_xy_joint(),
        "spherical" => spherical_joint(),
        "cylindrical" => cylindrical_z_joint(),
        _ => panic!(
            "minimal_joint: unknown kind '{kind}' — JOINT_KINDS contains a \
             kind that loop_closure's tests have no fixture for. Add a \
             fixture row here and decide which JointValue variant pairs \
             with the new kind."
        ),
    }
}

/// Per-kind canonical JointValue used by the post-γ partition tests.
/// Mirrors `joint_range_midpoint`'s per-kind output shape — every kind in
/// `JOINT_KINDS` has a matching JointValue variant (Scalar for the four
/// single-DOF kinds; Planar/Sphere/Cyl for the three multi-DOF kinds).
/// Used by `value_for_joint_partition_covers_joint_kinds` to drive the
/// widened `value_for_joint(&Value, &JointValue)` signature.
fn minimal_jointvalue(kind: &str) -> JointValue {
    match kind {
        "prismatic" | "revolute" | "coupling" | "fixed" => JointValue::Scalar(0.0),
        "planar" => JointValue::Planar([0.0, 0.0, 0.0]),
        "spherical" => JointValue::Sphere([1.0, 0.0, 0.0, 0.0]),
        "cylindrical" => JointValue::Cyl([0.0, 0.0]),
        _ => panic!(
            "minimal_jointvalue: unknown kind '{kind}' — JOINT_KINDS contains a \
             kind without a matching JointValue variant. Add a fixture row here."
        ),
    }
}

/// KCC-γ widening: multi-DOF joint kinds now return `Some(JointValue::..)`
/// from `joint_range_midpoint`, with per-DOF range midpoints (planar,
/// cylindrical) or the identity quaternion (spherical, axis-isotropic).
/// Only `fixed` (0-DOF, empty free-variable space) still returns `None`.
#[test]
fn joint_range_midpoint_returns_some_for_all_multi_dof_kinds() {
    for &kind in MULTI_DOF_KINDS {
        assert!(
            super::joint_range_midpoint(&minimal_joint(kind)).is_some(),
            "joint_range_midpoint must return Some(JointValue::..) for \
             multi-DOF kind '{kind}' (KCC-γ widening — PRD §5.2)"
        );
    }
}

/// KCC-γ widening: every JOINT_KINDS entry returns Some from the widened
/// `value_for_joint(&Value, &JointValue)` when the JointValue variant
/// matches the kind.  The old multi-DOF None contract is dropped.
#[test]
fn value_for_joint_partition_covers_joint_kinds() {
    use crate::joints::JOINT_KINDS;
    // Subset guard: MULTI_DOF_KINDS must be in JOINT_KINDS.
    for &k in MULTI_DOF_KINDS {
        assert!(
            JOINT_KINDS.contains(&k),
            "MULTI_DOF_KINDS member '{k}' must also be in JOINT_KINDS"
        );
    }
    for &kind in JOINT_KINDS {
        let jv = minimal_jointvalue(kind);
        let result = super::value_for_joint(&minimal_joint(kind), &jv);
        assert!(
            result.is_some(),
            "value_for_joint must return Some for kind '{kind}' with matching \
             JointValue variant (KCC-γ widening — PRD §5.2)"
        );
    }
}

/// Partition contract for `joint_range_midpoint`: returns None for every
/// kind in `JOINT_RANGE_MIDPOINT_NONE_KINDS`, Some for the rest.
///
/// KCC-γ widening: only `fixed` (0-DOF, no free-variable space to seed)
/// remains in the None partition; all other kinds — single-DOF
/// (prismatic/revolute/coupling) and multi-DOF (planar/spherical/
/// cylindrical) — return `Some(JointValue::..)` with the per-DOF surface
/// shape matched by `value_for_joint` and the chain machinery.
///
/// Note this partition still differs from `value_for_joint`'s: `fixed`
/// returns `Some(JointValue::Scalar(0))` from `value_for_joint` (where
/// the value is discarded) but None from `joint_range_midpoint` (no
/// free-variable space to seed).
#[test]
fn joint_range_midpoint_partition_covers_joint_kinds() {
    use crate::joints::JOINT_KINDS;
    const JOINT_RANGE_MIDPOINT_NONE_KINDS: &[&str] = &["fixed"];
    for &kind in JOINT_KINDS {
        let result = super::joint_range_midpoint(&minimal_joint(kind));
        if JOINT_RANGE_MIDPOINT_NONE_KINDS.contains(&kind) {
            assert!(
                result.is_none(),
                "joint_range_midpoint must return None for kind '{kind}'"
            );
        } else {
            let mid = result.unwrap_or_else(|| {
                panic!("joint_range_midpoint must return Some for kind '{kind}'")
            });
            // Finite-component check across all four JointValue variants —
            // every f64 stored in the per-DOF surface must be finite.
            let all_finite = mid.as_f64_slice().iter().all(|v| v.is_finite());
            assert!(
                all_finite,
                "joint_range_midpoint('{kind}') midpoint must be finite, got {mid:?}"
            );
        }
    }
}

// ── extract_loop_closure_chains tests ───────────────────────────────────
//
// Pure value-side helper: translates a loop_closure Map record + bindings
// slice into the five solver-input vectors.  The world sentinel at chain
// head is stripped; per-joint SI values come from `value_for`-style
// resolution (binding → midpoint fallback); free indices are positions
// in path_b with no direct binding entry.

/// Build the canonical world sentinel Map (kind="world") used as the
/// leading element of a `loop_closure` record's `path_a` / `path_b`.
/// Mirrors the construction in `mechanism::make_world_sentinel` (private
/// to mechanism.rs); duplicated here so the test module stays self-
/// contained rather than reaching across modules for a private helper.
fn world_sentinel() -> Value {
    let mut m = std::collections::BTreeMap::new();
    m.insert(
        Value::String("kind".to_string()),
        Value::String("world".to_string()),
    );
    Value::Map(m)
}

/// Build a `loop_closure` Map record paralleling
/// `mechanism::make_loop_closure_record`.  Test-local copy so the
/// loop_closure tests don't depend on mechanism.rs's private helper.
fn loop_closure_record(path_a: Vec<Value>, path_b: Vec<Value>, closing_joint: Value) -> Value {
    let mut m = std::collections::BTreeMap::new();
    m.insert(Value::String("body_id".to_string()), Value::Int(0));
    m.insert(Value::String("closing_joint".to_string()), closing_joint);
    m.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    m.insert(Value::String("path_a".to_string()), Value::List(path_a));
    m.insert(Value::String("path_b".to_string()), Value::List(path_b));
    Value::Map(m)
}

/// Build a synthetic 0-DOF rigid link — the shape
/// `mechanism::append_body` appends to a closure path to carry a body's
/// `pose` into the residual (task 7186 defect B).
///
/// Delegates to the production constructor so these tests consume the
/// SAME shape the builder emits; the literal Map is pinned once, by
/// `mechanism::tests::pose_link_is_a_fixed_kind_map_carrying_the_pose_as_origin`.
fn fixed_link(pose: Value) -> Value {
    crate::mechanism::pose_link(&pose)
}

/// A pure-translation `Value::Transform` of `len_m` along +X.
fn translate_x_transform(len_m: f64) -> Value {
    Value::Transform {
        rotation: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        translation: Box::new(Value::Vector(vec![
            Value::length(len_m),
            Value::length(0.0),
            Value::length(0.0),
        ])),
    }
}

/// `extract_loop_closure_chains` returns the expected five-vector tuple
/// for a record with `path_a = [world, jA]` (driven by a bound length
/// of 0.5m) and `path_b = [world, jB]` (free — no binding entry).
///
/// Asserts:
///   * chain_a stripped of world sentinel: `[jA]`
///   * vals_a populated from binding: `[JointValue::Scalar(0.5)]` (SI metres)
///   * chain_b stripped of world sentinel: `[jB]`
///   * vals_b_initial seeded from jB's range midpoint:
///     `[JointValue::Scalar(0.5)]` (jB has range 0..1m → midpoint 0.5m).
///   * free_b indices: `[0]` (the only joint in chain_b is unbound).
///
/// KCC-γ step-9: `LoopClosureSolverInputs` widens vals_a / vals_b_initial
/// from `Vec<f64>` to `Vec<JointValue>` so multi-DOF closing joints can
/// flow into the Newton solver without the f64-shim collapsing them to
/// None.  Single-DOF joints still produce `JointValue::Scalar(..)` for
/// continuity with the pre-widening test.
#[test]
fn extract_loop_closure_chains_returns_chains_vals_and_free_indices() {
    // jA and jB must be structurally distinct Maps so the binding for
    // jA does not also match jB by `Value::Eq` — same-axis prismatic
    // joints would collapse to the same Map and falsely satisfy the
    // direct-binding lookup for jB.  Use jA on +X and jB on +Y so the
    // closing-side joint is unambiguously "free".
    let j_a = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let j_b = eval_builtin("prismatic", &[axis_y_unit(), length_range_0_to_1m()]);
    let bind_a = eval_builtin("bind", &[j_a.clone(), Value::length(0.5)]);
    let bindings = vec![bind_a];
    let record = loop_closure_record(
        vec![world_sentinel(), j_a.clone()],
        vec![world_sentinel(), j_b.clone()],
        j_b.clone(),
    );

    let (chain_a, vals_a, chain_b, vals_b_initial, free_b) =
        super::extract_loop_closure_chains(&record, &bindings)
            .expect("extract_loop_closure_chains must return Some for a well-formed record");

    assert_eq!(
        chain_a,
        vec![j_a.clone()],
        "chain_a should strip world sentinel"
    );
    assert_eq!(vals_a.len(), 1, "vals_a length must equal chain_a length");
    match &vals_a[0] {
        JointValue::Scalar(s) => assert!(
            (s - 0.5).abs() < 1e-12,
            "vals_a[0] expected JointValue::Scalar(0.5) (bound), got Scalar({s})"
        ),
        other => panic!("vals_a[0] expected JointValue::Scalar(0.5), got {other:?}"),
    }
    assert_eq!(
        chain_b,
        vec![j_b.clone()],
        "chain_b should strip world sentinel"
    );
    assert_eq!(
        vals_b_initial.len(),
        1,
        "vals_b_initial length must equal chain_b length"
    );
    match &vals_b_initial[0] {
        JointValue::Scalar(s) => assert!(
            (s - 0.5).abs() < 1e-12,
            "vals_b_initial[0] expected JointValue::Scalar(0.5) (midpoint), got Scalar({s})"
        ),
        other => panic!(
            "vals_b_initial[0] expected JointValue::Scalar(0.5), got {other:?}"
        ),
    }
    assert_eq!(free_b, vec![0], "free_b should mark jB (index 0) as free");
}

/// **Task 7186, precondition for defect B.** An UNBOUND `fixed` joint in
/// `path_b` must resolve to the 0-DOF sentinel instead of collapsing the
/// whole record to `None`, and must NOT become a solver free variable.
///
/// Defect B encodes a closing body's `pose` as a synthetic 0-DOF rigid
/// link — `Value::Map { kind: "fixed", origin: <pose> }` — appended to
/// `path_b`. Nothing binds that synthetic link, so before this fix the
/// closing-side fallback (`joint_range_midpoint`, which returns `None`
/// for `fixed`) short-circuited `extract_loop_closure_chains` to `None`
/// and the whole snapshot to `Undef`. The pre-existing "Asymmetry note
/// (v0.2 limitation)" comment named this exact refactor and deferred it
/// "once a real fixture demands fixed joints in path_b" — the synthetic
/// pose link IS that fixture.
#[test]
fn extract_loop_closure_chains_admits_unbound_fixed_joint_in_path_b() {
    let j_a = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let j_b = eval_builtin("prismatic", &[axis_y_unit(), length_range_0_to_1m()]);
    let bind_a = eval_builtin("bind", &[j_a.clone(), Value::length(0.5)]);
    let bindings = vec![bind_a];

    // A synthetic 0-DOF rigid link carrying a non-identity pose.
    let link = fixed_link(translate_x_transform(0.2));

    let record = loop_closure_record(
        vec![world_sentinel(), j_a.clone()],
        vec![world_sentinel(), j_b.clone(), link.clone()],
        j_a.clone(),
    );

    let (_chain_a, _vals_a, chain_b, vals_b_initial, free_b) =
        super::extract_loop_closure_chains(&record, &bindings).expect(
            "an unbound 0-DOF `fixed` link in path_b must resolve, not collapse \
             the record to None",
        );

    assert_eq!(chain_b, vec![j_b.clone(), link.clone()]);
    assert_eq!(vals_b_initial.len(), 2);
    match &vals_b_initial[1] {
        JointValue::Scalar(s) => assert!(
            s.abs() < 1e-12,
            "the fixed link must take the 0-DOF sentinel Scalar(0.0), got Scalar({s})"
        ),
        other => panic!("expected JointValue::Scalar(0.0) for the fixed link, got {other:?}"),
    }
    assert!(
        !free_b.contains(&1),
        "a 0-DOF link contributes no free variable — free_b must not contain \
         index 1, got {free_b:?}"
    );
    assert!(
        free_b.contains(&0),
        "the unbound prismatic jB is still free — free_b must contain index 0, \
         got {free_b:?}"
    );
}

/// The loop-closure solve and `bind` / `dim` / `sweep` agree on which
/// joint kinds drive, kind by kind.
#[test]
fn joint_kind_is_driving_agrees_with_is_driving_joint() {
    for &tag in crate::joints::JOINT_KINDS {
        let kind = super::JointKind::from_str(tag)
            .unwrap_or_else(|| panic!("JOINT_KINDS tag {tag:?} has no JointKind"));
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(
            Value::String("kind".to_string()),
            Value::String(tag.to_string()),
        );
        let joint = Value::Map(fields);
        assert_eq!(
            kind.is_driving(),
            crate::joints::is_driving_joint(&joint),
            "kind {tag:?}"
        );
    }
}

/// A synthetic 0-DOF link evaluates to exactly its `origin` pose under
/// the unmodified chain machinery — the whole basis of the defect-B
/// encoding. `transform_at` computes the per-kind motion first and then
/// applies `origin ∘ motion` uniformly outside every arm
/// (joints.rs, PRD §7.2); the `fixed` arm's motion is the identity, so
/// `origin ∘ I = origin`.
#[test]
fn chain_transform_over_a_fixed_link_yields_its_origin_pose() {
    let pose = translate_x_transform(0.2);
    let link = fixed_link(pose.clone());
    let t = super::chain_transform(&[link], &[JointValue::Scalar(0.0)])
        .expect("chain_transform must resolve a single 0-DOF link");
    assert_eq!(
        t, pose,
        "a fixed link with origin = pose must compose to exactly that pose"
    );
}

/// KCC-γ step-9: `extract_loop_closure_chains` must populate
/// `vals_b_initial` with a `JointValue::Planar([mid_x, mid_y, mid_θ])`
/// surface when a multi-DOF planar joint in chain_b has no direct
/// binding entry — exactly the case the pre-widening f64-tuple shim
/// collapsed to None (and through which `snapshot()` short-circuited
/// to Undef).  Multi-DOF closing joints are the user-observable signal
/// the KCC-γ widening turns from None to Some.
#[test]
fn extract_loop_closure_chains_returns_jointvalue_vectors() {
    // jA is a single-DOF prismatic driven by an explicit binding;
    // jB is a 3-DOF planar joint with NO direct binding.  Under
    // KCC-γ widening, vals_b_initial[0] for jB must be the
    // JointValue::Planar([0.5, 0.5, π/2]) range-midpoint surface
    // (length_range_0_to_1m → midpoint 0.5; angle_range_0_to_pi →
    // midpoint π/2).  Before widening the unbound multi-DOF joint
    // collapsed extract_loop_closure_chains to None.
    let j_a = eval_builtin("prismatic", &[axis_x_unit(), length_range_0_to_1m()]);
    let j_b = planar_xy_joint();
    let bind_a = eval_builtin("bind", &[j_a.clone(), Value::length(0.5)]);
    let bindings = vec![bind_a];
    let record = loop_closure_record(
        vec![world_sentinel(), j_a.clone()],
        vec![world_sentinel(), j_b.clone()],
        j_b.clone(),
    );

    let (chain_a, vals_a, chain_b, vals_b_initial, free_b) =
        super::extract_loop_closure_chains(&record, &bindings).expect(
            "extract_loop_closure_chains must return Some for a chain_b with an \
             unbound multi-DOF planar joint (KCC-γ widening — PRD §5.2)",
        );

    // chain_a / vals_a: same single-DOF prismatic shape as the
    // single-DOF test above.
    assert_eq!(chain_a, vec![j_a.clone()]);
    match &vals_a[0] {
        JointValue::Scalar(s) => assert!(
            (s - 0.5).abs() < 1e-12,
            "vals_a[0] expected JointValue::Scalar(0.5), got Scalar({s})"
        ),
        other => panic!("vals_a[0] expected JointValue::Scalar(0.5), got {other:?}"),
    }

    // chain_b carries the planar joint, vals_b_initial[0] is the
    // 3-component planar midpoint surface.
    assert_eq!(chain_b, vec![j_b.clone()]);
    let pi_2 = std::f64::consts::FRAC_PI_2;
    match &vals_b_initial[0] {
        JointValue::Planar([x, y, theta]) => {
            assert!(
                (x - 0.5).abs() < 1e-12,
                "vals_b_initial[0].x expected 0.5 (length midpoint), got {x}"
            );
            assert!(
                (y - 0.5).abs() < 1e-12,
                "vals_b_initial[0].y expected 0.5 (length midpoint), got {y}"
            );
            assert!(
                (theta - pi_2).abs() < 1e-12,
                "vals_b_initial[0].theta expected π/2 (angle midpoint), got {theta}"
            );
        }
        other => panic!(
            "vals_b_initial[0] expected JointValue::Planar([0.5, 0.5, π/2]), got {other:?}"
        ),
    }

    // The planar joint is unbound → marked as free.
    assert_eq!(free_b, vec![0], "free_b should mark planar jB as free");
}

/// Negative case: a malformed record missing the `path_b` key collapses
/// to None.  The arity guard in snapshot.rs's closed-chain arm relies on
/// this so a bogus loop_closure record cannot smuggle bad chains into
/// the solver.
#[test]
fn extract_loop_closure_chains_missing_path_b_returns_none() {
    let j_a = prismatic_x();
    let bindings: Vec<Value> = Vec::new();
    // Hand-built loop_closure record WITHOUT path_b.
    let mut m = std::collections::BTreeMap::new();
    m.insert(Value::String("body_id".to_string()), Value::Int(0));
    m.insert(Value::String("closing_joint".to_string()), j_a.clone());
    m.insert(
        Value::String("kind".to_string()),
        Value::String("loop_closure".to_string()),
    );
    m.insert(
        Value::String("path_a".to_string()),
        Value::List(vec![world_sentinel(), j_a]),
    );
    let record = Value::Map(m);

    assert!(
        super::extract_loop_closure_chains(&record, &bindings).is_none(),
        "extract_loop_closure_chains must return None for a record missing path_b"
    );
}

// ── loop_residual_jacobian_by_joint tests ────────────────────────────
//
// Verifies GAP 1 resolution: the full two-chain residual Jacobian assembled
// by perturbing tree `at` joints in BOTH chains wherever they appear.
//
// Fixture:
//   jA = prismatic_x  (single-DOF, axis +X)
//   jB = revolute_z   (single-DOF, axis +Z)
//   jC = revolute_y   (third joint NOT in either chain)
//
//   chain_a = [jA]        vals_a = [0.3]
//   chain_b = [jA, jB]    vals_b = [0.3, 0.5]
//
// jA appears in BOTH chains at their first position — structurally
// identical Values (same eval_builtin output), so Value::Eq locates
// both occurrences correctly.
//
// For each target joint the independent FD reference is computed by
// perturbing that joint's value in ALL positions it appears:
//   jA: vals_a±=[0.3±ε], vals_b±=[0.3±ε, 0.5]
//   jB: vals_a unchanged, vals_b±=[0.3, 0.5±ε]
//   jC: absent from both chains → zero column (no perturbation site)
//
// Achievability: FD-vs-FD identity — both references use the same
// loop_residual_twist formula, so roundoff is the only divergence.
// Tolerance 1e-7 is well within central-difference O(ε²) accuracy.

/// Independent FD helper: central-difference column for perturbing
/// `target_idx.0` (index in vals_a, or None) AND `target_idx.1` (index
/// in vals_b, or None) simultaneously. The two indices travel as one
/// `(chain_a, chain_b)` pair — they describe a single target joint's
/// occurrence sites (also keeps the arg count within clippy's limit).
fn fd_column(
    chain_a: &[Value],
    vals_a: &[JointValue],
    chain_b: &[Value],
    vals_b: &[JointValue],
    target_idx: (Option<usize>, Option<usize>),
    storage_c: usize,
    eps: f64,
) -> [f64; 6] {
    let (target_idx_a, target_idx_b) = target_idx;
    let mut va_plus = vals_a.to_vec();
    let mut va_minus = vals_a.to_vec();
    let mut vb_plus = vals_b.to_vec();
    let mut vb_minus = vals_b.to_vec();
    if let Some(ia) = target_idx_a {
        super::perturb_storage_component(&mut va_plus[ia], storage_c, eps);
        super::perturb_storage_component(&mut va_minus[ia], storage_c, -eps);
    }
    if let Some(ib) = target_idx_b {
        super::perturb_storage_component(&mut vb_plus[ib], storage_c, eps);
        super::perturb_storage_component(&mut vb_minus[ib], storage_c, -eps);
    }
    let rp = super::loop_residual_twist(chain_a, &va_plus, chain_b, &vb_plus)
        .expect("residual_plus");
    let rm = super::loop_residual_twist(chain_a, &va_minus, chain_b, &vb_minus)
        .expect("residual_minus");
    let mut col = [0.0f64; 6];
    for k in 0..6 {
        col[k] = (rp[k] - rm[k]) / (2.0 * eps);
    }
    col
}

#[test]
fn loop_residual_jacobian_by_joint_central_difference() {
    let eps = 1e-6_f64;
    let tol = 1e-7_f64;

    // Build three structurally-distinct joints.
    let j_a = prismatic_x(); // axis +X, prismatic
    let j_b = revolute_z(); // axis +Z, revolute
    let j_c = eval_builtin("revolute", &[axis_y_unit(), angle_range_0_to_pi()]); // axis +Y

    // chain_a = [jA], chain_b = [jA, jB] — jA appears in both chains.
    let chain_a: Vec<Value> = vec![j_a.clone()];
    let chain_b: Vec<Value> = vec![j_a.clone(), j_b.clone()];
    let vals_a = vec![JointValue::Scalar(0.3_f64)];
    let vals_b = vec![JointValue::Scalar(0.3_f64), JointValue::Scalar(0.5_f64)];

    // ── case 1: target = [jA, jB] ─────────────────────────────────────────
    let cols = super::loop_residual_jacobian_by_joint(
        &chain_a, &vals_a, &chain_b, &vals_b, &[j_a.clone(), j_b.clone()], eps,
    )
    .expect("loop_residual_jacobian_by_joint must return Some for valid inputs");

    assert_eq!(cols.len(), 2, "two single-DOF target joints → two columns");

    // Column for jA: perturb jA in BOTH chains (index 0 in chain_a, index 0 in chain_b).
    let expected_a = fd_column(
        &chain_a, &vals_a, &chain_b, &vals_b,
        (Some(0), Some(0)), // chain_a index 0, chain_b index 0
        0,                  // storage component 0 (Scalar)
        eps,
    );
    for k in 0..6 {
        assert!(
            (cols[0][k] - expected_a[k]).abs() < tol,
            "col_jA[{k}]: got {:.6e}, want {:.6e}, diff {:.2e}",
            cols[0][k], expected_a[k], (cols[0][k] - expected_a[k]).abs()
        );
    }

    // Column for jB: perturb jB only in chain_b (index 1), chain_a unchanged.
    let expected_b = fd_column(
        &chain_a, &vals_a, &chain_b, &vals_b,
        (None, Some(1)), // chain_a — jB absent; chain_b index 1
        0,               // storage component 0 (Scalar)
        eps,
    );
    for k in 0..6 {
        assert!(
            (cols[1][k] - expected_b[k]).abs() < tol,
            "col_jB[{k}]: got {:.6e}, want {:.6e}, diff {:.2e}",
            cols[1][k], expected_b[k], (cols[1][k] - expected_b[k]).abs()
        );
    }

    // ── case 2: target = [jC] (absent from both chains) ──────────────────
    // jC is not in chain_a or chain_b → zero column (no perturbation site).
    let cols_c = super::loop_residual_jacobian_by_joint(
        &chain_a, &vals_a, &chain_b, &vals_b, std::slice::from_ref(&j_c), eps,
    )
    .expect("jC absent → Some(zero-column), not None");

    assert_eq!(cols_c.len(), 1, "one target joint → one column");
    for (k, &col_val) in cols_c[0].iter().enumerate() {
        assert!(
            col_val.abs() < 1e-12,
            "col_jC[{k}] expected zero (jC absent from both chains), got {col_val}"
        );
    }

    // ── case 3: eps <= 0 → None ───────────────────────────────────────────
    assert!(
        super::loop_residual_jacobian_by_joint(
            &chain_a, &vals_a, &chain_b, &vals_b, std::slice::from_ref(&j_a), 0.0
        )
        .is_none(),
        "eps=0 must return None"
    );
}

// ── KIN-OFFSET γ step-2 (B8 routes 1 + 3): no-bypass invariant ───────────────

/// B8 route 1: `chain_transform([j], [Scalar(v)])` reproduces
/// `transform_at(j, v)` exactly for an offset-bearing joint.
///
/// Proves `chain_transform` routes every offset through `transform_at`
/// — no bypass (PRD §7.2).
#[test]
fn chain_transform_offset_single_joint_equals_transform_at_route1() {
    let j = offset_revolute_z(0.3);
    let v = std::f64::consts::PI / 6.0;

    let chain_result = super::chain_transform(std::slice::from_ref(&j), &[JointValue::Scalar(v)])
        .expect("chain_transform must return Some for an offset revolute joint");
    let direct = eval_builtin("transform_at", &[j.clone(), Value::angle(v)]);
    assert!(!direct.is_undef(), "transform_at with offset must not return Undef");

    let ct = translation_xyz(&chain_result);
    let dt = translation_xyz(&direct);
    let (cw, cx, cy, cz) = rotation_wxyz(&chain_result);
    let (dw, dx, dy, dz) = rotation_wxyz(&direct);
    let tol = 1e-12;
    assert!(
        (cw - dw).abs() < tol
            && (cx - dx).abs() < tol
            && (cy - dy).abs() < tol
            && (cz - dz).abs() < tol,
        "B8 route-1: rotation mismatch — chain=({cw},{cx},{cy},{cz}) direct=({dw},{dx},{dy},{dz})"
    );
    for i in 0..3 {
        assert!(
            (ct[i] - dt[i]).abs() < tol,
            "B8 route-1: translation[{i}] mismatch — chain={} direct={}",
            ct[i],
            dt[i]
        );
    }
}

/// B8 route 3: the offset PROPAGATES into `loop_residual_twist` — the
/// residual of an offset chain differs from the same chain with origins
/// stripped, proving the Jacobian basis is offset-aware (PRD §7.2).
#[test]
fn loop_residual_twist_offset_propagates_into_residual_route3() {
    let j_offset = offset_revolute_z(0.3);
    let j_bare = revolute_z();
    let v = std::f64::consts::FRAC_PI_4;

    // Use the same "other side" chain for both comparisons.
    let chain_ref = vec![revolute_z()];
    let vals_ref = vec![JointValue::Scalar(v)];

    let chain_offset = vec![j_offset.clone()];
    let chain_bare = vec![j_bare.clone()];
    let vals = vec![JointValue::Scalar(v)];

    let twist_offset = super::loop_residual_twist(&chain_offset, &vals, &chain_ref, &vals_ref)
        .expect("loop_residual_twist with offset must return Some");
    let twist_bare = super::loop_residual_twist(&chain_bare, &vals, &chain_ref, &vals_ref)
        .expect("loop_residual_twist without offset must return Some");

    // The offset (0.3 m translation baked into chain_a) must change the
    // residual — the difference should be dominated by the 0.3 m offset.
    let max_diff = twist_offset
        .iter()
        .zip(twist_bare.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_diff > 1e-6,
        "B8 route-3: offset must change loop_residual_twist \
         (max |Δtwist| = {max_diff:.3e}, want > 1e-6)"
    );
}

// ── KIN-OFFSET γ step-5 (B3): 2-link offset chain analytic FK ────────────────

/// B3 chain_transform: 2-link offset revolute-Z chain at θ_a=π/6, θ_b=π/3.
///
/// With L_a=0.3 m (joint_a pivot) and L_b=0.2 m (joint_b pivot), the
/// composed Transform via `chain_transform` must equal the planar-arm
/// closed form (PRD §7.2 design decision 4):
///   translation = (L_a + L_b·cos θ_a, L_b·sin θ_a, 0)
///               = (0.3 + 0.2·cos 30°, 0.2·sin 30°, 0)
///               ≈ (0.473205, 0.1, 0)
///   rotation    = R_z(θ_a + θ_b) = R_z(90°) = (0.707107, 0, 0, 0.707107)
///
/// Confirms the chain_transform consumer (loop_closure.rs:87) is offset-aware.
#[test]
fn chain_transform_two_link_offset_chain_analytic() {
    let pi = std::f64::consts::PI;
    let theta_a = pi / 6.0; // 30°
    let theta_b = pi / 3.0; // 60°

    let (joint_a, joint_b) = two_link_offset_chain();
    let chain = vec![joint_a.clone(), joint_b.clone()];
    let vals = vec![JointValue::Scalar(theta_a), JointValue::Scalar(theta_b)];

    let result = super::chain_transform(&chain, &vals)
        .expect("chain_transform must return Some for a 2-link offset chain");

    // Closed-form expected values (PRD design decision 4).
    let l_a = 0.3_f64;
    let l_b = 0.2_f64;
    let exp_tx = l_a + l_b * theta_a.cos();
    let exp_ty = l_b * theta_a.sin();
    let half = (theta_a + theta_b) / 2.0; // = π/4
    let exp_qw = half.cos();
    let exp_qz = half.sin();

    let tol = 1e-9;
    let trans = translation_xyz(&result);
    assert!(
        (trans[0] - exp_tx).abs() < tol,
        "tx: expected {exp_tx:.9}, got {:.9}", trans[0]
    );
    assert!(
        (trans[1] - exp_ty).abs() < tol,
        "ty: expected {exp_ty:.9}, got {:.9}", trans[1]
    );
    assert!(
        trans[2].abs() < tol,
        "tz: expected 0, got {:.3e}", trans[2]
    );

    let (w, x, y, z) = rotation_wxyz(&result);
    let matches_pos = (w - exp_qw).abs() < tol && x.abs() < tol
        && y.abs() < tol && (z - exp_qz).abs() < tol;
    let matches_neg = (w + exp_qw).abs() < tol && x.abs() < tol
        && y.abs() < tol && (z + exp_qz).abs() < tol;
    assert!(
        matches_pos || matches_neg,
        "rotation: expected R_z(90°) ≈ ({exp_qw:.6}, 0, 0, {exp_qz:.6}) up to sign, \
         got ({w:.6}, {x:.6}, {y:.6}, {z:.6})"
    );
}

// ── KIN-OFFSET γ step-6 (B5): twist↔Jacobian consistency on offset chains ───

/// B5: `loop_residual_jacobian_by_joint` columns match a manual central
/// difference of the OFFSET-AWARE `loop_residual_twist`, within the eps²
/// FD floor (≤ 1e-9 at eps=1e-7).
///
/// Chain structure:
///   chain_a = [jA = offset_revolute_z(0.3)]
///   chain_b = [jB = offset_revolute_z(0.2), jC = offset_prismatic_x(0.1)]
///   target_joints = [jA, jB, jC] (structurally distinct — each appears in
///   exactly one chain).
///
/// The manual FD uses the identical `fd_column` helper and the same
/// offset-aware `loop_residual_twist`, so divergence is only operation-
/// ordering roundoff (~1 ULP, far below 1e-9).  Non-vacuity assertion
/// confirms at least one column is non-trivially nonzero (the offset is
/// genuinely exercised, not a vacuous zero-Jacobian).
#[test]
fn loop_residual_jacobian_by_joint_offset_chain_matches_manual_fd() {
    let eps = 1e-7_f64;
    let tol = 1e-9_f64;

    // Three structurally-distinct offset-bearing joints (each a unique Map).
    let j_a = offset_revolute_z(0.3);
    let j_b = offset_revolute_z(0.2);
    let j_c = offset_prismatic_x(0.1);

    // chain_a = [jA], chain_b = [jB, jC]
    let chain_a = vec![j_a.clone()];
    let chain_b = vec![j_b.clone(), j_c.clone()];
    let vals_a = vec![JointValue::Scalar(0.5_f64)];
    let vals_b = vec![JointValue::Scalar(0.3_f64), JointValue::Scalar(0.2_f64)];

    let cols = super::loop_residual_jacobian_by_joint(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b,
        &[j_a.clone(), j_b.clone(), j_c.clone()],
        eps,
    )
    .expect("loop_residual_jacobian_by_joint must return Some for valid offset chains");

    assert_eq!(cols.len(), 3, "three single-DOF target joints → three columns");

    // Manual FD: jA appears in chain_a[0] only.
    let manual_a = fd_column(
        &chain_a, &vals_a, &chain_b, &vals_b, (Some(0), None), 0, eps,
    );
    // Manual FD: jB appears in chain_b[0] only.
    let manual_b = fd_column(
        &chain_a, &vals_a, &chain_b, &vals_b, (None, Some(0)), 0, eps,
    );
    // Manual FD: jC appears in chain_b[1] only.
    let manual_c = fd_column(
        &chain_a, &vals_a, &chain_b, &vals_b, (None, Some(1)), 0, eps,
    );

    for k in 0..6 {
        assert!(
            (cols[0][k] - manual_a[k]).abs() < tol,
            "B5 col_jA[{k}]: function={:.6e} manual={:.6e} diff={:.2e}",
            cols[0][k], manual_a[k], (cols[0][k] - manual_a[k]).abs()
        );
        assert!(
            (cols[1][k] - manual_b[k]).abs() < tol,
            "B5 col_jB[{k}]: function={:.6e} manual={:.6e} diff={:.2e}",
            cols[1][k], manual_b[k], (cols[1][k] - manual_b[k]).abs()
        );
        assert!(
            (cols[2][k] - manual_c[k]).abs() < tol,
            "B5 col_jC[{k}]: function={:.6e} manual={:.6e} diff={:.2e}",
            cols[2][k], manual_c[k], (cols[2][k] - manual_c[k]).abs()
        );
    }

    // Non-vacuity: at least one column entry is non-trivially nonzero.
    // The offset makes the residual config-dependent → Jacobian columns
    // are non-zero whenever the two chains are not at the same pose.
    let max_abs = cols
        .iter()
        .flat_map(|col| col.iter())
        .map(|v| v.abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_abs > 1e-4,
        "B5 non-vacuity: at least one Jacobian entry must be nonzero \
         (offset is genuinely exercised), max_abs = {max_abs:.3e}"
    );
}

// ── KIN-OFFSET γ amend: analytic Jacobian check for single offset joint ─

/// Analytic check: `loop_residual_jacobian_by_joint` column for a single
/// `offset_revolute_z(L)` joint in chain_a, with empty chain_b (≡ identity).
///
/// The residual is `r = log(T_a^{-1}(θ))` where
///   `T_a(θ) = {R_z(θ), (L,0,0)}`  (offset_revolute_z(L) at angle θ)
///   `T_a^{-1}(θ) = {R_z(−θ), (−L·cos θ, L·sin θ, 0)}`
///
/// Closed-form log components (derivation: SE(3) log with α=−θ,
/// tx=−L·cos θ, ty=L·sin θ, using the 2×2 rotation-coupled translation
/// formula):
///   r[2] (ω_z)  = −θ           → ∂r[2]/∂θ = −1  (exact)
///   r[4] (v_y)  = θ·L/2        → ∂r[4]/∂θ = L/2 (exact for all θ)
///
/// The L/2 term is the offset's fingerprint in the Jacobian: without an
/// offset (L=0), r[4]=0 for all θ, so col[4]=0.  With L=0.2, col[4]=0.1.
/// This is the genuinely offset-discriminating assertion that the B5
/// FD-vs-FD test (which is near-tautological on its own) cannot provide.
#[test]
fn loop_residual_jacobian_analytic_offset_single_joint() {
    let eps = 1e-7_f64;
    let tol = 1e-9_f64;
    let l = 0.2_f64;        // pivot offset
    let theta_a = 0.5_f64;  // well away from 0 and π to avoid log singularities

    let j_a = offset_revolute_z(l);
    let chain_a = vec![j_a.clone()];
    let vals_a = vec![JointValue::Scalar(theta_a)];
    // Empty chain_b ≡ identity transform.
    let chain_b: Vec<Value> = vec![];
    let vals_b: Vec<JointValue> = vec![];

    let cols = super::loop_residual_jacobian_by_joint(
        &chain_a,
        &vals_a,
        &chain_b,
        &vals_b,
        std::slice::from_ref(&j_a),
        eps,
    )
    .expect("jacobian must return Some for a single-joint offset chain vs identity");

    assert_eq!(cols.len(), 1, "single target joint → one column");
    let col = cols[0];

    // Analytic: ∂r[2]/∂θ = −1 (ω_z = −θ from the angular part of log(T_a^{-1}))
    assert!(
        (col[2] - (-1.0)).abs() < tol,
        "analytic ∂ω_z/∂θ = −1; FD gave {:.12}", col[2]
    );
    // Analytic: ∂r[4]/∂θ = L/2 (v_y = θ·L/2, exact for all θ ≠ 0).
    // The offset L enters here: col[4]=0 with no offset, col[4]=L/2=0.1 with offset.
    assert!(
        (col[4] - l / 2.0).abs() < tol,
        "analytic ∂v_y/∂θ = L/2 = {:.4}; FD gave {:.12}", l / 2.0, col[4]
    );
}
