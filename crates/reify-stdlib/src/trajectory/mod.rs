//! Trajectory stdlib module — `piecewise_polynomial` ctor and evaluator
//! intrinsics (evaluate_profile / _dot / _ddot, profile_duration).
//!
//! PRD: docs/prds/v0_3/trajectory-input-shaping.md §4.1, §11 Phase 1 β.

use reify_ir::Value;

mod fault;
mod gcode_import;
// `pub` so `reify-eval/src/trajectory_ops.rs` can reach the impulse-shaper API
// (ImpulseTrain + residual_vibration) for the engine-side band-sweep robustness
// metric — re-exported at the crate root in `lib.rs` (task ζ, prereq-1).
pub mod impulse_shaper;
// `pub(crate)` (not private) so the crate-root re-exports in `lib.rs` can name
// the `input_shape` path segment for the `input_shape` composer and the
// shaper readers `reify-eval/src/trajectory_ops.rs` consumes.
pub(crate) mod input_shape;
mod marshal;
mod sampling;
// `pub(crate)` so the crate-root re-export of `Shaper` / `ShaperError` in
// `lib.rs` can name the `shaper` path segment.
pub(crate) mod shaper;
mod simulate;
mod spline;
#[cfg(test)]
mod test_support;
mod tots;
// `pub(crate)` so the crate-root re-exports in `lib.rs` can name the
// `trampoline` path segment for the cache keys + `simulate_trajectory_value` that
// `reify-eval/src/trajectory_ops.rs` consumes (task π, prereq-1). Mirrors the
// `input_shape` visibility above and `dynamics::trampoline`.
pub(crate) mod trampoline;

/// Evaluate a trajectory stdlib function by name.
///
/// Returns `Some(Value)` for known function names, or `None` for unknown names
/// so that `eval_builtin` can fall through to the next module.
///
/// `gcode_import` (task ο) is fully wired: it marshals its arguments through the
/// pure [`gcode_import::lower_gcode`] layer and returns a real `Value::List` of
/// `GcodeMotionSegment` instances (or `Value::Undef` on bad args / a hard parse
/// error). See
/// [`gcode_import::eval_gcode_import`] for the argument contract.
///
/// `gcode_import_lower` is an internal delegate intrinsic: the stdlib `.ri`
/// declaration of `gcode_import` shadows the same-named `eval_builtin` entry
/// (the compiler's `resolve_function_overload` returns `Resolved` → `UserFunctionCall`
/// for any fn with a `.ri` body, so the evaluator runs the body rather than
/// reaching `eval_builtin`). The body therefore delegates via a *distinct* name —
/// `gcode_import_lower` — which has no `.ri` declaration and thus resolves
/// `NoUserFunctions` → `FunctionCall` → `eval_builtin` → here. Both names route
/// to the single `eval_gcode_import` implementation. The original `"gcode_import"`
/// name is kept so that the Rust eval-boundary tests in `mod.rs::tests` that call
/// `eval_builtin("gcode_import", …)` directly remain green with zero churn.
///
/// `input_shape` (task ζ, extended by task λ) follows the identical delegate
/// pattern: the stdlib `.ri` `input_shape` declaration delegates to the undeclared
/// `input_shape_apply` name, so both route here to
/// [`input_shape::eval_input_shape`]. The dispatcher first checks for a
/// TOTS-family shaper (λ arm) — membership decided by
/// [`tots::tots_kind`], the single source of truth, one entry per joint
/// kind — and runs the real SQP loop (`input_shape::run_tots` →
/// [`tots::solve_tots`]) over a θ-deferred canonical stand-in model, echoing
/// the input profile's data on success (see `input_shape::eval_input_shape`
/// for the deferral); only then falls through to the impulse-train arms
/// (ZV/ZVD/EI/Cascaded, ζ). Returns `Value::Undef` on bad args / a refused
/// field / infeasible TOTS / unrecognised shaper. See
/// [`input_shape::eval_input_shape`] for the full argument contract.
///
/// `evaluate_profile` / `evaluate_profile_dot` / `evaluate_profile_ddot` /
/// `profile_duration` (task 4539, β residue) are fully wired to the spline
/// evaluator via [`marshal::value_to_multijoint_spline`] +
/// [`spline::MultiJointSpline`]. Each uses the same delegate-to-undeclared
/// `*_at` name pattern as `gcode_import` / `input_shape`: the `.ri` declaration
/// delegates to `evaluate_profile_at` / `_dot_at` / `_ddot_at` /
/// `profile_duration_at`, all of which route here and to the thin composers in
/// `marshal`. Returns `Value::Undef` on unmarshalable / degenerate input —
/// a loud not-computed signal, not a numeric placeholder.
pub(crate) fn eval_trajectory(name: &str, args: &[Value]) -> Option<Value> {
    match name {
        "gcode_import" | "gcode_import_lower" => Some(gcode_import::eval_gcode_import(args)),
        "input_shape" | "input_shape_apply" => Some(input_shape::eval_input_shape(args)),
        // η EndEffectorTrack accessor intrinsics (task π) — the `*_at` delegates
        // the trajectory.ri accessor bodies call. Wrong arity → Undef (the
        // bad-args convention); a malformed track / out-of-range location is
        // handled gracefully inside each impl (empty list / 0, no panic).
        "end_effector_track_at" => Some(match args {
            [track, location] => trampoline::end_effector_track_at(track, location),
            _ => Value::Undef,
        }),
        "deviation_from_nominal_at" => Some(match args {
            [track, location] => trampoline::deviation_from_nominal_at(track, location),
            _ => Value::Undef,
        }),
        "peak_deviation_at" => Some(match args {
            [track, location] => trampoline::peak_deviation_at(track, location),
            _ => Value::Undef,
        }),
        "evaluate_profile" | "evaluate_profile_at" => Some(match args {
            [profile, t] => marshal::evaluate_profile_value(profile, t),
            _ => Value::Undef,
        }),
        "evaluate_profile_dot" | "evaluate_profile_dot_at" => Some(match args {
            [profile, t] => marshal::evaluate_profile_dot_value(profile, t),
            _ => Value::Undef,
        }),
        "evaluate_profile_ddot" | "evaluate_profile_ddot_at" => Some(match args {
            [profile, t] => marshal::evaluate_profile_ddot_value(profile, t),
            _ => Value::Undef,
        }),
        "profile_duration" | "profile_duration_at" => Some(match args {
            [profile] => marshal::profile_duration_value(profile),
            _ => Value::Undef,
        }),
        "piecewise_polynomial" => Some(Value::Undef),
        _ => None,
    }
}

/// Analytic reference polynomials shared by sibling submodule tests.
///
/// `spline.rs` and `sampling.rs` both test against the same closed-form cubic
/// `p(t) = 1 + 2t - 0.5t² + 0.3t³` and quintic
/// `q(t) = 1 + t + t² + t³ - 0.5t⁴ + 0.1t⁵`.  Defining them once here
/// prevents the two copies from drifting independently.
#[cfg(test)]
pub(crate) mod test_polynomials {
    /// Cubic polynomial `p(t) = 1 + 2t - 0.5t² + 0.3t³`.
    pub(crate) fn cubic_p(t: f64) -> f64 {
        1.0 + 2.0 * t - 0.5 * t * t + 0.3 * t * t * t
    }
    /// First derivative `p'(t) = 2 - t + 0.9t²`.
    pub(crate) fn cubic_dp(t: f64) -> f64 {
        2.0 - t + 0.9 * t * t
    }
    /// Second derivative `p''(t) = -1 + 1.8t`.
    pub(crate) fn cubic_ddp(t: f64) -> f64 {
        -1.0 + 1.8 * t
    }

    /// Quintic polynomial `q(t) = 1 + t + t² + t³ - 0.5t⁴ + 0.1t⁵`.
    pub(crate) fn quintic_q(t: f64) -> f64 {
        1.0 + t + t * t + t * t * t - 0.5 * t.powi(4) + 0.1 * t.powi(5)
    }
    /// First derivative `q'(t) = 1 + 2t + 3t² - 2t³ + 0.5t⁴`.
    pub(crate) fn quintic_dq(t: f64) -> f64 {
        1.0 + 2.0 * t + 3.0 * t * t - 2.0 * t * t * t + 0.5 * t.powi(4)
    }
    /// Second derivative `q''(t) = 2 + 6t - 6t² + 2t³`.
    pub(crate) fn quintic_ddq(t: f64) -> f64 {
        2.0 + 6.0 * t - 6.0 * t * t + 2.0 * t * t * t
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{instance, natural_cubic_profile_from, read_waypoints, zv_shaper};
    use crate::eval_builtin;
    use reify_ir::{PersistentMap, StructureInstanceData, StructureTypeId, Value};

    /// Build a 100-line Marlin g-code fixture: 100 contiguous `G1` moves with
    /// no non-motion splitters, so lowering yields a single profile.
    fn marlin_100_line_fixture() -> String {
        let mut s = String::new();
        for i in 0..100 {
            s.push_str(&format!("G1 X{i} Y{i}\n"));
        }
        s
    }

    /// Build a `MarlinDialect` dialect value as the eval path receives it: a
    /// `Value::StructureInstance` whose `type_name` is `"MarlinDialect"` (the
    /// `gcode_import` arm dispatches on this name without a StructureRegistry).
    fn marlin_dialect_value() -> Value {
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: "MarlinDialect".to_string(),
            version: 0,
            fields: PersistentMap::default(),
        }))
    }

    /// `gcode_import(<100-line Marlin source>, MarlinDialect)` evaluates to a
    /// non-empty `Value::List` (one entry per lowered motion profile).
    #[test]
    fn gcode_import_marlin_fixture_returns_nonempty_list() {
        let result = eval_builtin(
            "gcode_import",
            &[Value::String(marlin_100_line_fixture()), marlin_dialect_value()],
        );
        match result {
            Value::List(items) => {
                assert!(!items.is_empty(), "expected >= 1 profile, got an empty list")
            }
            other => panic!("expected Value::List from gcode_import, got {other:?}"),
        }
    }

    /// Wrong arity, a non-String source, or a non-StructureInstance dialect
    /// each return `Value::Undef` (the stdlib bad-args convention).
    #[test]
    fn gcode_import_bad_args_return_undef() {
        let dialect = marlin_dialect_value();
        let src = Value::String("G1 X10".to_string());

        // Wrong arity: 0, 1, and 3 args.
        assert!(eval_builtin("gcode_import", &[]).is_undef());
        assert!(eval_builtin("gcode_import", std::slice::from_ref(&src)).is_undef());
        assert!(
            eval_builtin(
                "gcode_import",
                &[src.clone(), dialect.clone(), Value::Int(0)]
            )
            .is_undef()
        );

        // Non-String source.
        assert!(eval_builtin("gcode_import", &[Value::Int(5), dialect.clone()]).is_undef());

        // Non-StructureInstance dialect.
        assert!(eval_builtin("gcode_import", &[src.clone(), Value::Int(7)]).is_undef());
    }

    // ── input_shape at the eval boundary ─────────────────────────────────────

    /// `input_shape` and the `input_shape_apply` delegate its `.ri` body calls
    /// both shape the command: a ZV shaper re-samples the unit ramp over a grid
    /// that outlasts it by the shaper delay (half a 10 Hz period), and every
    /// other field of the profile is the caller's.
    #[test]
    fn input_shape_zv_shapes_the_command_under_both_names() {
        let profile = natural_cubic_profile_from(0.0, [0.0, 0.5, 1.0]);
        let shaper = zv_shaper(10.0, 0.0);
        let Value::StructureInstance(input) = &profile else {
            panic!("a profile fixture is an instance, got {profile:?}");
        };

        for name in ["input_shape", "input_shape_apply"] {
            let result = eval_builtin(name, &[profile.clone(), shaper.clone()]);
            let shaped = read_waypoints(&result);
            let (last_t, last_q) = shaped.last().expect("a shaped profile has waypoints");
            assert!((last_t - 1.05).abs() < 1e-9, "{name}: ends at {last_t} s");
            assert!((last_q[0] - 1.0).abs() < 1e-9, "{name}: ends at {last_q:?}");

            let Value::StructureInstance(data) = &result else {
                panic!("{name}: expected a profile instance, got {result:?}");
            };
            assert_eq!(data.type_name, input.type_name, "{name}");
            for field in ["mechanism", "boundary", "spline_kind"] {
                assert_eq!(
                    data.fields.get(field),
                    input.fields.get(field),
                    "{name}: {field} is the caller's"
                );
            }
        }
    }

    /// Bad args → `Value::Undef` (the stdlib convention, mirroring
    /// `gcode_import_bad_args_return_undef`): wrong arity (0/1/3), a
    /// non-`StructureInstance` profile or shaper, or an instance of a structure
    /// that is not a shaper. The profile is one the ZV shaper shapes, so each
    /// case is `Undef` for its own reason.
    #[test]
    fn input_shape_bad_args_return_undef() {
        let profile = natural_cubic_profile_from(0.0, [0.0, 0.5, 1.0]);
        let shaper = zv_shaper(10.0, 0.0);
        let foo = instance("FooShaper", vec![]);

        for (what, args) in [
            ("no args", vec![]),
            ("one arg", vec![profile.clone()]),
            (
                "three args",
                vec![profile.clone(), shaper.clone(), Value::Int(0)],
            ),
            ("a non-instance profile", vec![Value::Int(5), shaper]),
            (
                "a non-instance shaper",
                vec![profile.clone(), Value::Int(7)],
            ),
            ("an unknown shaper structure", vec![profile, foo]),
        ] {
            assert!(eval_builtin("input_shape", &args).is_undef(), "{what}");
        }
    }
}
