use std::f64::consts::PI;

use reify_core::DimensionVector;
use reify_ir::Value;

use super::super::impulse_shaper::ImpulseTrain;
use super::super::test_support::{
    cascaded_shaper, impulse_shaper, instance, one_dof_mode, tots_shaper, with_field,
    without_field, zv_shaper,
};
use super::{ImpulseShaper, Shaper, ShaperError, TotsKind, TotsSpec};

// ── builders ────────────────────────────────────────────────────────────────

/// An `EIShaper` with every field its declaration has.
fn ei_shaper(hz: f64, zeta: f64, v_tol: f64) -> Value {
    with_field(
        impulse_shaper("EIShaper", hz, zeta),
        "vibration_tolerance",
        Value::Real(v_tol),
    )
}

/// A TOTS-family shaper with one mode: 5 and 50 of its own kinematic units,
/// a 0.02 vibration tolerance and a 1000-unit actuator limit on joint 0.
fn tots(type_name: &str) -> Value {
    tots_shaper(
        type_name,
        5.0,
        50.0,
        0.02,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    )
}

/// Every shaper structure, complete, with the declared fields that must be
/// there. `actuator_limits` is not one of them: a list that is not there
/// covers no joint (see [`actuator_limits_bound_the_joints_they_name`]).
fn complete_shapers() -> [(&'static str, Value, &'static [&'static str]); 6] {
    const TOTS_FIELDS: &[&str] = &[
        "velocity_limit",
        "acceleration_limit",
        "vibration_tolerance",
        "max_iters",
        "tol",
        "modes",
    ];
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
        ("TOTSShaper", tots("TOTSShaper"), TOTS_FIELDS),
        (
            "RevoluteTOTSShaper",
            tots("RevoluteTOTSShaper"),
            TOTS_FIELDS,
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
    match Shaper::from_value(shaper) {
        Ok(Shaper::Impulse(parsed)) => parsed,
        other => panic!("expected an impulse shaper, got {other:?}"),
    }
}

fn tots_spec(shaper: &Value) -> TotsSpec {
    match Shaper::from_value(shaper) {
        Ok(Shaper::Tots(spec)) => spec,
        other => panic!("expected a TOTS shaper, got {other:?}"),
    }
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
    for (shaper, want) in [
        (zv_shaper(10.0, 0.05), Some(0.05)),
        (impulse_shaper("ZVDShaper", 10.0, 0.05), Some(0.05)),
        (ei_shaper(10.0, 0.05, 0.05), Some(0.05)),
        (cascaded_shaper(vec![zv_shaper(10.0, 0.05)]), None),
    ] {
        assert_eq!(impulse(&shaper).damping_ratio(), want, "{shaper:?}");
    }
}

// ── TOTS specs ──────────────────────────────────────────────────────────────

/// Both members parse, each to its own joint kind and with every field read;
/// `tots_shaper` spells each limit in that kind's dimension. The two kinematic
/// limits also still take the legacy bare (SI) spelling, until #5847.
#[test]
fn both_tots_members_parse_in_their_own_dimensions() {
    for (type_name, kind) in [
        ("TOTSShaper", TotsKind::Linear),
        ("RevoluteTOTSShaper", TotsKind::Revolute),
    ] {
        let spec = tots_spec(&tots(type_name));
        assert_eq!(spec.kind, kind, "{type_name}");
        assert_eq!(spec.velocity_limit, 5.0, "{type_name}");
        assert_eq!(spec.acceleration_limit, 50.0, "{type_name}");
        assert_eq!(spec.vibration_tolerance, 0.02, "{type_name}");
        assert_eq!(spec.max_iters, 100, "{type_name}");
        assert_eq!(spec.tol, 1e-6, "{type_name}");
        assert_eq!(spec.modal.modes.len(), 1, "{type_name}");
        assert_eq!(spec.max_force(0), Some(1000.0), "{type_name}");

        let bare = with_field(tots(type_name), "velocity_limit", Value::Real(5.0));
        let bare = with_field(bare, "acceleration_limit", Value::Real(50.0));
        assert_eq!(tots_spec(&bare), spec, "{type_name}");
    }
}

/// `max_force(j)` is the bound of the `actuator_limits` entry whose joint is
/// `j`, and `None` when none covers `j`: an entry with an unresolved field
/// covers no joint, and neither does a list that is not there. A bound of the
/// wrong dimension is refused by name. (#7083 owns the keying and arity.)
#[test]
fn actuator_limits_bound_the_joints_they_name() {
    let limit = |joint: Value, max_force: Value| {
        instance(
            "JointLimit",
            vec![
                ("joint".to_string(), joint),
                ("max_force".to_string(), max_force),
            ],
        )
    };
    let newtons = |si_value| Value::Scalar {
        si_value,
        dimension: DimensionVector::FORCE,
    };
    let limited = |limits| with_field(tots("TOTSShaper"), "actuator_limits", Value::List(limits));

    let spec = tots_spec(&limited(vec![
        limit(Value::Real(1.0), newtons(20.0)),
        limit(Value::Undef, newtons(30.0)),
        limit(Value::Real(2.0), Value::Undef),
    ]));
    assert_eq!(
        [0, 1, 2].map(|joint| spec.max_force(joint)),
        [None, Some(20.0), None]
    );

    let without = without_field(tots("TOTSShaper"), "actuator_limits");
    assert_eq!(tots_spec(&without).max_force(0), None);

    let metres = limited(vec![limit(Value::Real(0.0), length())]);
    assert_eq!(rejected_path(&metres), "JointLimit.max_force");
}

// ── cascade children ────────────────────────────────────────────────────────

/// Every child of a cascade is an impulse shaper. A TOTS shaper re-times the
/// command and has no impulse train, and a value that is not a structure
/// instance is no shaper at all.
#[test]
fn a_child_that_is_not_an_impulse_shaper_is_the_wrong_shape() {
    for child in [tots("TOTSShaper"), Value::Int(5)] {
        let cascade = cascaded_shaper(vec![zv_shaper(10.0, 0.0), child.clone()]);
        assert_eq!(
            refusal(&cascade),
            ShaperError::WrongShape {
                path: "CascadedShaper.shapers[1]".to_string(),
                expected: "an impulse shaper",
            },
            "{child:?}"
        );
    }
}

/// A fault inside a child names which child, through nested cascades too: two
/// children of one structure read the same otherwise.
#[test]
fn a_fault_of_a_cascade_child_names_the_child() {
    let zv = || zv_shaper(10.0, 0.0);
    let message = |children| refusal(&cascaded_shaper(children)).to_string();

    let missing = without_field(zv(), "damping_ratio");
    let missing_text = "CascadedShaper.shapers[1]: ZVShaper.damping_ratio: missing";
    assert_eq!(message(vec![zv(), missing.clone(), zv()]), missing_text);
    assert_eq!(
        message(vec![cascaded_shaper(vec![zv(), missing])]),
        format!("CascadedShaper.shapers[0]: {missing_text}")
    );

    assert_eq!(
        message(vec![zv(), instance("FooShaper", vec![])]),
        "CascadedShaper.shapers[1]: FooShaper is not a known shaper structure"
    );

    let refused = with_field(zv(), "target_frequency", length());
    assert_eq!(
        rejected_path(&cascaded_shaper(vec![zv(), refused])),
        "CascadedShaper.shapers[1]: ZVShaper.target_frequency"
    );

    let unresolved = with_field(zv(), "target_frequency", Value::Undef);
    assert_eq!(
        message(vec![zv(), unresolved]),
        "CascadedShaper.shapers[1]: ZVShaper.target_frequency: unresolved"
    );
}

// ── fields the parser cannot read ───────────────────────────────────────────

/// Every declared field, on every shaper (S15 D1): absent is `Missing`,
/// `Undef` is `Unresolved`, both naming `<Struct>.<field>`. No Rust value
/// stands in for either: a declared default (ZVShaper's `damping_ratio`, the
/// TOTS solver settings) is the `.ri` constructor's, which fills the field
/// before the parser sees it.
#[test]
fn an_absent_field_is_missing_and_an_undef_one_is_unresolved() {
    for (type_name, shaper, fields) in complete_shapers() {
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

/// A present field of the wrong dimension is refused by name.
#[test]
fn a_wrong_dimension_is_rejected_by_name() {
    let rad_per_s = Value::Scalar {
        si_value: 50.0,
        dimension: DimensionVector::ANGULAR_VELOCITY,
    };
    let zv = with_field(zv_shaper(10.0, 0.0), "target_frequency", rad_per_s);
    assert_eq!(rejected_path(&zv), "ZVShaper.target_frequency");

    let metres_per_s = Value::Scalar {
        si_value: 5.0,
        dimension: DimensionVector::VELOCITY,
    };
    let revolute = with_field(tots("RevoluteTOTSShaper"), "velocity_limit", metres_per_s);
    assert_eq!(
        rejected_path(&revolute),
        "RevoluteTOTSShaper.velocity_limit"
    );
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
        (
            refused(undef(tots("TOTSShaper"), "velocity_limit"), "tol"),
            "TOTSShaper.tol",
        ),
        (
            undef(refused(tots("TOTSShaper"), "acceleration_limit"), "modes"),
            "TOTSShaper.acceleration_limit",
        ),
        (
            with_field(
                undef(tots("TOTSShaper"), "modes"),
                "actuator_limits",
                Value::List(vec![instance(
                    "JointLimit",
                    vec![
                        ("joint".to_string(), Value::Real(0.0)),
                        ("max_force".to_string(), length()),
                    ],
                )]),
            ),
            "JointLimit.max_force",
        ),
    ] {
        assert_eq!(rejected_path(&shaper), path);
    }

    let unresolved_child = undef(zvd(), "damping_ratio");
    let refused_child = refused(zv_shaper(10.0, 0.0), "target_frequency");
    for (children, path) in [
        (
            vec![unresolved_child.clone(), refused_child.clone()],
            "CascadedShaper.shapers[1]: ZVShaper.target_frequency",
        ),
        (
            vec![refused_child, unresolved_child],
            "CascadedShaper.shapers[0]: ZVShaper.target_frequency",
        ),
    ] {
        assert_eq!(rejected_path(&cascaded_shaper(children)), path);
    }

    let missing_zeta = without_field(undef(zvd(), "target_frequency"), "damping_ratio");
    assert_eq!(
        refusal(&missing_zeta),
        ShaperError::Missing {
            path: "ZVDShaper.damping_ratio".to_string()
        }
    );
}

/// A defined `shapers` or `modes` that is not a list is the wrong shape; a
/// child that has not resolved yet is `Unresolved`, never dropped from the
/// cascade.
#[test]
fn a_list_field_holds_a_resolved_list() {
    let not_a_list = with_field(cascaded_shaper(vec![]), "shapers", Value::Int(3));
    assert_eq!(
        refusal(&not_a_list),
        ShaperError::WrongShape {
            path: "CascadedShaper.shapers".to_string(),
            expected: "a list of shapers",
        }
    );
    assert_eq!(
        refusal(&with_field(tots("TOTSShaper"), "modes", Value::Int(3))),
        ShaperError::WrongShape {
            path: "TOTSShaper.modes".to_string(),
            expected: "a list of modes",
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

/// An unknown structure is `NotAShaper` naming it, and a defined value that is
/// not a structure instance is the wrong shape. An `Undef` shaper is one that
/// has not resolved.
#[test]
fn an_unknown_structure_or_a_non_instance_is_not_a_shaper() {
    assert_eq!(
        refusal(&instance("FooShaper", vec![])),
        ShaperError::NotAShaper {
            path: "FooShaper".to_string()
        }
    );
    for value in [Value::Int(5), Value::String("ZVShaper".to_string())] {
        assert_eq!(
            refusal(&value),
            ShaperError::WrongShape {
                path: "shaper".to_string(),
                expected: "a shaper",
            }
        );
    }
    assert_eq!(
        refusal(&Value::Undef),
        ShaperError::Unresolved {
            path: "shaper".to_string()
        }
    );
}
