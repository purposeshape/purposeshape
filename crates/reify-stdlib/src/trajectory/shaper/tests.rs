use std::f64::consts::PI;

use reify_core::DimensionVector;
use reify_ir::Value;

use super::super::impulse_shaper::ImpulseTrain;
use super::super::test_support::{
    cascaded_shaper, impulse_shaper, instance, with_field, without_field, zv_shaper,
};
use super::{ImpulseShaper, Shaper, ShaperError};

// ── builders ────────────────────────────────────────────────────────────────

/// An `EIShaper` with every field its declaration has.
fn ei_shaper(hz: f64, zeta: f64, v_tol: f64) -> Value {
    with_field(
        impulse_shaper("EIShaper", hz, zeta),
        "vibration_tolerance",
        Value::Real(v_tol),
    )
}

/// Every impulse-shaper structure, complete, with the fields it declares.
fn complete_impulse_shapers() -> [(&'static str, Value, &'static [&'static str]); 4] {
    [
        (
            "ZVShaper",
            zv_shaper(10.0, 0.05),
            &["target_frequency", "damping_ratio"],
        ),
        (
            "ZVDShaper",
            impulse_shaper("ZVDShaper", 10.0, 0.05),
            &["target_frequency", "damping_ratio"],
        ),
        (
            "EIShaper",
            ei_shaper(10.0, 0.05, 0.05),
            &["target_frequency", "damping_ratio", "vibration_tolerance"],
        ),
        (
            "CascadedShaper",
            cascaded_shaper(vec![zv_shaper(10.0, 0.05)]),
            &["shapers"],
        ),
    ]
}

/// A value whose dimension no shaper field takes.
fn length() -> Value {
    Value::Scalar {
        si_value: 0.05,
        dimension: DimensionVector::LENGTH,
    }
}

fn impulse(shaper: &Value) -> ImpulseShaper {
    let Shaper::Impulse(parsed) = Shaper::from_value(shaper).expect("a complete impulse shaper");
    parsed
}

fn refusal(shaper: &Value) -> ShaperError {
    Shaper::from_value(shaper).expect_err("the parser refuses this shaper")
}

/// The dotted path a `Rejected` names; panics on any other error.
fn rejected_path(shaper: &Value) -> String {
    match refusal(shaper) {
        ShaperError::Rejected(rejection) => rejection.path,
        other => panic!("expected Rejected, got {other:?}"),
    }
}

/// Assert two `(time, amplitude)` point-lists are equal within 1e-12.
fn assert_points_close(actual: &[(f64, f64)], expected: &[(f64, f64)], label: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: impulse count — got {actual:?}, want {expected:?}"
    );
    for (i, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (a.0 - e.0).abs() < 1e-12 && (a.1 - e.1).abs() < 1e-12,
            "{label}: impulse[{i}] {a:?} vs {e:?}"
        );
    }
}

// ── trains ──────────────────────────────────────────────────────────────────

/// ZVShaper(10 Hz, ζ=0) → impulses at 0 and half a period, t₁ = 0.05 s. A
/// train built at ω = 10 instead of 2π·10 would put it at π/10 ≈ 0.314 s, so
/// this pins the Hz→rad/s conversion.
#[test]
fn zv_train_is_in_rad_per_sec() {
    let train = impulse(&zv_shaper(10.0, 0.0)).train();
    assert_points_close(
        &train.points(),
        &[(0.0, 0.5), (0.05, 0.5)],
        "ZV(10 Hz, ζ=0)",
    );
}

/// ZVD and EI read `damping_ratio`, and EI `vibration_tolerance`: the ζ = 0
/// (or another tolerance's) train would not match the reference.
#[test]
fn zvd_and_ei_trains_read_every_field() {
    let omega = 2.0 * PI * 10.0;
    let zvd = impulse(&impulse_shaper("ZVDShaper", 10.0, 0.1)).train();
    assert_eq!(zvd.points().len(), 3);
    assert_points_close(
        &zvd.points(),
        &ImpulseTrain::zvd(omega, 0.1).points(),
        "ZVD(10 Hz, ζ=0.1)",
    );

    let ei = impulse(&ei_shaper(10.0, 0.1, 0.05)).train();
    assert_eq!(ei.points().len(), 4);
    assert_points_close(
        &ei.points(),
        &ImpulseTrain::ei(omega, 0.1, 0.05).points(),
        "EI(10 Hz, ζ=0.1, vtol=0.05)",
    );
}

/// cascade(ZV, ZV) ≡ ZVD at the same (ω, ζ), and an empty cascade is the
/// identity: one unit impulse at t = 0.
#[test]
fn cascade_train_folds_its_children() {
    let two = cascaded_shaper(vec![zv_shaper(10.0, 0.0), zv_shaper(10.0, 0.0)]);
    assert_points_close(
        &impulse(&two).train().points(),
        &ImpulseTrain::zvd(2.0 * PI * 10.0, 0.0).points(),
        "Cascaded([zv, zv])",
    );
    assert_points_close(
        &impulse(&cascaded_shaper(vec![])).train().points(),
        &[(0.0, 1.0)],
        "Cascaded([])",
    );
}

/// The design ζ of a single shaper; a cascade has none, whatever its children.
#[test]
fn damping_ratio_is_the_design_zeta_and_none_for_a_cascade() {
    for (type_name, shaper, _) in complete_impulse_shapers() {
        let want = (type_name != "CascadedShaper").then_some(0.05);
        assert_eq!(impulse(&shaper).damping_ratio(), want, "{type_name}");
    }
}

// ── fields the parser cannot read ───────────────────────────────────────────

/// Every declared field, on every impulse shaper (S15 D1): absent is
/// `Missing`, `Undef` is `Unresolved`, both naming `<Struct>.<field>`. No Rust
/// value stands in for either: ZVShaper's `damping_ratio = 0.0` is the `.ri`
/// constructor's default, which fills the field before the parser sees it.
#[test]
fn an_absent_field_is_missing_and_an_undef_one_is_unresolved() {
    for (type_name, shaper, fields) in complete_impulse_shapers() {
        for field in fields {
            let path = format!("{type_name}.{field}");
            assert_eq!(
                refusal(&without_field(shaper.clone(), field)),
                ShaperError::Missing { path: path.clone() },
            );
            assert_eq!(
                refusal(&with_field(shaper.clone(), field, Value::Undef)),
                ShaperError::Unresolved { path },
            );
        }
    }
}

/// A present field of the wrong dimension is refused by name, out of a
/// cascade as directly.
#[test]
fn a_wrong_dimension_is_rejected_by_name() {
    let rad_per_s = Value::Scalar {
        si_value: 50.0,
        dimension: DimensionVector::ANGULAR_VELOCITY,
    };
    let zv = with_field(zv_shaper(10.0, 0.0), "target_frequency", rad_per_s);
    for shaper in [zv.clone(), cascaded_shaper(vec![zv])] {
        assert_eq!(rejected_path(&shaper), "ZVShaper.target_frequency");
    }
}

/// Every field, and every child of a cascade, is read before any fault is
/// reported: a fault the caller must fix (refused, or missing) outranks an
/// unresolved sibling, wherever each sits in read order.
#[test]
fn a_loud_fault_outranks_an_unresolved_sibling() {
    let undef = |shaper: Value, field: &str| with_field(shaper, field, Value::Undef);
    let refused = |shaper: Value, field: &str| with_field(shaper, field, length());
    let zvd = || impulse_shaper("ZVDShaper", 10.0, 0.05);
    let ei = || ei_shaper(10.0, 0.05, 0.05);

    for (shaper, path) in [
        (
            refused(undef(zvd(), "target_frequency"), "damping_ratio"),
            "ZVDShaper.damping_ratio",
        ),
        (
            undef(refused(zvd(), "target_frequency"), "damping_ratio"),
            "ZVDShaper.target_frequency",
        ),
        (
            refused(
                undef(undef(ei(), "target_frequency"), "damping_ratio"),
                "vibration_tolerance",
            ),
            "EIShaper.vibration_tolerance",
        ),
    ] {
        assert_eq!(rejected_path(&shaper), path);
    }

    let unresolved_child = undef(zvd(), "damping_ratio");
    let refused_child = refused(zv_shaper(10.0, 0.0), "target_frequency");
    for children in [
        vec![unresolved_child.clone(), refused_child.clone()],
        vec![refused_child, unresolved_child],
    ] {
        assert_eq!(
            rejected_path(&cascaded_shaper(children)),
            "ZVShaper.target_frequency"
        );
    }

    let missing_zeta = without_field(undef(zvd(), "target_frequency"), "damping_ratio");
    assert_eq!(
        refusal(&missing_zeta),
        ShaperError::Missing {
            path: "ZVDShaper.damping_ratio".to_string()
        }
    );
}

/// A defined `shapers` that is not a list is the wrong shape; a child that
/// has not resolved yet is `Unresolved`, never dropped from the cascade.
#[test]
fn cascade_children_are_a_resolved_list() {
    let not_a_list = with_field(cascaded_shaper(vec![]), "shapers", Value::Int(3));
    assert_eq!(
        refusal(&not_a_list),
        ShaperError::WrongShape {
            path: "CascadedShaper.shapers".to_string(),
            expected: "a list of shapers",
        }
    );
    assert_eq!(
        refusal(&cascaded_shaper(vec![zv_shaper(10.0, 0.0), Value::Undef])),
        ShaperError::Unresolved {
            path: "CascadedShaper.shapers[1]".to_string()
        }
    );
}

// ── values that are not shapers ─────────────────────────────────────────────

/// An unknown structure name is `NotAShaper` naming it, alone and as a child:
/// a cascade is never built weaker than asked. So is any defined value that is
/// not a structure instance. An `Undef` shaper is one that has not resolved.
#[test]
fn an_unknown_structure_or_a_non_instance_is_not_a_shaper() {
    let foo = instance("FooShaper", vec![]);
    let unknown = ShaperError::NotAShaper {
        type_name: Some("FooShaper".to_string()),
    };
    assert_eq!(refusal(&foo), unknown);
    assert_eq!(
        refusal(&cascaded_shaper(vec![zv_shaper(10.0, 0.0), foo])),
        unknown
    );
    for value in [Value::Int(5), Value::String("ZVShaper".to_string())] {
        assert_eq!(refusal(&value), ShaperError::NotAShaper { type_name: None });
    }
    assert_eq!(
        refusal(&Value::Undef),
        ShaperError::Unresolved {
            path: "shaper".to_string()
        }
    );
}
