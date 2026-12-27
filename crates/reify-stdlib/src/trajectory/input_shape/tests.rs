use super::*;
use reify_core::{DiagnosticCode, DimensionVector};

use super::super::impulse_shaper::convolve_at;
use super::super::marshal::value_to_multijoint_spline;
use super::super::shaper::ShaperError;
use super::super::test_support::{
    TWO_NODE_SHAPE, cascaded_shaper, impulse_shaper, instance, mode, natural_cubic_profile_from,
    one_dof_mode, pp_profile, read_waypoints, single_waypoint_profile, spline_kind, tots_shaper,
    waypoint, with_field, without_field, zv_shaper,
};

// ── what the composer reports for a shaper the parser refuses ───────────────

/// An input that has not resolved is `Undef`, not a fault: an `Undef` shaper,
/// an `Undef` field, an `Undef` field of a cascade child. No default is solved
/// in its place. So is a non-instance shaper (the stdlib bad-args convention).
#[test]
fn an_unresolved_shaper_shapes_to_undef() {
    let undef_frequency = with_field(zv_shaper(10.0, 0.0), "target_frequency", Value::Undef);
    let tots = tots_shaper("TOTSShaper", 5.0, 50.0, 1.0, vec![]);
    for shaper in [
        with_field(tots, "velocity_limit", Value::Undef),
        Value::Undef,
        Value::Real(0.0),
        undef_frequency.clone(),
        cascaded_shaper(vec![zv_shaper(10.0, 0.0), undef_frequency]),
    ] {
        assert_eq!(
            input_shape_value(&ramp_profile(), &shaper),
            Ok(Value::Undef),
            "{shaper:?}"
        );
    }
}

/// A shaper the caller must fix is one coded Error naming what is wrong: a
/// missing declared field, an unknown structure or a cascade child that is no
/// impulse shaper is `ComputeInputMalformed`, and a field of the wrong
/// dimension stays `DimensionedArgRejected`.
#[test]
fn a_malformed_shaper_is_a_coded_error() {
    let error = |shaper: Value| {
        input_shape_value(&ramp_profile(), &shaper)
            .expect_err("a malformed shaper is refused")
            .to_error("input_shape")
    };

    let missing = error(without_field(zv_shaper(10.0, 0.0), "damping_ratio"));
    assert_eq!(missing.code, Some(DiagnosticCode::ComputeInputMalformed));
    assert_eq!(
        missing.message,
        "input_shape: ZVShaper.damping_ratio: missing"
    );

    let unknown = error(instance("FooShaper", vec![]));
    assert_eq!(unknown.code, Some(DiagnosticCode::ComputeInputMalformed));
    assert!(
        unknown.message.contains("FooShaper"),
        "the message names the structure, got {:?}",
        unknown.message
    );

    let tots = tots_shaper("TOTSShaper", 5.0, 50.0, 1.0, vec![]);
    for child in [tots, Value::Int(5)] {
        let nested = error(cascaded_shaper(vec![child]));
        assert_eq!(nested.code, Some(DiagnosticCode::ComputeInputMalformed));
        assert_eq!(
            nested.message,
            "input_shape: CascadedShaper.shapers[0]: expected an impulse shaper"
        );
    }

    let metres = Value::Scalar {
        si_value: 10.0,
        dimension: DimensionVector::LENGTH,
    };
    let refused = error(with_field(zv_shaper(10.0, 0.0), "target_frequency", metres));
    assert_eq!(refused.code, Some(DiagnosticCode::DimensionedArgRejected));
    assert!(refused.message.contains("ZVShaper.target_frequency"));
}

/// The two crate-root readers `reify-eval`'s band sweep uses give the parser's
/// own answer: a cascade has a train but no design ζ, a TOTS shaper has
/// neither, and what the parser refuses is an error.
#[test]
fn the_train_and_damping_readers_are_the_parser() {
    let zvd = impulse_shaper("ZVDShaper", 10.0, 0.1);
    assert!(matches!(build_train_for_shaper(&zvd), Ok(Some(_))));
    assert_eq!(shaper_damping_ratio(&zvd), Ok(Some(0.1)));

    let cascade = cascaded_shaper(vec![zvd.clone()]);
    assert!(matches!(build_train_for_shaper(&cascade), Ok(Some(_))));
    assert_eq!(shaper_damping_ratio(&cascade), Ok(None));

    let tots = tots_shaper("TOTSShaper", 5.0, 50.0, 1.0, vec![]);
    assert!(matches!(build_train_for_shaper(&tots), Ok(None)));
    assert_eq!(shaper_damping_ratio(&tots), Ok(None));

    for (shaper, error) in [
        (
            without_field(zvd.clone(), "damping_ratio"),
            ShaperError::Missing {
                path: "ZVDShaper.damping_ratio".to_string(),
            },
        ),
        (
            with_field(zvd, "damping_ratio", Value::Undef),
            ShaperError::Unresolved {
                path: "ZVDShaper.damping_ratio".to_string(),
            },
        ),
        (
            instance("FooShaper", vec![]),
            ShaperError::NotAShaper {
                path: "FooShaper".to_string(),
            },
        ),
    ] {
        assert_eq!(
            build_train_for_shaper(&shaper).map(|train| train.map(|t| t.points())),
            Err(error.clone())
        );
        assert_eq!(shaper_damping_ratio(&shaper), Err(error));
    }
}

// ── eval_input_shape: the value-eval arm ───────────────────────────────────

/// What `eval_input_shape` must answer for one row of
/// [`eval_input_shape_is_the_composer`].
#[derive(Clone, Copy)]
enum Answer {
    /// A profile whose waypoints are not the caller's.
    Shaped,
    Undef,
}

/// The value-eval arm (the `.ri` body, which is what an engine without compute
/// trampolines runs) and the registered ComputeNode are one implementation:
/// `eval_input_shape` answers what `input_shape_value` answers, a fault being
/// `Undef`. Each row also states the answer, so the two cannot agree on a
/// wrong one.
#[test]
fn eval_input_shape_is_the_composer() {
    let slow_p2p = || p2p_profile(5.0, 0.0, 1.0);
    let tots = |type_name: &str, velocity: f64| {
        let modes = vec![one_dof_mode(10.0, 0.05, 1.0)];
        tots_shaper(type_name, velocity, 50.0, 1.0, modes)
    };
    let two_joints = pp_profile(
        vec![
            waypoint(0.0, &[0.0, 0.0], None, None),
            waypoint(5.0, &[1.0, 1.0], None, None),
        ],
        instance("NaturalSpline", vec![]),
        spline_kind("CubicSpline"),
    );
    let linear_velocity = Value::Scalar {
        si_value: 5.0,
        dimension: DimensionVector::VELOCITY,
    };
    let zvd = impulse_shaper("ZVDShaper", 20.0, 0.05);
    let cascade = cascaded_shaper(vec![zv_shaper(10.0, 0.0), zvd]);
    let rows = [
        ("ZV", ramp_profile(), zv_shaper(10.0, 0.0), Answer::Shaped),
        ("ZV then ZVD", ramp_profile(), cascade, Answer::Shaped),
        (
            "a feasible TOTS move, the solve capped at 2 iterations",
            slow_p2p(),
            with_field(tots("TOTSShaper", 5.0), "max_iters", Value::Int(2)),
            Answer::Shaped,
        ),
        (
            "an actuator limit on joint 0 of a two-joint profile",
            two_joints,
            tots("TOTSShaper", 5.0),
            Answer::Undef,
        ),
        (
            "velocity_limit 0",
            slow_p2p(),
            tots("TOTSShaper", 0.0),
            Answer::Undef,
        ),
        (
            "a linear velocity on the revolute member",
            slow_p2p(),
            with_field(
                tots("RevoluteTOTSShaper", 5.0),
                "velocity_limit",
                linear_velocity,
            ),
            Answer::Undef,
        ),
        (
            "a non-instance profile",
            Value::Real(0.0),
            zv_shaper(10.0, 0.0),
            Answer::Undef,
        ),
        (
            "a non-instance shaper",
            ramp_profile(),
            Value::Real(0.0),
            Answer::Undef,
        ),
    ];
    for (what, profile, shaper, answer) in rows {
        let composed = input_shape_value(&profile, &shaper).unwrap_or(Value::Undef);
        let evaluated = eval_input_shape(&[profile.clone(), shaper]);
        assert_eq!(evaluated, composed, "{what}");
        match answer {
            Answer::Shaped => assert_ne!(
                read_waypoints(&evaluated),
                read_waypoints(&profile),
                "{what}: the caller's own waypoints are not a shaped command"
            ),
            Answer::Undef => assert_eq!(evaluated, Value::Undef, "{what}"),
        }
    }
}

/// Any arity but `(profile, shaper)` is `Undef`.
#[test]
fn eval_input_shape_wrong_arity_is_undef() {
    let (profile, zv) = (ramp_profile(), zv_shaper(10.0, 0.0));
    for args in [
        vec![],
        vec![profile.clone()],
        vec![profile, zv, Value::Int(0)],
    ] {
        assert_eq!(eval_input_shape(&args), Value::Undef, "{} args", args.len());
    }
}

/// INV-PD-2 C1′: the `input_shape` builtin (what the `.ri` body calls) writes
/// a `PiecewisePolynomialProfile` whose every field, `waypoints` included, is
/// populated, and shaped `Waypoint`s holding exactly their declared fields.
#[test]
fn input_shape_fallback_declaration_holds() {
    use crate::disposition_test_support::assert_builtin_declaration_holds;

    let decl = INPUT_SHAPE_PIECEWISE_POLYNOMIAL_PROFILE_DISPOSITIONS;
    assert!(decl.populated.contains(&"waypoints"));
    assert!(decl.allowlisted.is_empty());

    let shaped = crate::eval_builtin(decl.producer, &[ramp_profile(), zv_shaper(10.0, 0.0)]);
    assert_builtin_declaration_holds(&decl, &shaped);

    let Value::StructureInstance(data) = &shaped else {
        panic!("the shaped profile is an instance, got {shaped:?}");
    };
    let Some(Value::List(waypoints)) = data.fields.get("waypoints") else {
        panic!("the shaped profile carries a waypoints list, got {data:?}");
    };
    assert!(!waypoints.is_empty());
    for waypoint in waypoints {
        assert_builtin_declaration_holds(&INPUT_SHAPE_WAYPOINT_DISPOSITIONS, waypoint);
    }
}

// ── input_shape_value, impulse arm ──────────────────────────────────────────

/// A 1-joint unit ramp `q(t) = t` over `[0, 1]`: the natural cubic through
/// collinear knots is the exact line.
fn ramp_profile() -> Value {
    natural_cubic_profile_from(0.0, [0.0, 0.5, 1.0])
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
    let origin_out =
        read_waypoints(&input_shape_value(&origin, &zv).expect("a well-dimensioned ZV shaping"));
    let twin_out = read_waypoints(&shaped_twin);

    assert_eq!(
        twin_out.len(),
        origin_out.len(),
        "same shaped waypoint count"
    );
    let (first_t, first_vals) = twin_out.first().unwrap();
    let (last_t, last_vals) = twin_out.last().unwrap();
    assert!(
        (first_t - 2.0).abs() < 1e-9,
        "shaped twin starts at 2 s, got {first_t}"
    );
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

/// A non-instance profile is `Undef` (the stdlib bad-args convention).
#[test]
fn input_shape_value_non_instance_profile_is_undef() {
    assert_eq!(
        input_shape_value(&Value::Real(0.0), &zv_shaper(10.0, 0.0)),
        Ok(Value::Undef)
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

    let shaped = input_shape_value(&base_profile, &tots).expect("a well-dimensioned TOTS shaping");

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

/// (TOTS arm) The revolute member takes the same arm as the linear one and
/// re-times the move. Its limits are the linear test's SI magnitudes in the
/// revolute member's own dimensions (rad·s⁻¹ / rad·s⁻² / N·m), so the
/// assertions are the same.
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

    let shaped = input_shape_value(&base_profile, &tots).expect("a well-dimensioned TOTS shaping");

    let Value::StructureInstance(data) = &shaped else {
        panic!(
            "a feasible RevoluteTOTSShaper must yield a Profile StructureInstance, got \
             {shaped:?}"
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

/// (TOTS arm) An infeasible `RevoluteTOTSShaper` is `Undef`, as the linear
/// member is.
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
