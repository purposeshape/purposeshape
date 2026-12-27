use super::*;
use reify_core::DimensionVector;
use std::f64::consts::PI;

use super::super::impulse_shaper::convolve_at;
use super::super::marshal::value_to_multijoint_spline;
use super::super::test_support::{
    TWO_NODE_SHAPE, as_real, instance, mode, natural_cubic_profile_from, one_dof_mode, pp_profile,
    single_waypoint_profile, spline_kind, tots_shaper, waypoint, zv_shaper,
};

// ── builders ───────────────────────────────────────────────────────────

/// A `Shaper` instance with exactly the given fields, for the tests whose
/// subject is an absent, unresolved or refused field.
fn shaper(type_name: &str, fields: Vec<(&str, Value)>) -> Value {
    let fields = fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    instance(type_name, fields)
}

/// A `target_frequency` field: a Frequency-dimensioned scalar at `hz` Hz
/// (the SI magnitude of a `Frequency` is Hz; ζ converts to rad/s).
fn freq(hz: f64) -> (&'static str, Value) {
    (
        "target_frequency",
        Value::Scalar {
            si_value: hz,
            dimension: DimensionVector::FREQUENCY,
        },
    )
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
            (a.0 - e.0).abs() < 1e-12,
            "{label}: impulse[{i}] time {} vs {}",
            a.0,
            e.0
        );
        assert!(
            (a.1 - e.1).abs() < 1e-12,
            "{label}: impulse[{i}] amplitude {} vs {}",
            a.1,
            e.1
        );
    }
}

// ── ZVShaper → 2-impulse train (Hz→rad/s) ────────────────────────────────

/// ZVShaper(10Hz, ζ=0) → 2 impulses at [0, π/ω_n] with amplitudes [0.5, 0.5]
/// where ω_n = 2π·10. Asserting t₁ = π/(2π·10) = 0.05 s (NOT π/10 ≈ 0.314)
/// pins the Hz→rad/s conversion at the marshalling boundary.
#[test]
fn zv_shaper_builds_two_impulse_train_in_rad_per_sec() {
    let zv = shaper(
        "ZVShaper",
        vec![freq(10.0), ("damping_ratio", Value::Real(0.0))],
    );
    let train = build_train_for_shaper(&zv)
        .expect("a well-dimensioned shaper is accepted")
        .expect("ZVShaper → Some(train)");
    let omega_n = 2.0 * PI * 10.0;
    assert_points_close(
        &train.points(),
        &[(0.0, 0.5), (PI / omega_n, 0.5)],
        "ZVShaper(10Hz, ζ=0)",
    );
}

/// ZVShaper's `damping_ratio` carries a `.ri` default (0.0); a marshalled
/// value may omit the field, so `build_train_for_shaper` must default ζ→0
/// rather than returning `Ok(None)`.
#[test]
fn zv_shaper_damping_ratio_defaults_to_zero_when_absent() {
    let zv = shaper("ZVShaper", vec![freq(10.0)]);
    let train = build_train_for_shaper(&zv)
        .expect("a well-dimensioned shaper is accepted")
        .expect("ZVShaper (no ζ field) → Some");
    let omega_n = 2.0 * PI * 10.0;
    assert_points_close(
        &train.points(),
        &[(0.0, 0.5), (PI / omega_n, 0.5)],
        "ZVShaper default ζ→0",
    );
}

// ── ZVDShaper → 3-impulse train (reads ζ) ────────────────────────────────

/// ZVDShaper(10Hz, ζ=0.1) → 3 impulses matching `ImpulseTrain::zvd(2π·10,
/// 0.1)`. A ζ=0 reference would NOT match, so this pins that
/// `damping_ratio` is actually read from the field.
#[test]
fn zvd_shaper_builds_three_impulse_train_reading_damping_ratio() {
    let zeta = 0.1;
    let zvd = shaper(
        "ZVDShaper",
        vec![freq(10.0), ("damping_ratio", Value::Real(zeta))],
    );
    let train = build_train_for_shaper(&zvd)
        .expect("a well-dimensioned shaper is accepted")
        .expect("ZVDShaper → Some");
    let pts = train.points();
    assert_eq!(pts.len(), 3, "ZVD has exactly 3 impulses");
    let reference = ImpulseTrain::zvd(2.0 * PI * 10.0, zeta).points();
    assert_points_close(&pts, &reference, "ZVDShaper(10Hz, ζ=0.1)");
}

// ── EIShaper → 4-impulse train ────────────────────────────────────────────

/// EIShaper(10Hz, ζ=0, vtol=0.05) → 4 impulses matching
/// `ImpulseTrain::ei(2π·10, 0, 0.05)`.
#[test]
fn ei_shaper_builds_four_impulse_train() {
    let ei = shaper(
        "EIShaper",
        vec![
            freq(10.0),
            ("damping_ratio", Value::Real(0.0)),
            ("vibration_tolerance", Value::Real(0.05)),
        ],
    );
    let train = build_train_for_shaper(&ei)
        .expect("a well-dimensioned shaper is accepted")
        .expect("EIShaper → Some");
    let pts = train.points();
    assert_eq!(pts.len(), 4, "EI (2-hump) has exactly 4 impulses");
    let reference = ImpulseTrain::ei(2.0 * PI * 10.0, 0.0, 0.05).points();
    assert_points_close(&pts, &reference, "EIShaper(10Hz, ζ=0, vtol=0.05)");
}

// ── CascadedShaper → fold ────────────────────────────────────────────────

/// CascadedShaper([zv, zv]) folds to the ZVD train at the same (ω, ζ)
/// (cascade(ZV, ZV) ≡ ZVD), exercising the recursive child-train dispatch.
#[test]
fn cascaded_zv_zv_folds_to_zvd() {
    let zv = || {
        shaper(
            "ZVShaper",
            vec![freq(10.0), ("damping_ratio", Value::Real(0.0))],
        )
    };
    let cascade = shaper(
        "CascadedShaper",
        vec![("shapers", Value::List(vec![zv(), zv()]))],
    );
    let train = build_train_for_shaper(&cascade)
        .expect("a well-dimensioned shaper is accepted")
        .expect("CascadedShaper([zv,zv]) → Some");
    let reference = ImpulseTrain::zvd(2.0 * PI * 10.0, 0.0).points();
    assert_points_close(&train.points(), &reference, "CascadedShaper([zv,zv]) ≡ zvd");
}

/// CascadedShaper([]) is the identity: a single unit impulse {(0, 1)}
/// (convolving with nothing is a no-op, per CascadedShaper.ri).
#[test]
fn cascaded_empty_is_identity_unit_impulse() {
    let cascade = shaper("CascadedShaper", vec![("shapers", Value::List(vec![]))]);
    let train = build_train_for_shaper(&cascade)
        .expect("a well-dimensioned shaper is accepted")
        .expect("CascadedShaper([]) → Some(identity)");
    assert_points_close(&train.points(), &[(0.0, 1.0)], "CascadedShaper([]) identity");
}

/// A CascadedShaper with ANY unresolved child fails the whole cascade
/// (→ `Ok(None)` → `eval_input_shape` `Undef`) rather than silently dropping the
/// bad child and returning a weaker shaper — a requested shaper must not
/// quietly degrade on this safety-relevant signal.
#[test]
fn cascaded_with_unresolved_child_is_none() {
    let good = zv_shaper(10.0, 0.0);
    let bad = shaper("FooShaper", vec![freq(10.0)]); // unknown type_name → None
    let cascade = shaper(
        "CascadedShaper",
        vec![("shapers", Value::List(vec![good, bad]))],
    );
    assert!(
        matches!(build_train_for_shaper(&cascade), Ok(None)),
        "a cascade with any unresolved child → Ok(None) (not a silently-weakened shaper)"
    );
}

// ── TOTSShaper builders ───────────────────────────────────────────────────

/// A `PiecewisePolynomialProfile` with no fields.
fn profile() -> Value {
    instance("PiecewisePolynomialProfile", vec![])
}

/// A TOTS-family shaper with slack limits and no modes.
fn feasible_tots_shaper(type_name: &str) -> Value {
    tots_shaper(type_name, 300.0, 5000.0, 0.02, vec![])
}

/// A TOTS-family shaper whose zero `velocity_limit` no nonzero move can meet.
/// The `.ri` constructor's `velocity_limit > 0` constraint forbids it; a
/// hand-built instance does not go through that constructor.
fn infeasible_tots_shaper(type_name: &str) -> Value {
    tots_shaper(type_name, 0.0, 5000.0, 0.02, vec![])
}

/// `instance` with field `key` set to `value`.
fn with_field(instance: Value, key: &str, value: Value) -> Value {
    let Value::StructureInstance(mut data) = instance else {
        panic!("with_field: {key} must be set on a StructureInstance");
    };
    data.fields.insert(key.to_string(), value);
    Value::StructureInstance(data)
}

// ── TOTSShaper arm ────────────────────────────────────────────────────────

/// A feasible TOTSShaper causes `eval_input_shape` to take the λ arm:
/// `run_tots` → `solve_tots` → `Converged` or `NonConvergence` → echo the
/// input profile's `StructureInstanceData` as a shaped-profile stand-in.
/// (Command re-waypointing is θ-deferred; the echo is the type-correct
/// stand-in at this phase, mirroring the impulse-shaper arms.)
#[test]
fn tots_shaper_feasible_echoes_profile() {
    let p = profile();
    let s = feasible_tots_shaper("TOTSShaper");
    let result = eval_input_shape(&[p, s]);
    match result {
        Value::StructureInstance(data) => {
            assert_eq!(
                data.type_name, "PiecewisePolynomialProfile",
                "eval_input_shape with feasible TOTSShaper should echo the profile \
                 (type_name = PiecewisePolynomialProfile), got: {:?}",
                data.type_name
            );
        }
        other => panic!(
            "expected Value::StructureInstance(PiecewisePolynomialProfile) for feasible \
             TOTSShaper, got {other:?}"
        ),
    }
}

/// (task 6096) The REVOLUTE member of the TOTS shaper family must take the
/// same λ arm as the linear one.
///
/// This is one of TWO independent dispatch sites keyed on `type_name` (the
/// other is `trampoline.rs::input_shape_value`), which is why each gets its
/// own coverage: a `RevoluteTOTSShaper` that this arm does not recognise
/// falls through to `build_train_for_shaper` — which knows only
/// ZV/ZVD/EI/Cascaded — gets `Ok(None)`, and returns `Value::Undef` with ZERO
/// diagnostics. Silent Undef, not a loud failure.
#[test]
fn revolute_tots_shaper_feasible_echoes_profile() {
    let p = profile();
    let s = feasible_tots_shaper("RevoluteTOTSShaper");
    let result = eval_input_shape(&[p, s]);
    match result {
        Value::StructureInstance(data) => {
            assert_eq!(
                data.type_name, "PiecewisePolynomialProfile",
                "eval_input_shape with a feasible RevoluteTOTSShaper should echo the \
                 profile (type_name = PiecewisePolynomialProfile), got: {:?}",
                data.type_name
            );
        }
        other => panic!(
            "expected Value::StructureInstance(PiecewisePolynomialProfile) for a feasible \
             RevoluteTOTSShaper, got {other:?} — an Undef here means this dispatch arm \
             does not recognise the revolute member of the TOTS shaper family (task 6096)"
        ),
    }
}

/// `velocity_limit = 0` on the canonical nonzero P2P model causes `solve_tots`
/// to return `ConstraintInfeasible` (early-exit; see
/// `tots.rs::sqp_infeasible_zero_velocity_limit`), which the λ arm maps to
/// `Value::Undef` — there is no feasible shaped profile to return.
///
/// `velocity_limit = 0` is constructible directly as a `StructureInstance`
/// (bypassing the `.ri` `velocity_limit > 0` ctor constraint), making it a
/// valid test vector for the infeasible path.
#[test]
fn tots_shaper_infeasible_returns_undef() {
    let p = profile();
    // velocity_limit = 0 → canonical P2P (start=0, end=1, nonzero) is
    // infeasible; all other params are slack positives.
    let s = infeasible_tots_shaper("TOTSShaper");
    assert_eq!(
        eval_input_shape(&[p, s]),
        Value::Undef,
        "eval_input_shape with velocity_limit=0 TOTSShaper should return Value::Undef \
         (ConstraintInfeasible → Undef)"
    );
}

/// (task 6096) The revolute member reaches the SAME infeasibility path.
///
/// Paired with `revolute_tots_shaper_feasible_echoes_profile` above so the
/// revolute Undef is pinned as coming from `ConstraintInfeasible` — not
/// from the arm silently failing to recognise the type. Without both
/// polarities, a completely unwired revolute dispatch would still satisfy
/// the infeasible test.
#[test]
fn revolute_tots_shaper_infeasible_returns_undef() {
    let p = profile();
    let s = infeasible_tots_shaper("RevoluteTOTSShaper");
    assert_eq!(
        eval_input_shape(&[p, s]),
        Value::Undef,
        "eval_input_shape with a velocity_limit=0 RevoluteTOTSShaper should return \
         Value::Undef (ConstraintInfeasible → Undef), same as the linear half"
    );
}

/// A TOTS shaper this arm cannot solve honestly is `Value::Undef`, never
/// solved against a default: a present limit of the wrong joint kind's
/// dimension (a linear m·s⁻¹ velocity on the revolute member), and a
/// stand-in joint 0 that no actuator limit covers.
#[test]
fn tots_shaper_refused_or_uncovered_returns_undef() {
    let linear_velocity = Value::Scalar {
        si_value: 300.0,
        dimension: DimensionVector::VELOCITY,
    };
    let refused = with_field(
        feasible_tots_shaper("RevoluteTOTSShaper"),
        "velocity_limit",
        linear_velocity,
    );
    let uncovered = with_field(
        feasible_tots_shaper("TOTSShaper"),
        "actuator_limits",
        Value::List(vec![]),
    );
    for (what, s) in [("refused", refused), ("uncovered", uncovered)] {
        assert_eq!(
            eval_input_shape(&[profile(), s]),
            Value::Undef,
            "{what} TOTS shaper → Value::Undef"
        );
    }
}

/// A present `target_frequency` of the wrong dimension is refused by name,
/// a child's refusal propagating out of a `CascadedShaper`.
#[test]
fn angular_velocity_target_frequency_is_refused() {
    let rad_per_s = Value::Scalar {
        si_value: 50.0,
        dimension: DimensionVector::ANGULAR_VELOCITY,
    };
    let zv = shaper("ZVShaper", vec![("target_frequency", rad_per_s)]);
    let cascade = shaper(
        "CascadedShaper",
        vec![("shapers", Value::List(vec![zv.clone()]))],
    );
    for s in [zv, cascade] {
        let rejection = build_train_for_shaper(&s).expect_err("a rad/s frequency is refused");
        assert_eq!(rejection.path, "ZVShaper.target_frequency");
    }
}

// ── required fields: absent or unresolved → no train ─────────────────────

/// A required shaper field that is absent or unresolved builds NO train
/// (`Ok(None)`, surfacing as `Value::Undef`) rather than a train built from
/// a substituted 0 — an Undef `target_frequency` would otherwise give
/// ω_n = 0 and a ZV impulse at t = π/0 = ∞.
///
/// trajectory.ri requires `target_frequency` on ZV/ZVD/EI,
/// `vibration_tolerance` on EI, and `damping_ratio` on ZVD/EI. ZVShaper
/// alone declares `damping_ratio = 0.0`, and that default covers only an
/// ABSENT field: an unresolved (`Undef`) value is not an absent one.
#[test]
fn required_shaper_field_absent_or_unresolved_builds_no_train() {
    let zeta = || ("damping_ratio", Value::Real(0.05));
    let v_tol = || ("vibration_tolerance", Value::Real(0.05));
    let undef_freq = || ("target_frequency", Value::Undef);
    let rows: Vec<(&str, Value)> = vec![
        (
            "ZV target_frequency absent",
            shaper("ZVShaper", vec![zeta()]),
        ),
        (
            "ZVD target_frequency absent",
            shaper("ZVDShaper", vec![zeta()]),
        ),
        (
            "EI target_frequency absent",
            shaper("EIShaper", vec![zeta(), v_tol()]),
        ),
        (
            "ZV target_frequency Undef",
            shaper("ZVShaper", vec![undef_freq(), zeta()]),
        ),
        (
            "ZVD target_frequency Undef",
            shaper("ZVDShaper", vec![undef_freq(), zeta()]),
        ),
        (
            "EI target_frequency Undef",
            shaper("EIShaper", vec![undef_freq(), zeta(), v_tol()]),
        ),
        (
            "ZVD damping_ratio absent",
            shaper("ZVDShaper", vec![freq(10.0)]),
        ),
        (
            "EI damping_ratio absent",
            shaper("EIShaper", vec![freq(10.0), v_tol()]),
        ),
        (
            "ZVD damping_ratio Undef",
            shaper(
                "ZVDShaper",
                vec![freq(10.0), ("damping_ratio", Value::Undef)],
            ),
        ),
        (
            "EI damping_ratio Undef",
            shaper(
                "EIShaper",
                vec![freq(10.0), ("damping_ratio", Value::Undef), v_tol()],
            ),
        ),
        (
            "ZV damping_ratio Undef (not absent: no default)",
            shaper(
                "ZVShaper",
                vec![freq(10.0), ("damping_ratio", Value::Undef)],
            ),
        ),
        (
            "EI vibration_tolerance absent",
            shaper("EIShaper", vec![freq(10.0), zeta()]),
        ),
        (
            "EI vibration_tolerance Undef",
            shaper(
                "EIShaper",
                vec![freq(10.0), zeta(), ("vibration_tolerance", Value::Undef)],
            ),
        ),
        (
            "Cascaded over a ZV with Undef target_frequency",
            shaper(
                "CascadedShaper",
                vec![(
                    "shapers",
                    Value::List(vec![shaper("ZVShaper", vec![undef_freq()])]),
                )],
            ),
        ),
    ];
    for (label, s) in &rows {
        assert!(
            matches!(build_train_for_shaper(s), Ok(None)),
            "{label}: a required field absent or unresolved → Ok(None), got {:?}",
            build_train_for_shaper(s).map(|t| t.map(|t| t.points()))
        );
    }

    // The dispatch surface the finding names: Undef, not a shaped profile.
    let zv_undef_freq = shaper("ZVShaper", vec![undef_freq(), zeta()]);
    assert_eq!(
        eval_input_shape(&[profile(), zv_undef_freq]),
        Value::Undef,
        "input_shape over a ZVShaper with an Undef target_frequency → Value::Undef"
    );

    // Positive control: ZVShaper's ABSENT damping_ratio reads its declared 0.
    let zv_absent_zeta = shaper("ZVShaper", vec![freq(10.0)]);
    assert!(
        matches!(build_train_for_shaper(&zv_absent_zeta), Ok(Some(_))),
        "ZVShaper(10 Hz) with damping_ratio absent still builds a train"
    );
}

/// `shaper_damping_ratio` falls back to a DECLARED default only, and only
/// when the field is absent (reify-ir's FieldAcceptance contract: Absent
/// takes a declared default, Undefined degrades). Only ZVShaper declares
/// one (`damping_ratio : Real = 0.0` in trajectory.ri).
#[test]
fn shaper_damping_ratio_falls_back_only_to_a_declared_default() {
    let rows: Vec<(&str, Value, Option<f64>)> = vec![
        ("not a StructureInstance", Value::Real(1.0), None),
        (
            "ZV absent → declared 0",
            shaper("ZVShaper", vec![freq(10.0)]),
            Some(0.0),
        ),
        (
            "ZV Undef → no default",
            shaper(
                "ZVShaper",
                vec![freq(10.0), ("damping_ratio", Value::Undef)],
            ),
            None,
        ),
        (
            "ZVD absent → required",
            shaper("ZVDShaper", vec![freq(10.0)]),
            None,
        ),
        (
            "EI absent → required",
            shaper("EIShaper", vec![freq(10.0)]),
            None,
        ),
        (
            "Cascaded declares no ζ",
            shaper("CascadedShaper", vec![("shapers", Value::List(vec![]))]),
            None,
        ),
        (
            "ZVD present 0.1",
            shaper(
                "ZVDShaper",
                vec![freq(10.0), ("damping_ratio", Value::Real(0.1))],
            ),
            Some(0.1),
        ),
    ];
    for (label, s, want) in rows {
        assert_eq!(shaper_damping_ratio(&s), Ok(want), "{label}");
    }
}

/// A present field its dimension refuses is named even when a sibling
/// field — or a sibling child of a cascade — is unresolved: every field is
/// read before presence is checked, so the loud fault wins over the quiet
/// `Ok(None)`.
///
/// In every impulse row the refused field is read AFTER the unresolved one
/// (`target_frequency` is read first), so an arm that stopped at the first
/// unresolved field would return `Ok(None)` and red this test.
#[test]
fn a_refused_field_outranks_an_unresolved_sibling() {
    let rad_per_s = Value::Scalar {
        si_value: 50.0,
        dimension: DimensionVector::ANGULAR_VELOCITY,
    };
    let length = || Value::Scalar {
        si_value: 0.05,
        dimension: DimensionVector::LENGTH,
    };
    let zv_refused_zeta = shaper(
        "ZVShaper",
        vec![
            ("target_frequency", Value::Undef),
            ("damping_ratio", length()),
        ],
    );
    let zvd_refused_zeta = shaper(
        "ZVDShaper",
        vec![
            ("target_frequency", Value::Undef),
            ("damping_ratio", length()),
        ],
    );
    let ei_refused_tol = shaper(
        "EIShaper",
        vec![
            ("target_frequency", Value::Undef),
            ("damping_ratio", Value::Undef),
            ("vibration_tolerance", length()),
        ],
    );
    let unresolved_child = shaper("ZVDShaper", vec![freq(10.0)]);
    let refused_child = shaper("ZVShaper", vec![("target_frequency", rad_per_s)]);
    let cascade = shaper(
        "CascadedShaper",
        vec![(
            "shapers",
            Value::List(vec![unresolved_child, refused_child]),
        )],
    );
    for (s, path) in [
        (zv_refused_zeta, "ZVShaper.damping_ratio"),
        (zvd_refused_zeta, "ZVDShaper.damping_ratio"),
        (ei_refused_tol, "EIShaper.vibration_tolerance"),
        (cascade, "ZVShaper.target_frequency"),
    ] {
        let rejection =
            build_train_for_shaper(&s).expect_err("a refused field outranks Ok(None)");
        assert_eq!(rejection.path, path);
    }
}

// ── bad inputs → Ok(None) ──────────────────────────────────────────────────

/// A non-`StructureInstance` argument is not a shaper → `None`.
#[test]
fn non_structure_instance_is_none() {
    assert!(matches!(build_train_for_shaper(&Value::Int(5)), Ok(None)));
    assert!(matches!(
        build_train_for_shaper(&Value::Real(10.0)),
        Ok(None)
    ));
    assert!(matches!(
        build_train_for_shaper(&Value::String("ZVShaper".to_string())),
        Ok(None)
    ));
}

/// A `StructureInstance` whose `type_name` is not a recognised shaper → `None`.
#[test]
fn unknown_type_name_is_none() {
    let bogus = shaper("FooShaper", vec![freq(10.0)]);
    assert!(
        matches!(build_train_for_shaper(&bogus), Ok(None)),
        "unknown shaper type_name → Ok(None)"
    );
}

/// INV-PD-2 C1′: the `.ri` `input_shape` body fallback (`input_shape_apply`
/// → [`eval_input_shape`]) writes a `PiecewisePolynomialProfile` holding
/// exactly the declared fields when shaping a declared-shape profile, and
/// the declaration partitions the structure.
#[test]
fn input_shape_fallback_declaration_holds() {
    let waypoint = |t: f64, q: f64| {
        shaper(
            "Waypoint",
            vec![
                (
                    "t",
                    Value::Scalar {
                        si_value: t,
                        dimension: DimensionVector::TIME,
                    },
                ),
                ("values", Value::List(vec![Value::Real(q)])),
                ("vels", Value::Option(None)),
                ("accels", Value::Option(None)),
            ],
        )
    };
    let profile = shaper(
        "PiecewisePolynomialProfile",
        vec![
            ("mechanism", Value::Real(0.0)),
            (
                "waypoints",
                Value::List(vec![waypoint(0.0, 0.0), waypoint(1.0, 1.0)]),
            ),
            ("boundary", shaper("NaturalSpline", vec![])),
            (
                "spline_kind",
                Value::Enum {
                    type_name: "SplineKind".to_string(),
                    variant: "CubicSpline".to_string(),
                    payload: vec![],
                },
            ),
        ],
    );
    let decl = super::INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS;
    let zv = zv_shaper(10.0, 0.0);
    let shaped = crate::eval_builtin(decl.producer, &[profile, zv]);
    crate::disposition_test_support::assert_builtin_declaration_holds(&decl, &shaped);
}

// ── input_shape_value, impulse arm ──────────────────────────────────────────

/// A 1-joint unit ramp `q(t) = t` over `[0, 1]` as a natural-cubic
/// `PiecewisePolynomialProfile` (collinear knots → the natural cubic is the
/// exact line, so the marshalled command waveform is `f(τ) = τ`). The
/// impulse arm convolves this command against the shaper train.
fn ramp_profile() -> Value {
    pp_profile(
        vec![
            waypoint(0.0, &[0.0], None, None),
            waypoint(0.5, &[0.5], None, None),
            waypoint(1.0, &[1.0], None, None),
        ],
        instance("NaturalSpline", vec![]),
        spline_kind("CubicSpline"),
    )
}

/// Read a profile `Value`'s waypoints as `(t, values)` pairs — `t` a `Scalar
/// TIME`, `values` a `List<Real>`. Panics on any other shape: the impl must
/// emit exactly the eval-path Waypoint encoding `value_to_multijoint_spline`
/// reads back (so a shaped profile round-trips through the simulator).
fn read_waypoints(v: &Value) -> Vec<(f64, Vec<f64>)> {
    let Value::StructureInstance(data) = v else {
        panic!("expected a Profile StructureInstance, got {v:?}");
    };
    let Some(Value::List(wps)) = data.fields.get(&"waypoints".to_string()) else {
        panic!("waypoints must be a List");
    };
    wps.iter()
        .map(|wp| {
            let Value::StructureInstance(d) = wp else {
                panic!("waypoint must be a StructureInstance");
            };
            let t = match d.fields.get(&"t".to_string()) {
                Some(Value::Scalar { si_value, dimension }) => {
                    assert_eq!(*dimension, DimensionVector::TIME, "waypoint t carries TIME");
                    *si_value
                }
                other => panic!("waypoint t must be a Scalar TIME, got {other:?}"),
            };
            let vals = match d.fields.get(&"values".to_string()) {
                Some(Value::List(xs)) => xs.iter().map(as_real).collect::<Vec<f64>>(),
                other => panic!("waypoint values must be a List, got {other:?}"),
            };
            (t, vals)
        })
        .collect()
}

/// (impulse arm) A unit ramp shaped by `ZVShaper(10 Hz, ζ=0)` becomes a
/// genuinely shaped `PiecewisePolynomialProfile` (NOT an echo of the input):
/// - `mechanism` / `boundary` / `spline_kind` are preserved (only `waypoints`
///   change);
/// - the total duration is extended by the shaper delay Δ = `trailing_time`;
/// - every output waypoint's command equals the convolved reconstruction
///   `convolve_at(train, ramp_command, domain, t)` at that waypoint's time;
/// - start (`ramp(0)=0`) and final (`ramp(1)=1`) values are preserved
///   (`Σ Aᵢ = 1`);
/// - at least one interior command departs from the unshaped ramp.
#[test]
fn input_shape_value_impulse_arm_shapes_ramp() {
    let ramp = ramp_profile();
    let zv = zv_shaper(10.0, 0.0);

    // The impl marshals the profile to this same spline; reconstruct it here
    // to certify the convolution identity (and the grid mapping) independently.
    let spline = value_to_multijoint_spline(&ramp)
        .expect("every waypoint t is a Time")
        .expect("ramp marshals to a spline");
    let domain = spline.domain();
    let duration = spline.duration();
    let train = build_train_for_shaper(&zv)
        .expect("a Frequency target is accepted")
        .expect("ZVShaper → train");
    let delta = train.trailing_time();
    assert!(delta > 0.0, "ZV has a nonzero shaper delay Δ");

    let shaped = input_shape_value(&ramp, &zv).expect("a well-dimensioned ZV shaping");

    // Type + field preservation: only waypoints change.
    let Value::StructureInstance(data) = &shaped else {
        panic!("input_shape_value must yield a Profile StructureInstance, got {shaped:?}");
    };
    assert_eq!(
        data.type_name, "PiecewisePolynomialProfile",
        "real shaping preserves the Profile type_name"
    );
    assert_eq!(
        data.fields.get(&"mechanism".to_string()),
        Some(&Value::Real(0.0)),
        "mechanism preserved"
    );
    match data.fields.get(&"boundary".to_string()) {
        Some(Value::StructureInstance(b)) => {
            assert_eq!(b.type_name, "NaturalSpline", "boundary preserved")
        }
        other => panic!("boundary must be preserved as a StructureInstance, got {other:?}"),
    }
    match data.fields.get(&"spline_kind".to_string()) {
        Some(Value::Enum { variant, .. }) => {
            assert_eq!(variant, "CubicSpline", "spline_kind preserved")
        }
        other => panic!("spline_kind must be preserved as an Enum, got {other:?}"),
    }

    // Waypoints: genuinely re-sampled over the Δ-extended grid.
    let out = read_waypoints(&shaped);
    assert!(out.len() >= 2, "a shaped profile has ≥2 waypoints");
    let first_t = out.first().unwrap().0;
    let last_t = out.last().unwrap().0;
    assert!((first_t - 0.0).abs() < 1e-9, "shaped grid starts at 0");
    assert!(
        ((last_t - first_t) - (duration + delta)).abs() < 1e-9,
        "total shaped duration == original ({duration}) + trailing_time ({delta}), got {}",
        last_t - first_t
    );

    // Convolution identity at every output waypoint time.
    let mut max_dev_from_ramp = 0.0_f64;
    for (t, vals) in &out {
        assert_eq!(vals.len(), 1, "one joint");
        let want = convolve_at(&train, &|tau: f64| spline.eval(tau)[0], &domain, *t);
        assert!(
            (vals[0] - want).abs() < 1e-9,
            "shaped command at t={t:.5} must equal the convolve_at reconstruction: \
             got {}, want {want}",
            vals[0]
        );
        if domain.contains(t) {
            max_dev_from_ramp = max_dev_from_ramp.max((vals[0] - spline.eval(*t)[0]).abs());
        }
    }

    // Start + final-value preservation (Σ Aᵢ = 1) — independent of the loop above.
    assert!(
        out.first().unwrap().1[0].abs() < 1e-9,
        "shaped start value preserved (ramp(0) = 0)"
    );
    assert!(
        (out.last().unwrap().1[0] - 1.0).abs() < 1e-9,
        "shaped final value preserved (ramp(1) = 1), got {}",
        out.last().unwrap().1[0]
    );
    // Genuinely shaped: the interior command departs from the raw ramp.
    assert!(
        max_dev_from_ramp > 1e-3,
        "the ZV-shaped command must differ from the unshaped ramp (peak Δ={max_dev_from_ramp:.3e})"
    );
}

/// (impulse arm) A ramp whose waypoints start at t = 2 s shapes into the
/// exact time translation of the shaped origin ramp: the shaped profile
/// keeps the input's time origin, and it shapes the real command
/// `f(τ) = τ − 2` on `[2, 3]`, not its first segment extrapolated over
/// `[0, 1]`.
#[test]
fn input_shape_value_impulse_arm_non_zero_origin_profile_is_time_translated_twin() {
    let origin = ramp_profile();
    let twin = natural_cubic_profile_from(2.0, [0.0, 0.5, 1.0]);
    let zv = zv_shaper(10.0, 0.0);
    let delta = build_train_for_shaper(&zv)
        .expect("a Frequency target is accepted")
        .expect("ZVShaper → train")
        .trailing_time();

    let shaped_twin = input_shape_value(&twin, &zv).expect("a well-dimensioned ZV shaping");
    let origin_out = read_waypoints(
        &input_shape_value(&origin, &zv).expect("a well-dimensioned ZV shaping"),
    );
    let twin_out = read_waypoints(&shaped_twin);

    assert_eq!(twin_out.len(), origin_out.len(), "same shaped waypoint count");
    let (first_t, first_vals) = twin_out.first().unwrap();
    let (last_t, last_vals) = twin_out.last().unwrap();
    assert!((first_t - 2.0).abs() < 1e-9, "shaped twin starts at 2 s, got {first_t}");
    assert!(
        (last_t - (3.0 + delta)).abs() < 1e-9,
        "shaped twin ends at 3 s + Δ ({delta}), got {last_t}"
    );
    for (i, ((tw_t, tw_v), (or_t, or_v))) in twin_out.iter().zip(&origin_out).enumerate() {
        assert!(
            (tw_t - or_t - 2.0).abs() < 1e-9,
            "twin t[{i}] = {tw_t} must be origin t[{i}] = {or_t} shifted by 2 s"
        );
        assert!(
            (tw_v[0] - or_v[0]).abs() < 1e-9,
            "shaped command[{i}]: twin {} must equal origin {}",
            tw_v[0],
            or_v[0]
        );
    }

    assert!(
        first_vals[0].abs() < 1e-9,
        "shaped twin start value is the first waypoint's (0), got {}",
        first_vals[0]
    );
    assert!(
        (last_vals[0] - 1.0).abs() < 1e-9,
        "shaped twin final value preserved (Σ Aᵢ = 1), got {}",
        last_vals[0]
    );

    let reparsed = value_to_multijoint_spline(&shaped_twin)
        .expect("every waypoint t is a Time")
        .expect("the shaped twin re-marshals");
    assert!(
        (reparsed.domain().start() - 2.0).abs() < 1e-9,
        "the re-marshalled shaped twin's domain starts at 2 s, got {}",
        reparsed.domain().start()
    );
}

/// An unrecognised shaper — and non-`StructureInstance` args — yield
/// `Value::Undef` (the bad-args convention; the impulse arm requires a
/// resolvable train).
#[test]
fn input_shape_value_unknown_shaper_is_undef() {
    let ramp = ramp_profile();
    let unknown = instance("FooShaper", vec![]);
    assert!(
        matches!(input_shape_value(&ramp, &unknown), Ok(Value::Undef)),
        "an unrecognised shaper → Undef"
    );
    assert!(
        matches!(
            input_shape_value(&Value::Real(0.0), &zv_shaper(10.0, 0.0)),
            Ok(Value::Undef)
        ),
        "a non-instance profile → Undef"
    );
    assert!(
        matches!(
            input_shape_value(&ramp, &Value::Real(0.0)),
            Ok(Value::Undef)
        ),
        "a non-instance shaper → Undef"
    );
}

// ── input_shape_value, TOTS arm ─────────────────────────────────────────────

/// A single-joint point-to-point ramp `q : start → end` over `[0, duration]`
/// as a natural-cubic `PiecewisePolynomialProfile` with a midpoint interior
/// waypoint (so the marshalled `JointWaypoints` has exactly one optimisable
/// interior). `duration` is the un-optimised baseline the time-optimal solve
/// improves on.
fn p2p_profile(duration: f64, start: f64, end: f64) -> Value {
    p2p_profile_from(0.0, duration, start, end)
}

/// [`p2p_profile`] with its waypoints at `[t0, t0 + duration]` instead of
/// `[0, duration]`.
fn p2p_profile_from(t0: f64, duration: f64, start: f64, end: f64) -> Value {
    let mid = 0.5 * (start + end);
    pp_profile(
        vec![
            waypoint(t0, &[start], None, None),
            waypoint(t0 + duration / 2.0, &[mid], None, None),
            waypoint(t0 + duration, &[end], None, None),
        ],
        instance("NaturalSpline", vec![]),
        spline_kind("CubicSpline"),
    )
}

/// (TOTS arm) A slow (baseline `T = 5 s`) unit P2P ramp shaped by a feasible
/// `TOTSShaper` (slack vel/acc/vib limits) becomes a genuinely re-timed,
/// time-optimal `PiecewisePolynomialProfile`:
/// - `type_name` / `mechanism` / `boundary` / `spline_kind` preserved (only
///   `waypoints` change, mirroring the impulse arm);
/// - the move endpoints are fixed (start = 0, end = 1);
/// - the shaped duration is strictly faster than the slow baseline
///   (`T_opt < T_base`) — time-optimal shaping never returns a slower move,
///   and the constraint-limited optimum sits far below the baseline so the
///   improvement is real (not an echo).
#[test]
fn input_shape_value_tots_arm_shapes_profile() {
    let t_base = 5.0_f64;
    let base_profile = p2p_profile(t_base, 0.0, 1.0);
    let tots = tots_shaper(
        "TOTSShaper",
        5.0,
        50.0,
        1.0,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    );

    let shaped =
        input_shape_value(&base_profile, &tots).expect("a well-dimensioned TOTS shaping");

    // Real shaping → a Profile StructureInstance (NOT Undef), type preserved.
    let Value::StructureInstance(data) = &shaped else {
        panic!("a feasible TOTSShaper must yield a Profile StructureInstance, got {shaped:?}");
    };
    assert_eq!(
        data.type_name, "PiecewisePolynomialProfile",
        "TOTS shaping preserves the Profile type_name"
    );
    assert_eq!(
        data.fields.get(&"mechanism".to_string()),
        Some(&Value::Real(0.0)),
        "mechanism preserved"
    );
    match data.fields.get(&"boundary".to_string()) {
        Some(Value::StructureInstance(b)) => {
            assert_eq!(b.type_name, "NaturalSpline", "boundary preserved")
        }
        other => panic!("boundary must be preserved as a StructureInstance, got {other:?}"),
    }
    match data.fields.get(&"spline_kind".to_string()) {
        Some(Value::Enum { variant, .. }) => {
            assert_eq!(variant, "CubicSpline", "spline_kind preserved")
        }
        other => panic!("spline_kind must be preserved as an Enum, got {other:?}"),
    }

    // Endpoints fixed; duration strictly faster than the slow baseline.
    let out = read_waypoints(&shaped);
    assert!(out.len() >= 2, "a shaped profile has ≥2 waypoints");
    let first = out.first().unwrap();
    let last = out.last().unwrap();
    assert!((first.0 - 0.0).abs() < 1e-9, "shaped grid starts at t=0");
    assert!(
        first.1[0].abs() < 1e-6,
        "start position fixed at 0, got {}",
        first.1[0]
    );
    assert!(
        (last.1[0] - 1.0).abs() < 1e-6,
        "end position fixed at 1, got {}",
        last.1[0]
    );
    let t_opt = last.0 - first.0;
    assert!(
        t_opt.is_finite() && t_opt > 0.0,
        "shaped duration must be finite & positive, got {t_opt}"
    );
    assert!(
        t_opt < t_base,
        "time-optimal shaped duration {t_opt:.4} must be faster than the baseline {t_base}"
    );
}

/// (TOTS arm) A P2P profile whose waypoints start at t = 2 s re-times into
/// the exact time translation of the origin profile's re-timed output. The
/// solve reads only the waypoint values and the span, so the knot values
/// match, and the shaped profile keeps the input's time origin, as the
/// impulse arm's twin above does.
#[test]
fn input_shape_value_tots_arm_non_zero_origin_profile_is_time_translated_twin() {
    let tots = tots_shaper(
        "TOTSShaper",
        5.0,
        50.0,
        1.0,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    );
    let origin_out = read_waypoints(
        &input_shape_value(&p2p_profile(5.0, 0.0, 1.0), &tots)
            .expect("a well-dimensioned TOTS shaping"),
    );
    let twin_out = read_waypoints(
        &input_shape_value(&p2p_profile_from(2.0, 5.0, 0.0, 1.0), &tots)
            .expect("a well-dimensioned TOTS shaping"),
    );

    assert_eq!(
        twin_out.len(),
        origin_out.len(),
        "same re-timed waypoint count"
    );
    assert!(
        (twin_out[0].0 - 2.0).abs() < 1e-9,
        "re-timed twin starts at 2 s, got {}",
        twin_out[0].0
    );
    for (i, ((tw_t, tw_v), (or_t, or_v))) in twin_out.iter().zip(&origin_out).enumerate() {
        assert!(
            (tw_t - or_t - 2.0).abs() < 1e-9,
            "twin t[{i}] = {tw_t} must be origin t[{i}] = {or_t} shifted by 2 s"
        );
        assert!(
            (tw_v[0] - or_v[0]).abs() < 1e-12,
            "re-timed knot value[{i}]: twin {} must equal origin {}",
            tw_v[0],
            or_v[0]
        );
    }
}

/// (TOTS arm) An infeasible `TOTSShaper` — `velocity_limit = 0` on a nonzero
/// move — makes `solve_tots` early-exit `ConstraintInfeasible`; the TOTS arm
/// maps that to `Value::Undef` (no feasible shaped profile exists), never a
/// panic. (`velocity_limit = 0` is constructible directly as a
/// `StructureInstance`, bypassing the `.ri` `velocity_limit > 0` ctor guard.)
#[test]
fn input_shape_value_tots_arm_infeasible_is_undef() {
    let base_profile = p2p_profile(5.0, 0.0, 1.0);
    let infeasible = tots_shaper(
        "TOTSShaper",
        0.0,
        50.0,
        1.0,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    );
    assert!(
        matches!(
            input_shape_value(&base_profile, &infeasible),
            Ok(Value::Undef)
        ),
        "an infeasible TOTSShaper (velocity_limit=0) → Undef (ConstraintInfeasible)"
    );
}

/// (task 6096, TOTS arm) The REVOLUTE member of the TOTS shaper family
/// must take the same arm as the linear one and produce a genuinely
/// re-timed Profile.
///
/// This is the SECOND of two independent `type_name`-keyed dispatch sites
/// (the other is `input_shape.rs::eval_input_shape`), and it is the LIVE
/// marshalling path — the one a real `.ri` design reaches once the compute
/// fns are registered. A `RevoluteTOTSShaper` this arm does not recognise
/// falls through to `build_train_for_shaper` (ZV/ZVD/EI/Cascaded only) ⇒
/// `None` ⇒ `Value::Undef`, silently, with exit 0 and zero diagnostics.
///
/// The limits are the same SI magnitudes as the linear test's on purpose:
/// each is read in the revolute member's own dimension (rad·s⁻¹ / rad·s⁻²
/// / N·m), and its magnitude marshals into the canonical single-DOF
/// stand-in model exactly as the linear ones do. Identical magnitudes ⇒
/// identical assertions is the evidence that the widened dispatch changed
/// nothing numeric.
#[test]
fn input_shape_value_revolute_tots_arm_shapes_profile() {
    let t_base = 5.0_f64;
    let base_profile = p2p_profile(t_base, 0.0, 1.0);
    let tots = tots_shaper(
        "RevoluteTOTSShaper",
        5.0,
        50.0,
        1.0,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    );

    let shaped =
        input_shape_value(&base_profile, &tots).expect("a well-dimensioned TOTS shaping");

    let Value::StructureInstance(data) = &shaped else {
        panic!(
            "a feasible RevoluteTOTSShaper must yield a Profile StructureInstance, got \
             {shaped:?} — an Undef here means this dispatch arm does not recognise the \
             revolute member of the TOTS shaper family (task 6096)"
        );
    };
    assert_eq!(
        data.type_name, "PiecewisePolynomialProfile",
        "revolute TOTS shaping preserves the Profile type_name"
    );

    let out = read_waypoints(&shaped);
    assert!(out.len() >= 2, "a shaped profile has ≥2 waypoints");
    let first = out.first().unwrap();
    let last = out.last().unwrap();
    assert!(
        first.1[0].abs() < 1e-6,
        "start position fixed at 0, got {}",
        first.1[0]
    );
    assert!(
        (last.1[0] - 1.0).abs() < 1e-6,
        "end position fixed at 1, got {}",
        last.1[0]
    );
    let t_opt = last.0 - first.0;
    assert!(
        t_opt.is_finite() && t_opt > 0.0,
        "shaped duration must be finite & positive, got {t_opt}"
    );
    assert!(
        t_opt < t_base,
        "time-optimal shaped duration {t_opt:.4} must be faster than the baseline \
         {t_base} — a real re-time, not an echo"
    );
}

/// (task 6096, TOTS arm) The revolute member reaches the SAME
/// infeasibility path. Paired with the feasible test above so the Undef is
/// pinned as coming from `ConstraintInfeasible` rather than from the arm
/// silently failing to recognise the type.
#[test]
fn input_shape_value_revolute_tots_arm_infeasible_is_undef() {
    let base_profile = p2p_profile(5.0, 0.0, 1.0);
    let infeasible = tots_shaper(
        "RevoluteTOTSShaper",
        0.0,
        50.0,
        1.0,
        vec![one_dof_mode(10.0, 0.05, 1.0)],
    );
    assert!(
        matches!(
            input_shape_value(&base_profile, &infeasible),
            Ok(Value::Undef)
        ),
        "an infeasible RevoluteTOTSShaper (velocity_limit=0) → Undef \
         (ConstraintInfeasible), same as the linear half"
    );
}

/// (task 12411, TOTS arm) A shaper whose `modes` carry a per-node shape is
/// refused with the coded `ModalParticipationMismatch` Error, the same
/// refusal `simulate_trajectory_value` gives: the arm's model reaches the
/// same simulator, which needs one participation entry per mechanism DOF.
#[test]
fn input_shape_value_tots_arm_refuses_a_per_node_shape() {
    let tots = tots_shaper(
        "TOTSShaper",
        5.0,
        50.0,
        1.0,
        vec![mode(10.0, 0.05, &TWO_NODE_SHAPE)],
    );
    let err = input_shape_value(&p2p_profile(5.0, 0.0, 1.0), &tots)
        .expect_err("a six-component per-node shape must be refused for a one-DOF mechanism");
    assert_eq!(
        err.to_error("input_shape").code,
        Some(reify_core::DiagnosticCode::ModalParticipationMismatch),
    );
}

/// (task 12411) The participation check runs before the profile's waypoints
/// are read. With a per-node shape, a degenerate profile (one waypoint, which
/// alone gives an `Undef`) is still refused with the coded
/// `ModalParticipationMismatch` by `input_shape_value`'s TOTS arm.
#[test]
fn input_shape_value_tots_arm_degenerate_profile_does_not_hide_a_per_node_shape() {
    let tots = tots_shaper(
        "TOTSShaper",
        5.0,
        50.0,
        1.0,
        vec![mode(10.0, 0.05, &TWO_NODE_SHAPE)],
    );
    let err = input_shape_value(&single_waypoint_profile(), &tots)
        .expect_err("the mismatch wins over the degenerate profile");
    assert_eq!(
        err.to_error("input_shape").code,
        Some(reify_core::DiagnosticCode::ModalParticipationMismatch),
    );
}
